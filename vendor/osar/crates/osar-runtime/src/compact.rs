//! Context window management: smart tool-output offloading to `<workdir>/.osar_outputs/`
//! and durable token-budget transcript compaction.
use osar_core::{Agent, Ctx, LlmRequest, Message, Role};
use osar_llm::Gateway;
use std::path::Path;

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
        let dir = std::env::temp_dir().join(format!("osar-compact-{}", osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let big = format!("START_{}_END", "x".repeat(12_000));
        let preview = offload_if_large(Some(&dir), "step-1", &big, 2000);
        assert!(preview.contains(".osar_outputs/step-1.txt"), "{preview}");
        assert!(preview.contains("START_"));
        assert!(preview.contains("_END"));
        let saved = std::fs::read_to_string(dir.join(".osar_outputs/step-1.txt")).unwrap();
        assert_eq!(saved, big);
    }
}
