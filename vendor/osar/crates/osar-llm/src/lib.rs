//! # osar-llm — the LLM gateway
//! One entry point (`Gateway::chat`) for every model call made by every agent:
//! provider routing + fallback, structured output with one repair retry, per-agent and per-provider
//! budgets in AED, concurrency limits, usage ledger and `chat {model}` spans (OTel GenAI conventions).
//!
//! **BYOK**: `Gateway::add_provider(config, Some(key))` stores the key in the OS keychain, builds the
//! adapter and lists its models. Any OpenAI-compatible service works with a base URL and nothing else.
pub mod adapters;
pub mod secrets;
pub use osar_core::json;

use adapters::*;
use osar_core::{Agent, Ctx, Error, LlmRequest, LlmResponse, Message, ModelInfo, Provider, Result};
use osar_store::{Store, UsageRow, AED_PER_USD};
use osar_telemetry::Telemetry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tokio::sync::Semaphore;

/// Known services: (preset, kind, base_url, needs_key, json_mode, default_model).
pub const PRESETS: &[(&str, &str, &str, bool, bool, &str)] = &[
    ("anthropic", "anthropic", "https://api.anthropic.com", true, false, "claude-sonnet-4-5"),
    ("openai", "openai-compat", "https://api.openai.com/v1", true, true, "gpt-4.1-mini"),
    ("gemini", "gemini", "https://generativelanguage.googleapis.com", true, true, "gemini-2.5-flash"),
    ("groq", "openai-compat", "https://api.groq.com/openai/v1", true, true, "llama-3.3-70b-versatile"),
    ("deepseek", "openai-compat", "https://api.deepseek.com/v1", true, true, "deepseek-chat"),
    ("mistral", "openai-compat", "https://api.mistral.ai/v1", true, true, "mistral-small-latest"),
    ("xai", "openai-compat", "https://api.x.ai/v1", true, true, "grok-4"),
    ("openrouter", "openai-compat", "https://openrouter.ai/api/v1", true, true, "openai/gpt-4.1-mini"),
    ("kimi", "openai-compat", "https://api.moonshot.ai/v1", true, true, "kimi-k2.6"),
    ("zai", "openai-compat", "https://api.z.ai/api/paas/v4", true, true, "glm-4.6"),
    ("zai-coding", "openai-compat", "https://api.z.ai/api/coding/paas/v4", true, true, "glm-4.6"),
    ("nvidia", "openai-compat", "https://integrate.api.nvidia.com/v1", true, true, "meta/llama-3.3-70b-instruct"),
    ("together", "openai-compat", "https://api.together.xyz/v1", true, true, "meta-llama/Llama-3.3-70B-Instruct-Turbo"),
    ("ollama", "openai-compat", "http://127.0.0.1:11434/v1", false, true, "llama3.2"),
    ("lmstudio", "openai-compat", "http://127.0.0.1:1234/v1", false, true, "local-model"),
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderConfig {
    /// Unique id, e.g. "openai", "anthropic", "groq-work", "cli:claude-code".
    pub id: String,
    /// "openai-compat" | "anthropic" | "gemini" | "cli" | "command". Optional when `preset` is set.
    #[serde(default)] pub kind: String,
    /// Preset name used for defaults and pricing ("openai", "groq"…); "custom" otherwise.
    #[serde(default)] pub preset: String,
    #[serde(default)] pub base_url: String,
    #[serde(default)] pub default_model: String,
    #[serde(default)] pub json_mode: Option<bool>,
    /// cli: "claude-code" | "codex" | "kimi" | "qwen-code"
    #[serde(default)] pub cli_tool: String,
    #[serde(default)] pub command: Vec<String>,
    #[serde(default)] pub monthly_budget_aed: Option<f64>,
    /// Parallel calls allowed (CLIs: 1–2).
    #[serde(default)] pub concurrency: Option<usize>,
    /// Set when a key is stored in the keychain (the key itself is never here).
    #[serde(default)] pub has_key: bool,
}

pub struct Gateway {
    providers: RwLock<HashMap<String, (Arc<dyn Provider>, ProviderConfig)>>,
    limits: RwLock<HashMap<String, Arc<Semaphore>>>,
    /// Per-provider circuit breaker: (consecutive_failures, open_until_ms).
    breakers: RwLock<HashMap<String, (u32, i64)>>,
    store: Arc<Store>,
    tel: Telemetry,
}

fn preset(name: &str) -> Option<&'static (&'static str, &'static str, &'static str, bool, bool, &'static str)> { PRESETS.iter().find(|p| p.0 == name) }
fn month_start_ms() -> i64 { let d = osar_core::now_ms(); d - (d % (30 * 86_400_000)) }
fn day_start_ms() -> i64 { let d = osar_core::now_ms(); d - (d % 86_400_000) }

fn is_transient(e: &Error) -> bool {
    match e {
        Error::RateLimited(_) => true,
        Error::Provider(msg) => {
            let m = msg.to_lowercase();
            m.contains("timed out") || m.contains("http 500") || m.contains("http 502") || m.contains("http 503") || m.contains("http 504") || m.contains("http 529") || m.contains("connection")
        }
        _ => false,
    }
}

/// Compact/trim middle messages when a conversation exceeds the character budget (~4 chars/token).
/// Always preserves the system message(s) and the most recent turns.
pub fn trim_to_budget(msgs: &[Message], max_chars: usize) -> Vec<Message> {
    let total: usize = msgs.iter().map(|m| m.content.len()).sum();
    if total <= max_chars || msgs.len() <= 3 { return msgs.to_vec(); }
    let mut sys: Vec<Message> = msgs.iter().filter(|m| m.role == osar_core::Role::System).cloned().collect();
    let rest: Vec<Message> = msgs.iter().filter(|m| m.role != osar_core::Role::System).cloned().collect();
    let sys_len: usize = sys.iter().map(|m| m.content.len()).sum();
    let mut avail = max_chars.saturating_sub(sys_len + 200);
    let mut kept_rev: Vec<Message> = vec![];
    for m in rest.iter().rev() {
        let len = m.content.len();
        if kept_rev.is_empty() || len <= avail {
            avail = avail.saturating_sub(len);
            kept_rev.push(m.clone());
        } else {
            break;
        }
    }
    let dropped = rest.len().saturating_sub(kept_rev.len());
    kept_rev.reverse();
    if dropped > 0 {
        sys.push(Message::system(format!("[Context compacted: {dropped} earlier message(s) omitted to fit model context window.]")));
    }
    sys.extend(kept_rev);
    sys
}

impl Gateway {
    pub fn new(store: Arc<Store>, tel: Telemetry) -> Self { Gateway { providers: RwLock::new(HashMap::new()), limits: RwLock::new(HashMap::new()), breakers: RwLock::new(HashMap::new()), store, tel } }

    fn breaker_open(&self, id: &str) -> bool {
        let now = osar_core::now_ms();
        self.breakers.read().unwrap_or_else(|e| e.into_inner()).get(id).is_some_and(|(_, until)| *until > now)
    }
    fn record_outcome(&self, id: &str, ok: bool) {
        let mut b = self.breakers.write().unwrap_or_else(|e| e.into_inner());
        if ok {
            b.remove(id);
        } else {
            let entry = b.entry(id.to_string()).or_insert((0, 0));
            entry.0 += 1;
            if entry.0 >= 3 { entry.1 = osar_core::now_ms() + 30_000; }
        }
    }

    /// Build an adapter from config (+ key from keychain/env).
    fn build(&self, c: &ProviderConfig) -> Result<Arc<dyn Provider>> {
        let p = preset(&c.preset);
        let base = if c.base_url.is_empty() { p.map(|p| p.2.to_string()).unwrap_or_default() } else { c.base_url.clone() };
        let key = secrets::resolve(&c.id);
        Ok(match c.kind.as_str() {
            "openai-compat" => {
                if base.is_empty() { return Err(Error::Invalid("base_url required".into())); }
                if p.is_some_and(|p| p.3) && key.is_none() { return Err(Error::Invalid(format!("{} needs an API key", c.id))); }
                Arc::new(OpenAiCompat { id: c.id.clone(), base_url: base.clone(), key, json_mode: c.json_mode.unwrap_or(p.map(|p| p.4).unwrap_or(false)),
                    local: base.contains("127.0.0.1") || base.contains("localhost"), ollama: c.preset == "ollama" })
            }
            "anthropic" => Arc::new(Anthropic { id: c.id.clone(), key: key.ok_or_else(|| Error::Invalid("Anthropic needs an API key".into()))?, base_url: if base.is_empty() { "https://api.anthropic.com".into() } else { base } }),
            "gemini" => Arc::new(Gemini { id: c.id.clone(), key: key.ok_or_else(|| Error::Invalid("Gemini needs an API key".into()))?, base_url: if base.is_empty() { "https://generativelanguage.googleapis.com".into() } else { base } }),
            "cli" => {
                let bin_name = match c.cli_tool.as_str() { "antigravity" => "agy", "claude-code" => "claude", "codex" => "codex", "kimi" => "kimi", "qwen-code" => "qwen", "gemini-cli" => "gemini", other => other };
                let bin = which(bin_name).ok_or_else(|| Error::Invalid(format!("{bin_name} is not installed or not on PATH")))?;
                Arc::new(Cli { id: c.id.clone(), tool: c.cli_tool.clone(), bin, allowed_tools: vec![] })
            }
            "command" => Arc::new(Command { id: c.id.clone(), cmd: c.command.clone() }),
            k => return Err(Error::Invalid(format!("unknown provider kind {k}"))),
        })
    }

    /// Register an already-built adapter (custom adapters, tests, plugins).
    pub fn register(&self, p: Arc<dyn Provider>, cfg: ProviderConfig) {
        let conc = cfg.concurrency.unwrap_or(if cfg.kind == "cli" { 1 } else { 4 });
        self.limits.write().unwrap_or_else(|e| e.into_inner()).insert(cfg.id.clone(), Arc::new(Semaphore::new(conc.max(1))));
        self.providers.write().unwrap_or_else(|e| e.into_inner()).insert(cfg.id.clone(), (p, cfg));
    }

    /// BYOK: save config, store the key in the keychain, build and register the adapter.
    pub fn add_provider(&self, mut cfg: ProviderConfig, key: Option<&str>) -> Result<()> {
        if cfg.id.trim().is_empty() { return Err(Error::Invalid("provider id required".into())); }
        if cfg.kind.is_empty() { cfg.kind = preset(&cfg.preset).map(|p| p.1.to_string()).ok_or_else(|| Error::Invalid("kind or a known preset required".into()))?; }
        if cfg.default_model.is_empty() { cfg.default_model = preset(&cfg.preset).map(|p| p.5.to_string()).unwrap_or_default(); }
        if let Some(k) = key.filter(|k| !k.trim().is_empty()) { secrets::set(&cfg.id, k.trim())?; cfg.has_key = true; }
        else { cfg.has_key = secrets::resolve(&cfg.id).is_some(); } // editing without a new key keeps the saved one
        let p = self.build(&cfg)?;
        self.store.save_provider(&cfg.id, &cfg.kind, &serde_json::to_value(&cfg)?, true)?;
        self.store.audit("user", "provider.add", &cfg.id, &json!({"kind": cfg.kind, "preset": cfg.preset}))?;
        self.register(p, cfg);
        Ok(())
    }
    pub fn remove_provider(&self, id: &str) -> Result<()> {
        self.providers.write().unwrap_or_else(|e| e.into_inner()).remove(id);
        let _ = secrets::delete(id);
        self.store.delete_provider(id)?;
        self.store.audit("user", "provider.remove", id, &json!({}))
    }

    /// Load saved providers + auto-detect what's installed (Claude Code, Codex, Kimi CLIs; Ollama).
    pub async fn load(&self) -> Vec<String> {
        let mut problems = vec![];
        for (id, _kind, data, enabled) in self.store.providers().unwrap_or_default() {
            if !enabled { continue; }
            match serde_json::from_value::<ProviderConfig>(data).map_err(Error::from).and_then(|c| self.build(&c).map(|p| (p, c))) {
                Ok((p, c)) => self.register(p, c),
                Err(e) => problems.push(format!("{id}: {e}")),
            }
        }
        for (tool, bin) in [("antigravity", "agy"), ("claude-code", "claude"), ("codex", "codex"), ("kimi", "kimi"), ("qwen-code", "qwen"), ("gemini-cli", "gemini")] {
            let id = format!("cli:{tool}");
            if !self.has(&id) && which(bin).is_some() {
                let c = ProviderConfig { id: id.clone(), kind: "cli".into(), cli_tool: tool.into(), preset: "cli".into(), default_model: if tool == "claude-code" { "sonnet".into() } else { "default".into() }, ..Default::default() };
                if let Ok(p) = self.build(&c) { self.register(p, c); }
            }
        }
        if !self.has("ollama") && reqwest::Client::new().get("http://127.0.0.1:11434/api/tags").timeout(std::time::Duration::from_secs(2)).send().await.is_ok() {
            let c = ProviderConfig { id: "ollama".into(), kind: "openai-compat".into(), preset: "ollama".into(), default_model: String::new(), ..Default::default() };
            if let Ok(p) = self.build(&c) {
                let first = p.models().await.ok().and_then(|m| m.first().map(|m| m.id.clone())).unwrap_or_default();
                self.register(p, ProviderConfig { default_model: first, ..c });
            }
        }
        problems
    }

    pub fn has(&self, id: &str) -> bool { self.providers.read().unwrap_or_else(|e| e.into_inner()).contains_key(id) }
    pub fn list(&self) -> Vec<ProviderConfig> { let mut v: Vec<_> = self.providers.read().unwrap_or_else(|e| e.into_inner()).values().map(|(_, c)| c.clone()).collect(); v.sort_by(|a, b| a.id.cmp(&b.id)); v }
    pub fn get(&self, id: &str) -> Option<(Arc<dyn Provider>, ProviderConfig)> { self.providers.read().unwrap_or_else(|e| e.into_inner()).get(id).cloned() }
    pub async fn models(&self, id: &str) -> Result<Vec<ModelInfo>> { self.get(id).ok_or_else(|| Error::NotFound(id.into()))?.0.models().await }

    /// Default provider: setting `default_provider`, else first subscription CLI, else first configured.
    pub fn default_provider(&self) -> Option<String> {
        if let Some(d) = self.store.setting("default_provider").filter(|d| self.has(d)) { return Some(d); }
        let l = self.list();
        l.iter().find(|c| c.id == "cli:claude-code").or_else(|| l.iter().find(|c| c.kind != "cli")).or(l.first()).map(|c| c.id.clone())
    }

    /// "provider:model" or "provider" → (provider id, model). Provider ids can contain ':' (cli:claude-code).
    pub fn parse_target(&self, spec: &str) -> Option<(String, String)> {
        let map = self.providers.read().unwrap_or_else(|e| e.into_inner());
        let mut best: Option<&String> = None;
        for id in map.keys() { if (spec == id || spec.starts_with(&format!("{id}:"))) && best.is_none_or(|b| id.len() > b.len()) { best = Some(id); } }
        let id = best?.clone();
        let model = spec.strip_prefix(&id).map(|m| m.trim_start_matches(':').to_string()).filter(|m| !m.is_empty()).unwrap_or_else(|| map[&id].1.default_model.clone());
        Some((id, model))
    }

    fn chain(&self, agent: &Agent) -> Vec<(String, String)> {
        let mut v = vec![];
        let first = if agent.provider.is_empty() { self.default_provider() } else { Some(agent.provider.clone()) };
        if let Some(p) = first {
            if let Some((id, m)) = self.parse_target(&p) { v.push((id, if agent.model.is_empty() { m } else { agent.model.clone() })); }
        }
        for f in &agent.fallback { if let Some(t) = self.parse_target(f) { if !v.contains(&t) { v.push(t); } } }
        // last resort: the default provider (switch is audited as llm.fallback)
        if let Some(t) = self.default_provider().and_then(|d| self.parse_target(&d)) { if !v.iter().any(|(p, _)| p == &t.0) { v.push(t); } }
        v
    }

    /// Capabilities of the primary provider resolved for an agent.
    pub fn agent_caps(&self, agent: &Agent) -> osar_core::Caps {
        self.chain(agent).first().and_then(|(pid, _)| self.get(pid)).map(|(p, _)| p.caps()).unwrap_or_default()
    }

    fn cost_aed(&self, cfg: &ProviderConfig, model: &str, u: &osar_core::Usage) -> (f64, bool) {
        if cfg.kind == "cli" || cfg.preset == "ollama" || cfg.preset == "lmstudio" { return (0.0, true); } // subscription / local
        let kind = if cfg.kind == "anthropic" || cfg.kind == "gemini" { cfg.kind.as_str() } else { cfg.preset.as_str() };
        match self.store.price(kind, model) {
            Some((i, o)) => {
                let uncached = u.input_tokens.saturating_sub(u.cached_input_tokens);
                let usd = (uncached as f64 * i + u.cached_input_tokens as f64 * (i * 0.1) + u.output_tokens as f64 * o) / 1e6;
                (usd * AED_PER_USD, true)
            }
            None => (0.0, false),
        }
    }

    fn check_budgets(&self, agent: &Agent, cfg: &ProviderConfig) -> Result<()> {
        if agent.limits.max_calls_per_day > 0 && self.store.calls_since(&agent.id, day_start_ms()) >= agent.limits.max_calls_per_day {
            return Err(Error::BudgetExceeded(format!("{} reached {} model calls today", agent.name, agent.limits.max_calls_per_day)));
        }
        if let Some(b) = agent.limits.daily_budget_aed { if self.store.spend_aed("agent_id", &agent.id, day_start_ms()) >= b { return Err(Error::BudgetExceeded(format!("{} reached its daily budget of AED {b:.2}", agent.name))); } }
        if let Some(b) = cfg.monthly_budget_aed { if self.store.spend_aed("provider", &cfg.id, month_start_ms()) >= b { return Err(Error::BudgetExceeded(format!("{} reached its monthly budget of AED {b:.2}", cfg.id))); } }
        Ok(())
    }

    /// One call on one provider with telemetry + usage. No fallback, no JSON handling.
    pub async fn call(&self, provider: &str, req: &LlmRequest, cx: &Ctx, record_content: bool) -> Result<LlmResponse> {
        self.call_inner(provider, req, cx, record_content, None).await
    }
    /// Streaming variant of [`call`]: text chunks reach `on_chunk` as they arrive.
    pub async fn call_stream(&self, provider: &str, req: &LlmRequest, cx: &Ctx, record_content: bool, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        self.call_inner(provider, req, cx, record_content, Some(on_chunk)).await
    }
    async fn call_inner(&self, provider: &str, req: &LlmRequest, cx: &Ctx, record_content: bool, on_chunk: Option<&(dyn Fn(String) + Send + Sync)>) -> Result<LlmResponse> {
        let (p, cfg) = self.get(provider).ok_or_else(|| Error::NotFound(format!("provider {provider}")))?;
        if self.breaker_open(provider) {
            return Err(Error::Provider(format!("provider {provider} temporarily paused by circuit breaker")));
        }
        let max_chars = if cfg.preset == "ollama" || cfg.preset == "lmstudio" { 96_000 } else { 360_000 };
        let mut req_owned = req.clone();
        req_owned.messages = trim_to_budget(&req.messages, max_chars);
        let sem = self.limits.read().unwrap_or_else(|e| e.into_inner()).get(provider).cloned().unwrap_or_else(|| Arc::new(Semaphore::new(2)));
        let mut sp = self.tel.start(format!("chat {}", req_owned.model), "llm", cx);
        sp.attr("gen_ai.operation.name", "chat").attr("gen_ai.provider.name", cfg.preset.clone()).attr("osar.provider.id", provider.to_string())
            .attr("gen_ai.request.model", req_owned.model.clone()).attr("osar.provider.kind", cfg.kind.clone());
        if record_content { sp.attr("gen_ai.input.messages", serde_json::to_string(&req_owned.messages).unwrap_or_default().chars().take(20_000).collect::<String>()); }
        let t0 = std::time::Instant::now();
        let _permit = sem.acquire_owned().await.map_err(|_| Error::Internal("semaphore closed".into()))?;
        let mut r = Err(Error::Provider("no attempt".into()));
        let delays = [400u64, 1200, 2800];
        for attempt in 0..=delays.len() {
            let emitted = std::sync::atomic::AtomicBool::new(false);
            let res = match on_chunk {
                Some(f) => {
                    let wrap = |chunk: String| { emitted.store(true, std::sync::atomic::Ordering::SeqCst); f(chunk); };
                    p.complete_stream(&req_owned, cx, &wrap).await
                }
                None => p.complete(&req_owned, cx).await,
            };
            match res {
                Ok(ok) => { r = Ok(ok); break; }
                Err(e) if attempt < delays.len() && is_transient(&e) && !emitted.load(std::sync::atomic::Ordering::SeqCst) => {
                    tokio::time::sleep(std::time::Duration::from_millis(delays[attempt])).await;
                    r = Err(e);
                }
                Err(e) => { r = Err(e); break; }
            }
        }
        self.record_outcome(provider, r.is_ok());
        let ms = t0.elapsed().as_millis() as u64;
        let mut row = UsageRow { gateway: "llm".into(), user_id: cx.principal.user_id.clone(), agent_id: cx.principal.agent_id.clone(), job_id: cx.principal.job_id.clone(),
            project_id: cx.principal.project_id.clone(), provider: provider.into(), model: req_owned.model.clone(), ms, ok: r.is_ok(), ..Default::default() };
        match &r {
            Ok(resp) => {
                let (aed, priced) = self.cost_aed(&cfg, &resp.model, &resp.usage);
                row.in_tok = resp.usage.input_tokens; row.out_tok = resp.usage.output_tokens; row.cost_aed = aed;
                sp.attr("gen_ai.response.model", resp.model.clone()).attr("gen_ai.usage.input_tokens", resp.usage.input_tokens).attr("gen_ai.usage.output_tokens", resp.usage.output_tokens)
                    .attr("gen_ai.usage.cached_input_tokens", resp.usage.cached_input_tokens).attr("gen_ai.usage.reasoning_tokens", resp.usage.reasoning_tokens)
                    .attr("osar.cost.aed", aed).attr("osar.cost.priced", priced);
                if let Some(eq) = resp.usage.cost_usd { sp.attr("osar.cost.equivalent_aed", eq * AED_PER_USD); }
                if record_content { sp.attr("gen_ai.output.messages", resp.text.chars().take(20_000).collect::<String>()); }
            }
            Err(e) => { sp.error(&e.to_string()).attr("error.type", e.code()); }
        }
        let _ = self.store.record_usage(&row);
        r
    }

    /// The agent-facing call: provider chain with fallback, budgets, structured output + one repair retry.
    pub async fn chat(&self, agent: &Agent, mut req: LlmRequest, cx: &Ctx) -> Result<LlmResponse> {
        let chain = self.chain(agent);
        if chain.is_empty() { return Err(Error::Invalid("no AI provider configured — add one (BYOK) or install Claude Code".into())); }
        if let Some(schema) = &req.json_schema {
            let rule = format!("\n\nReply with ONE JSON object only (no prose, no code fences) that matches this JSON Schema:\n{schema}");
            // keep a single system message at the start — some chat templates (Qwen, Llama via Ollama) reject any other layout
            match req.messages.first_mut() { Some(m) if m.role == osar_core::Role::System => m.content.push_str(&rule), _ => req.messages.insert(0, Message::system(rule.trim_start().to_string())) }
        }
        let mut last_err = Error::Provider("no provider answered".into());
        for (i, (pid, model)) in chain.iter().enumerate() {
            let Some((_, cfg)) = self.get(pid) else { continue };
            if let Err(e) = self.check_budgets(agent, &cfg) { last_err = e; continue; }
            let mut r = req.clone(); r.model = model.clone();
            let mut cx2 = cx.clone(); cx2.principal.agent_id = Some(agent.id.clone());
            match self.call(pid, &r, &cx2, agent.record_content).await {
                Ok(mut resp) => {
                    if let Some(schema) = &req.json_schema {
                        let parsed = json::extract(&resp.text);
                        let problems = parsed.as_ref().map(|v| json::validate(v, schema)).unwrap_or_else(|| vec!["no JSON object found".into()]);
                        if problems.is_empty() { resp.json = parsed; }
                        else {
                            // one repair attempt on the same provider
                            let mut fix = r.clone();
                            fix.messages.push(Message::assistant(resp.text.chars().take(8000).collect::<String>()));
                            fix.messages.push(Message::user(format!("That reply was not valid: {}. Send the corrected JSON object only.", problems.join("; "))));
                            match self.call(pid, &fix, &cx2, agent.record_content).await {
                                Ok(r2) => match json::extract(&r2.text) { Some(v) if json::validate(&v, schema).is_empty() => { resp = r2; resp.json = Some(v); }
                                    _ => { last_err = Error::Provider(format!("{pid} did not return valid JSON")); continue; } },
                                Err(e) => { last_err = e; continue; }
                            }
                        }
                    }
                    if i > 0 { let _ = self.store.audit(&cx.principal.actor(), "llm.fallback", pid, &json!({"from": chain[0].0})); }
                    return Ok(resp);
                }
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Streaming agent chat: provider chain + budgets, chunks delivered live. No JSON mode.
    /// Fallback only happens before the first chunk (after that, switching would duplicate text).
    pub async fn chat_stream(&self, agent: &Agent, mut req: LlmRequest, cx: &Ctx, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        let chain = self.chain(agent);
        if chain.is_empty() { return Err(Error::Invalid("no AI provider configured — add one (BYOK) or install Claude Code".into())); }
        req.json_schema = None;
        let emitted = std::sync::atomic::AtomicBool::new(false);
        let wrap = |t: String| { emitted.store(true, std::sync::atomic::Ordering::SeqCst); on_chunk(t); };
        let mut last_err = Error::Provider("no provider answered".into());
        for (i, (pid, model)) in chain.iter().enumerate() {
            let Some((_, cfg)) = self.get(pid) else { continue };
            if let Err(e) = self.check_budgets(agent, &cfg) { last_err = e; continue; }
            let mut r = req.clone(); r.model = model.clone();
            let mut cx2 = cx.clone(); cx2.principal.agent_id = Some(agent.id.clone());
            match self.call_stream(pid, &r, &cx2, agent.record_content, &wrap).await {
                Ok(resp) => {
                    if i > 0 { let _ = self.store.audit(&cx.principal.actor(), "llm.fallback", pid, &json!({"from": chain[0].0})); }
                    return Ok(resp);
                }
                Err(e) => {
                    if emitted.load(std::sync::atomic::Ordering::SeqCst) { return Err(e); }
                    last_err = e;
                }
            }
        }
        Err(last_err)
    }

    /// Test a provider with a tiny prompt: returns (reply, seconds).
    pub async fn test(&self, id: &str, cx: &Ctx) -> Result<(String, f64)> {
        let (_, cfg) = self.get(id).ok_or_else(|| Error::NotFound(id.into()))?;
        let t = std::time::Instant::now();
        let r = self.call(id, &LlmRequest { model: cfg.default_model.clone(), messages: vec![Message::user("Reply with exactly: OK")], max_tokens: Some(16), timeout_secs: Some(120), ..Default::default() }, cx, false).await?;
        Ok((r.text.trim().chars().take(200).collect(), t.elapsed().as_secs_f64()))
    }
}

/// Presets for UIs ("Add provider" list).
pub fn presets_json() -> Value {
    json!(PRESETS.iter().map(|p| json!({"preset": p.0, "kind": p.1, "base_url": p.2, "needs_key": p.3, "default_model": p.5})).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn chain_fallback_json_repair_usage() {
        let store = Arc::new(Store::memory().unwrap());
        let g = Gateway::new(store.clone(), Telemetry::disabled());
        struct Down;
        #[async_trait::async_trait] impl Provider for Down { fn id(&self) -> &str { "down" } fn kind(&self) -> &str { "test" }
            async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![]) } async fn complete(&self, _: &LlmRequest, _: &Ctx) -> Result<LlmResponse> { Err(Error::Provider("boom".into())) } }
        g.register(Arc::new(Down), ProviderConfig { id: "down".into(), kind: "test".into(), ..Default::default() });
        g.register(Arc::new(Scripted::new("s", vec!["not json".into(), "{\"answer\": \"hi\"}".into()], |_| "{}".into())),
            ProviderConfig { id: "s".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() });
        let agent = Agent { id: "a".into(), name: "A".into(), provider: "down".into(), fallback: vec!["s".into()], limits: osar_core::Limits { max_calls_per_day: 50, ..Default::default() }, ..Default::default() };
        let r = g.chat(&agent, LlmRequest { messages: vec![Message::user("hi")], json_schema: Some(json!({"type":"object","required":["answer"]})), ..Default::default() }, &Ctx::default()).await.unwrap();
        assert_eq!(r.json.unwrap()["answer"], "hi");
        let u = store.usage_by("provider", 0, i64::MAX).unwrap();
        assert_eq!(u.iter().map(|x| x["calls"].as_i64().unwrap()).sum::<i64>(), 3, "{u:?}"); // down + bad + repaired
        assert_eq!(g.parse_target("s:other"), Some(("s".into(), "other".into())));
    }

    #[tokio::test]
    async fn stream_delivers_chunks_and_falls_back_before_first_chunk() {
        let store = Arc::new(Store::memory().unwrap());
        let g = Gateway::new(store.clone(), Telemetry::disabled());
        struct Down;
        #[async_trait::async_trait] impl Provider for Down { fn id(&self) -> &str { "down" } fn kind(&self) -> &str { "test" }
            async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![]) } async fn complete(&self, _: &LlmRequest, _: &Ctx) -> Result<LlmResponse> { Err(Error::Provider("boom".into())) } }
        g.register(Arc::new(Down), ProviderConfig { id: "down".into(), kind: "test".into(), ..Default::default() });
        g.register(Arc::new(Scripted::new("s", vec![], |_| "hello world".into())),
            ProviderConfig { id: "s".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() });
        let agent = Agent { id: "a".into(), name: "A".into(), provider: "down".into(), fallback: vec!["s".into()], ..Default::default() };
        let chunks = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let c2 = chunks.clone();
        let r = g.chat_stream(&agent, LlmRequest { messages: vec![Message::user("hi")], ..Default::default() }, &Ctx::default(), &move |t| c2.lock().unwrap().push(t)).await.unwrap();
        assert_eq!(r.text, "hello world");
        assert_eq!(chunks.lock().unwrap().join(""), "hello world", "chunks must reconstruct the full text");
        let u = store.usage_by("provider", 0, i64::MAX).unwrap();
        assert_eq!(u.iter().map(|x| x["calls"].as_i64().unwrap()).sum::<i64>(), 2, "down + streamed: {u:?}");
    }

    #[test]
    fn context_budgeter_trims_middle_turns() {
        let msgs = vec![
            Message::system("sys"),
            Message::user("a".repeat(500)),
            Message::assistant("b".repeat(500)),
            Message::user("c".repeat(100)),
            Message::assistant("d".repeat(100)),
        ];
        let trimmed = trim_to_budget(&msgs, 600);
        assert_eq!(trimmed[0].content, "sys");
        assert!(trimmed.iter().any(|m| m.content.contains("Context compacted")));
        assert_eq!(trimmed.last().unwrap().content, "d".repeat(100));
    }
}
