//! Context window management: smart tool-output offloading to `<workdir>/.osar_outputs/`,
//! durable token-budget transcript compaction, model-tier detection ("FreeHand mode"),
//! per-turn resource metering, safe working-context pruning, and failure-class taxonomy.
use crate::osar_core::{Agent, Ctx, LlmRequest, Message, Role, Usage};
use crate::osar_llm::Gateway;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Detect whether `(provider, model)` is a frontier-tier reasoning/coding model
/// (which performs better with lean scaffolding) vs. a local or smaller model
/// (which benefits from structured checklists and tight guardrails).
pub fn is_frontier_model(provider: &str, model: &str) -> bool {
    let p = provider.trim().to_lowercase();
    let m = model.trim().to_lowercase();
    if m.is_empty() { return false; }
    if p.starts_with("ollama") || p.starts_with("lmstudio") || p.contains("local") {
        return false;
    }
    let tokens: Vec<&str> = m.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).collect();
    const SMALL_TOKENS: &[&str] = &[
        "mini", "nano", "haiku", "flash", "lite", "small", "tiny",
        "sol", "terra", "luna", "hydrogen", "oss",
        "7b", "8b", "9b", "14b", "32b", "3b", "4b",
    ];
    if tokens.iter().any(|t| SMALL_TOKENS.contains(t)) {
        return false;
    }
    const FRONTIER_MARKERS: &[&str] = &[
        "opus", "sonnet", "fable", "astra", "carbon", "neon", "argon",
        "gpt-6", "gpt-5", "o3", "o4",
        "gemini-2.5-pro", "gemini-3", "gemini-4",
        "deepseek-v4-pro", "deepseek-reasoner",
        "kimi-k3", "qwen3.8-max", "grok-4",
    ];
    FRONTIER_MARKERS.iter().any(|k| m.contains(k))
}

/// Format a compact 1-line resource meter appended after tool turns so the model
/// can self-regulate context size, token spend, and latency (FreeHand pattern).
pub fn format_resource_meter(
    turn: u32,
    max_turns: u32,
    ctx_tokens: u64,
    usage: &Usage,
    elapsed_ms: u64,
) -> String {
    let ctx_k = (ctx_tokens as f64) / 1000.0;
    let in_k = (usage.input_tokens as f64) / 1000.0;
    let out_k = (usage.output_tokens as f64) / 1000.0;
    let secs = (elapsed_ms as f64) / 1000.0;
    format!(
        "[meter: turn {turn}/{max_turns} · ctx ~{ctx_k:.1}K tok · in {in_k:.1}K / out {out_k:.1}K · {secs:.1}s]"
    )
}

/// Result of a safe working-context prune (leaves immutable `osar.db` audit logs untouched).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PruneReport {
    pub pruned_messages: usize,
    pub tokens_before: u64,
    pub tokens_after: u64,
}

/// Safely prune bulky older tool/user outputs from the live working message list while preserving:
/// - index 0 (system prompt, if present),
/// - the initial user task message,
/// - the most recent `keep_recent` messages,
/// - tool-call/result pairing (replaces bulky tool bodies with compact stubs rather than deleting IDs).
pub fn prune_working_messages(
    msgs: &mut Vec<Message>,
    keep_recent: usize,
    min_chars: usize,
    summary: Option<&str>,
) -> PruneReport {
    let tokens_before = estimate_tokens(msgs);
    let protected_head = if msgs.first().is_some_and(|m| m.role == Role::System) { 2 } else { 1 };
    let keep = keep_recent.max(2);
    if msgs.len() <= protected_head + keep {
        return PruneReport { pruned_messages: 0, tokens_before, tokens_after: tokens_before };
    }
    let end = msgs.len().saturating_sub(keep);
    let mut pruned = 0usize;
    for m in &mut msgs[protected_head..end] {
        let len = m.content.chars().count();
        let is_tool_blob = m.role == Role::Tool
            || (m.role == Role::User && m.content.starts_with("TOOL RESULTS"));
        if is_tool_blob && len >= min_chars {
            let head: String = m.content.chars().take(180).collect();
            m.content = format!(
                "[pruned by context.prune: {len} chars removed; preview: {}...]",
                head.replace('\n', " ")
            );
            pruned += 1;
        }
    }
    if let Some(note) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        if pruned > 0 {
            msgs.insert(
                protected_head,
                Message::user(format!("[Working context checkpoint]\n{note}")),
            );
        }
    }
    let tokens_after = estimate_tokens(msgs);
    PruneReport { pruned_messages: pruned, tokens_before, tokens_after }
}

/// DREAM-RSI inspired failure taxonomy so agents distinguish fixable tool/arg bugs
/// from hard policy denials or missing auth/env preconditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    HardUnrecoverable,
    EnvOrAuthError,
    TransientNetwork,
    RepairableToolError,
}

impl FailureClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            FailureClass::HardUnrecoverable => "hard_unrecoverable",
            FailureClass::EnvOrAuthError => "env_or_auth_error",
            FailureClass::TransientNetwork => "transient_network",
            FailureClass::RepairableToolError => "repairable_tool_error",
        }
    }
}

pub fn classify_failure(err: &str) -> FailureClass {
    let e = err.to_lowercase();
    if e.contains("denied by policy")
        || e.contains("not allowed to use")
        || e.contains("outside the folders you shared")
        || e.contains("read-only folder")
        || e.contains("blocked private")
        || e.contains("user denied")
        || e.contains("permission denied")
    {
        return FailureClass::HardUnrecoverable;
    }
    if e.contains("not signed in")
        || e.contains("sign in")
        || e.contains("unauthorized")
        || e.contains("401")
        || e.contains("api key")
        || e.contains("oauth")
        || e.contains("connect your")
        || e.contains("not recognized")
        || e.contains("program not found")
    {
        return FailureClass::EnvOrAuthError;
    }
    if e.contains("timed out")
        || e.contains("timeout")
        || e.contains("429")
        || e.contains("rate limit")
        || e.contains("502")
        || e.contains("503")
        || e.contains("504")
        || e.contains("connection reset")
        || e.contains("dns")
    {
        return FailureClass::TransientNetwork;
    }
    FailureClass::RepairableToolError
}

pub fn recovery_hint(class: FailureClass) -> &'static str {
    match class {
        FailureClass::HardUnrecoverable => "Hard policy/access block: do NOT retry this exact call. Explain the block or choose an allowed alternative.",
        FailureClass::EnvOrAuthError => "Auth/environment prerequisite missing: do NOT loop retries. Tell the user what to sign into or connect.",
        FailureClass::TransientNetwork => "Transient network/rate-limit error: safe to retry once or use a fallback source.",
        FailureClass::RepairableToolError => "Repairable tool/argument error: inspect the error message, adjust parameters or selector, and retry.",
    }
}

/// Rough token estimate (~4 UTF-8 bytes per token + framing overhead).
pub fn estimate_tokens(msgs: &[Message]) -> u64 {
    msgs.iter().map(|m| {
        let tc_bytes: usize = m.tool_calls.iter().map(|tc| tc.name.len() + tc.args.to_string().len() + 24).sum();
        ((m.content.len() + tc_bytes) / 4) as u64 + 16
    }).sum()
}

/// If `text` exceeds `max_inline` chars, persist the full output under `<workdir>/.osar_outputs/<tag>.txt`
/// and return a compact head + tail preview with the relative file path so the agent can inspect slices via `files.read`.
pub fn offload_if_large(workdir: Option<&Path>, tag: &str, text: &str, max_inline: usize) -> String {
    let total = text.chars().count();
    if total <= max_inline {
        return text.to_string();
    }
    let head_len = (max_inline * 2 / 3).min(2500).max(200);
    let tail_len = (max_inline / 4).min(1000).max(100);
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text.chars().skip(total.saturating_sub(tail_len)).collect();
    let omitted = total.saturating_sub(head_len + tail_len);
    if let Some(wd) = workdir {
        let safe: String = tag.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        let dir = wd.join(".osar_outputs");
        let rel = format!(".osar_outputs/{safe}.txt");
        if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(wd.join(&rel), text).is_ok() {
            return format!(
                "[Output offloaded to {rel} ({total} chars). Use files.read with path=\"{rel}\" and offset/limit to inspect.]\n--- HEAD ---\n{head}\n... ({omitted} chars omitted) ...\n--- TAIL ---\n{tail}"
            );
        }
    }
    format!("{head}\n... ({omitted} chars truncated) ...\n{tail}")
}

/// Deterministic fallback summary when an LLM summary call is unavailable or fails.
pub fn fallback_summary(msgs: &[Message]) -> String {
    let mut lines = vec![];
    for (i, m) in msgs.iter().enumerate() {
        let role = match m.role { Role::System => "system", Role::User => "user", Role::Assistant => "assistant", Role::Tool => "tool" };
        let snippet: String = m.content.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(240).collect();
        if !snippet.is_empty() {
            lines.push(format!("{}. [{role}] {snippet}", i + 1));
        } else if !m.tool_calls.is_empty() {
            let names: Vec<&str> = m.tool_calls.iter().map(|t| t.name.as_str()).collect();
            lines.push(format!("{}. [assistant] called tools: {}", i + 1, names.join(", ")));
        }
    }
    lines.join("\n").chars().take(4000).collect()
}

/// Summarize older phase turns into a compact progress digest for durable persistence.
pub async fn summarize_turns(llm: &Gateway, agent: &Agent, older: &[Message], cx: &Ctx) -> String {
    let digest = fallback_summary(older);
    let req = LlmRequest {
        messages: vec![
            Message::system("Summarize these earlier agent work steps concisely in bullet points: preserve key facts, URLs/sources, file paths created, decisions made, and open issues. Drop raw boilerplate."),
            Message::user(digest.clone()),
        ],
        max_tokens: Some(600),
        temperature: Some(0.1),
        ..Default::default()
    };
    match llm.chat(agent, req, cx).await {
        Ok(r) if !r.text.trim().is_empty() => r.text.trim().chars().take(4000).collect(),
        _ => digest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offloads_large_output_and_preserves_full_file() {
        let dir = std::env::temp_dir().join(format!("osar-compact-{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let big = format!("START_{}_END", "x".repeat(12_000));
        let preview = offload_if_large(Some(&dir), "step-1", &big, 2000);
        assert!(preview.contains(".osar_outputs/step-1.txt"), "{preview}");
        assert!(preview.contains("START_"));
        assert!(preview.contains("_END"));
        let saved = std::fs::read_to_string(dir.join(".osar_outputs/step-1.txt")).unwrap();
        assert_eq!(saved, big);
    }

    #[test]
    fn detects_frontier_vs_small_models() {
        assert!(is_frontier_model("anthropic", "claude-opus-5-5"));
        assert!(is_frontier_model("openai", "gpt-6-astra"));
        assert!(is_frontier_model("google", "gemini-4-neon"));
        assert!(!is_frontier_model("ollama", "qwen2.5:14b"));
        assert!(!is_frontier_model("google", "gemini-4-hydrogen-low"));
        assert!(!is_frontier_model("openai", "gpt-6-luna"));
    }

    #[test]
    fn prunes_bulky_older_tool_outputs_safely() {
        let mut msgs = vec![
            Message::system("sys"),
            Message::user("task"),
            Message::assistant("calling tool"),
            Message::tool_result("c1", "A".repeat(4000)),
            Message::assistant("next"),
            Message::tool_result("c2", "recent small"),
        ];
        let rep = prune_working_messages(&mut msgs, 2, 1000, Some("Kept key fact X"));
        assert_eq!(rep.pruned_messages, 1);
        assert!(rep.tokens_after < rep.tokens_before);
        assert!(msgs.iter().any(|m| m.content.contains("Working context checkpoint")));
        assert!(msgs.iter().any(|m| m.content.contains("pruned by context.prune")));
        assert_eq!(msgs.last().unwrap().content, "recent small");
    }

    #[test]
    fn classifies_failures_accurately() {
        assert_eq!(classify_failure("DENIED by policy: outside the folders you shared"), FailureClass::HardUnrecoverable);
        assert_eq!(classify_failure("HTTP 401 unauthorized: not signed in"), FailureClass::EnvOrAuthError);
        assert_eq!(classify_failure("request timed out after 30s (504)"), FailureClass::TransientNetwork);
        assert_eq!(classify_failure("missing required field `space_id`"), FailureClass::RepairableToolError);
    }
}
