//! # osar-store — runtime state storage
//! Durable by default via embedded SQLite (zero setup — no database server or config).
//! `Store::memory()` gives an in-process store; builds without the `sqlite` feature
//! fall back to it automatically. The API is identical either way.
pub mod backend;
mod mem;
#[cfg(feature = "sqlite")]
mod sqlite;

use crate::osar_core::{Agent, Job, JobStatus, Result};
use crate::osar_telemetry::{SpanData, SpanSink};
use serde_json::Value;
use std::path::Path;

pub const SCHEMA_VERSION: i64 = 2;

/// Default prices (USD per million tokens). Users can edit them; unknown models cost 0 and are flagged.
pub(crate) const PRICES: &[(&str, &str, f64, f64)] = &[
    ("anthropic", "claude-opus", 15.0, 75.0), ("anthropic", "claude-sonnet", 3.0, 15.0), ("anthropic", "claude-haiku", 0.8, 4.0),
    ("openai", "gpt-4.1-mini", 0.4, 1.6), ("openai", "gpt-4.1", 2.0, 8.0), ("openai", "gpt-4o-mini", 0.15, 0.6), ("openai", "gpt-4o", 2.5, 10.0),
    ("openai", "o4-mini", 1.1, 4.4), ("gemini", "gemini-2.5-flash", 0.3, 2.5), ("gemini", "gemini-2.5-pro", 1.25, 10.0),
    ("groq", "llama", 0.05, 0.08), ("deepseek", "deepseek", 0.27, 1.1), ("mistral", "mistral", 0.4, 2.0), ("xai", "grok", 3.0, 15.0),
];
/// UAE dirham is pegged to the US dollar (internal ledger baseline).
pub const AED_PER_USD: f64 = 3.6725;

/// Configurable display/budget currency (defaults to AED for backwards compatibility).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Currency { pub code: String, pub rate_per_usd: f64 }
impl Currency {
    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_uppercase().as_str() {
            "USD" => Self { code: "USD".into(), rate_per_usd: 1.0 },
            "EUR" => Self { code: "EUR".into(), rate_per_usd: 0.92 },
            "GBP" => Self { code: "GBP".into(), rate_per_usd: 0.79 },
            "SAR" => Self { code: "SAR".into(), rate_per_usd: 3.75 },
            "INR" => Self { code: "INR".into(), rate_per_usd: 84.0 },
            _ => Self { code: "AED".into(), rate_per_usd: AED_PER_USD },
        }
    }
    pub fn convert_from_aed(&self, cost_aed: f64) -> f64 {
        (cost_aed / AED_PER_USD) * self.rate_per_usd
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct UsageRow { pub gateway: String, pub user_id: String, pub agent_id: Option<String>, pub job_id: Option<String>, pub project_id: Option<String>,
    pub provider: String, pub model: String, pub tool: String, pub in_tok: u64, pub out_tok: u64, pub cost_aed: f64, pub ms: u64, pub ok: bool }

pub(crate) fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    let mut dot = 0.0f32; let mut na = 0.0f32; let mut nb = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) { dot += x * y; na += x * x; nb += y * y; }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}

enum Inner {
    Mem(mem::MemStore),
    #[cfg(feature = "sqlite")]
    Sql(sqlite::SqlStore),
}

/// Runtime state store. Defaults to in-memory; `open` persists when built with the `sqlite` feature.
pub struct Store { inner: Inner }

macro_rules! fwd {
    ($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub fn $name(&self, $($arg: $ty),*) -> $ret {
            match &self.inner {
                Inner::Mem(m) => m.$name($($arg),*),
                #[cfg(feature = "sqlite")]
                Inner::Sql(s) => s.$name($($arg),*),
            }
        }
    };
}

impl Store {
    /// In-process store — the zero-config default. State lives until the process exits.
    pub fn memory() -> Result<Self> { Ok(Self { inner: Inner::Mem(mem::MemStore::new()) }) }
    /// Durable store at `path` (embedded SQLite). Without the `sqlite` cargo feature,
    /// falls back to an in-memory store with a warning so the app still runs everywhere.
    pub fn open(path: &Path) -> Result<Self> {
        #[cfg(feature = "sqlite")]
        { Ok(Self { inner: Inner::Sql(sqlite::SqlStore::open(path)?) }) }
        #[cfg(not(feature = "sqlite"))]
        {
            let _ = path;
            eprintln!("osar: built without the sqlite feature; state stays in-memory for this session");
            Self::memory()
        }
    }
    pub fn kind(&self) -> &'static str {
        match &self.inner { Inner::Mem(_) => "memory", #[cfg(feature = "sqlite")] Inner::Sql(_) => "sqlite" }
    }

    // ------------------------------------------------ settings
    fwd!(setting(k: &str) -> Option<String>);
    fwd!(set_setting(k: &str, v: &str) -> Result<()>);
    /// Configured currency (setting `currency`, defaulting to `AED`).
    pub fn currency(&self) -> Currency {
        let code = self.setting("currency").unwrap_or_else(|| "AED".into());
        let mut c = Currency::from_code(&code);
        if let Some(rate) = self.setting("currency_rate_per_usd").and_then(|r| r.parse::<f64>().ok()).filter(|&x| x > 0.0) {
            c.rate_per_usd = rate;
        }
        c
    }

    // ------------------------------------------------ agents
    fwd!(save_agent(a: &Agent) -> Result<()>);
    fwd!(agent(id: &str) -> Result<Agent>);
    fwd!(agents(project: Option<&str>) -> Result<Vec<Agent>>);
    fwd!(all_agents() -> Result<Vec<Agent>>);
    fwd!(delete_agent(id: &str) -> Result<()>);

    // ------------------------------------------------ providers (config only — secrets live in the OS keychain)
    fwd!(save_provider(id: &str, kind: &str, data: &Value, enabled: bool) -> Result<()>);
    fwd!(providers() -> Result<Vec<(String, String, Value, bool)>>);
    fwd!(delete_provider(id: &str) -> Result<()>);
    fwd!(price(kind: &str, model: &str) -> Option<(f64, f64)>);
    fwd!(set_price(kind: &str, prefix: &str, i: f64, o: f64) -> Result<()>);

    // ------------------------------------------------ jobs
    fwd!(save_job(j: &Job) -> Result<()>);
    fwd!(job(id: &str) -> Result<Job>);
    fwd!(jobs(status: Option<&str>, limit: u32) -> Result<Vec<Job>>);
    /// Jobs that were mid-flight when the process stopped.
    pub fn unfinished_jobs(&self) -> Result<Vec<Job>> {
        let mut v = vec![];
        for s in [JobStatus::Planning, JobStatus::Running, JobStatus::Qa] { v.extend(self.jobs(Some(s.as_str()), 200)?); }
        Ok(v)
    }
    fwd!(log_step(job: &str, phase: Option<usize>, agent: Option<&str>, kind: &str, status: &str, summary: &str, input: Option<&str>, output: Option<&str>, trace: &str) -> Result<()>);
    fwd!(steps(job: &str) -> Result<Vec<Value>>);
    fwd!(step_rows(job: &str, phase: Option<usize>) -> Result<Vec<Value>>);
    fwd!(step_rows_upto(job: &str, max_step_id: i64) -> Result<Vec<Value>>);
    fwd!(count_steps(job: &str, agent: &str) -> u32);

    // ------------------------------------------------ approvals
    fwd!(create_approval(job: Option<&str>, agent: &str, tool: &str, args: &Value, risk: &str, reason: &str) -> Result<String>);
    fwd!(approval(id: &str) -> Result<Value>);
    fwd!(approvals(status: &str) -> Result<Vec<Value>>);
    fwd!(decide_approval(id: &str, approve: bool, by: &str) -> Result<Value>);

    // ------------------------------------------------ inbox (mention bus)
    fwd!(enqueue(data: &Value, chain: &str, hop: u32) -> Result<String>);
    fwd!(take() -> Result<Option<(String, Value)>>);
    fwd!(done_msg(id: &str) -> Result<()>);
    fwd!(pair_count(chain: &str, a: &str, b: &str) -> u32);

    // ------------------------------------------------ usage + budgets
    fwd!(record_usage(u: &UsageRow) -> Result<()>);
    fwd!(spend_aed(col: &str, val: &str, since_ms: i64) -> f64);
    fwd!(calls_since(agent: &str, since_ms: i64) -> u32);
    fwd!(usage_by(group: &str, from_ms: i64, to_ms: i64) -> Result<Vec<Value>>);
    fwd!(usage_by_model(from_ms: i64, to_ms: i64) -> Result<Vec<Value>>);

    // ------------------------------------------------ spans
    fwd!(traces(agent: Option<&str>, user: Option<&str>, job: Option<&str>, kind: Option<&str>, limit: u32) -> Result<Vec<Value>>);
    fwd!(trace(trace_id: &str) -> Result<Vec<Value>>);
    fwd!(prune_spans(days: i64) -> Result<usize>);

    // ------------------------------------------------ audit (append-only, hash chained)
    fwd!(audit(actor: &str, action: &str, target: &str, detail: &Value) -> Result<()>);
    fwd!(verify_audit() -> Result<(bool, i64)>);
    fwd!(audit_log(limit: u32) -> Result<Vec<Value>>);

    // ------------------------------------------------ memory (keyword + optional vector hybrid)
    pub fn remember(&self, agent: Option<&str>, text: &str, source: &str) -> Result<String> {
        self.remember_scoped(agent, None, None, text, source, None, None)
    }
    fwd!(remember_scoped(agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, text: &str, source: &str, embedding: Option<&[f32]>, ttl_ms: Option<i64>) -> Result<String>);
    pub fn recall(&self, agent: Option<&str>, query: &str, limit: u32) -> Result<Vec<Value>> {
        self.recall_hybrid(agent, None, None, query, None, limit)
    }
    fwd!(recall_hybrid(agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, query: &str, query_vec: Option<&[f32]>, limit: u32) -> Result<Vec<Value>>);
    fwd!(memories(agent: Option<&str>) -> Result<Vec<Value>>);
    fwd!(forget(id: &str) -> Result<()>);
}

impl SpanSink for Store {
    fn write(&self, spans: &[SpanData]) {
        match &self.inner {
            Inner::Mem(m) => m.write_spans(spans),
            #[cfg(feature = "sqlite")]
            Inner::Sql(s) => s.write(spans),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn facade_defaults_to_memory() {
        let s = Store::memory().unwrap();
        assert_eq!(s.kind(), "memory");
        s.set_setting("currency", "USD").unwrap();
        assert_eq!(s.currency().code, "USD");
        s.remember(None, "hello world from the in-memory store", "test").unwrap();
        assert_eq!(s.recall(None, "hello memory", 5).unwrap().len(), 1);
    }
    #[test]
    fn open_without_sqlite_feature_falls_back_to_memory() {
        #[cfg(not(feature = "sqlite"))]
        {
            let s = Store::open(std::path::Path::new("unused.db")).unwrap();
            assert_eq!(s.kind(), "memory");
        }
    }
}