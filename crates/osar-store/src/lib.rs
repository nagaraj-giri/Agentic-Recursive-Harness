//! # osar-store
//! One SQLite file holds the runtime's state. The host app keeps its own database.
pub mod backend;

use osar_core::{new_id, now_ms, Agent, Error, Job, JobStatus, Result};
use osar_telemetry::{SpanData, SpanSink};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Mutex;

pub const SCHEMA_VERSION: i64 = 2;
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS agent (id TEXT PRIMARY KEY, name TEXT NOT NULL, scope TEXT NOT NULL DEFAULT 'global', project_id TEXT,
  data TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, created_at INTEGER, updated_at INTEGER);
CREATE INDEX IF NOT EXISTS ix_agent_scope ON agent(scope, project_id);
CREATE UNIQUE INDEX IF NOT EXISTS ux_agent_name ON agent(lower(name), COALESCE(project_id,''));
CREATE TABLE IF NOT EXISTS provider (id TEXT PRIMARY KEY, kind TEXT NOT NULL, data TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, created_at INTEGER);
CREATE TABLE IF NOT EXISTS model_price (provider_kind TEXT NOT NULL, model_prefix TEXT NOT NULL, in_usd_mtok REAL NOT NULL, out_usd_mtok REAL NOT NULL,
  PRIMARY KEY(provider_kind, model_prefix));
CREATE TABLE IF NOT EXISTS job (id TEXT PRIMARY KEY, title TEXT, status TEXT NOT NULL, user_id TEXT, project_id TEXT, origin_kind TEXT, origin_id TEXT,
  data TEXT NOT NULL, created_at INTEGER, updated_at INTEGER);
CREATE INDEX IF NOT EXISTS ix_job_status ON job(status, updated_at);
CREATE INDEX IF NOT EXISTS ix_job_user ON job(user_id, created_at);
CREATE TABLE IF NOT EXISTS step (id INTEGER PRIMARY KEY, job_id TEXT NOT NULL, phase INTEGER, agent_id TEXT, kind TEXT, status TEXT, summary TEXT,
  input TEXT, output TEXT, trace_id TEXT, at INTEGER);
CREATE INDEX IF NOT EXISTS ix_step_job ON step(job_id, id);
CREATE TABLE IF NOT EXISTS approval (id TEXT PRIMARY KEY, job_id TEXT, agent_id TEXT, tool TEXT, args TEXT, risk TEXT, reason TEXT,
  status TEXT NOT NULL DEFAULT 'pending', decided_by TEXT, created_at INTEGER, decided_at INTEGER);
CREATE INDEX IF NOT EXISTS ix_approval_status ON approval(status, created_at);
CREATE TABLE IF NOT EXISTS inbox (id TEXT PRIMARY KEY, data TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'queued', chain_id TEXT, hop INTEGER DEFAULT 0, created_at INTEGER);
CREATE INDEX IF NOT EXISTS ix_inbox_q ON inbox(status, created_at);
CREATE TABLE IF NOT EXISTS usage (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, gateway TEXT NOT NULL, user_id TEXT, agent_id TEXT, job_id TEXT, project_id TEXT,
  provider TEXT, model TEXT, tool TEXT, in_tok INTEGER DEFAULT 0, out_tok INTEGER DEFAULT 0, cost_aed REAL DEFAULT 0, ms INTEGER DEFAULT 0, ok INTEGER DEFAULT 1);
CREATE INDEX IF NOT EXISTS ix_usage_at ON usage(at);
CREATE INDEX IF NOT EXISTS ix_usage_agent ON usage(agent_id, at);
CREATE INDEX IF NOT EXISTS ix_usage_user ON usage(user_id, at);
CREATE TABLE IF NOT EXISTS span (trace_id TEXT NOT NULL, span_id TEXT NOT NULL, parent_id TEXT, name TEXT, kind TEXT, start_ns INTEGER, end_ns INTEGER,
  status TEXT, user_id TEXT, agent_id TEXT, job_id TEXT, attrs TEXT, PRIMARY KEY(trace_id, span_id));
CREATE INDEX IF NOT EXISTS ix_span_start ON span(start_ns);
CREATE INDEX IF NOT EXISTS ix_span_agent ON span(agent_id, start_ns);
CREATE INDEX IF NOT EXISTS ix_span_job ON span(job_id);
CREATE TABLE IF NOT EXISTS audit (seq INTEGER PRIMARY KEY, at INTEGER, actor TEXT, action TEXT, target TEXT, detail TEXT, prev_hash TEXT, hash TEXT);
CREATE TABLE IF NOT EXISTS memory (id TEXT PRIMARY KEY, agent_id TEXT, text TEXT NOT NULL, source TEXT, pinned INTEGER DEFAULT 0, at INTEGER);
CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(id UNINDEXED, text, tokenize='unicode61 remove_diacritics 2');
CREATE TABLE IF NOT EXISTS memory_vec (id TEXT PRIMARY KEY, agent_id TEXT, user_id TEXT, project_id TEXT, vec TEXT, expires_at INTEGER);
CREATE INDEX IF NOT EXISTS ix_mem_vec_scope ON memory_vec(project_id, user_id, agent_id);
CREATE TABLE IF NOT EXISTS setting (key TEXT PRIMARY KEY, value TEXT);
"#;

/// Default prices (USD per million tokens). Users can edit them; unknown models cost 0 and are flagged.
const PRICES: &[(&str, &str, f64, f64)] = &[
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

pub struct Store { c: Mutex<Connection> }

fn e(x: rusqlite::Error) -> Error { Error::Internal(x.to_string()) }

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct UsageRow { pub gateway: String, pub user_id: String, pub agent_id: Option<String>, pub job_id: Option<String>, pub project_id: Option<String>,
    pub provider: String, pub model: String, pub tool: String, pub in_tok: u64, pub out_tok: u64, pub cost_aed: f64, pub ms: u64, pub ok: bool }

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
        let c = Connection::open(path).map_err(e)?;
        Self::init(c)
    }
    pub fn memory() -> Result<Self> { Self::init(Connection::open_in_memory().map_err(e)?) }
    fn init(c: Connection) -> Result<Self> {
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;").map_err(e)?;
        c.execute_batch(SCHEMA).map_err(e)?;
        c.pragma_update(None, "user_version", SCHEMA_VERSION).map_err(e)?;
        for (k, m, i, o) in PRICES { c.execute("INSERT OR IGNORE INTO model_price VALUES(?1,?2,?3,?4)", params![k, m, i, o]).map_err(e)?; }
        Ok(Store { c: Mutex::new(c) })
    }
    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> { self.c.lock().unwrap_or_else(|x| x.into_inner()) }

    // ------------------------------------------------ settings
    pub fn setting(&self, k: &str) -> Option<String> { self.conn().query_row("SELECT value FROM setting WHERE key=?1", [k], |r| r.get(0)).optional().ok().flatten() }
    pub fn set_setting(&self, k: &str, v: &str) -> Result<()> { self.conn().execute("INSERT INTO setting VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![k, v]).map_err(e)?; Ok(()) }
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
    pub fn save_agent(&self, a: &Agent) -> Result<()> {
        if a.name.trim().is_empty() { return Err(Error::Invalid("agent name required".into())); }
        if a.scope == osar_core::Scope::Project && a.project_id.is_none() { return Err(Error::Invalid("project agents need project_id".into())); }
        let now = now_ms();
        self.conn().execute("INSERT INTO agent(id,name,scope,project_id,data,enabled,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)
            ON CONFLICT(id) DO UPDATE SET name=?2, scope=?3, project_id=?4, data=?5, enabled=?6, updated_at=?7",
            params![a.id, a.name.trim(), if a.scope == osar_core::Scope::Project { "project" } else { "global" }, a.project_id, serde_json::to_string(a)?, a.enabled as i64, now])
            .map_err(|x| if x.to_string().contains("UNIQUE") { Error::Invalid(format!("an agent named {} already exists here", a.name)) } else { e(x) })?;
        Ok(())
    }
    pub fn agent(&self, id: &str) -> Result<Agent> {
        let d: String = self.conn().query_row("SELECT data FROM agent WHERE id=?1 OR lower(name)=lower(?1) ORDER BY project_id IS NULL LIMIT 1", [id], |r| r.get(0)).optional().map_err(e)?
            .ok_or_else(|| Error::NotFound(format!("agent {id}")))?;
        Ok(serde_json::from_str(&d)?)
    }
    /// Agents visible in a project: that project's agents + global ones (project agents first).
    pub fn agents(&self, project: Option<&str>) -> Result<Vec<Agent>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT data FROM agent WHERE scope='global' OR (?1 IS NOT NULL AND project_id=?1) ORDER BY scope='global', name").map_err(e)?;
        let v = st.query_map([project], |r| r.get::<_, String>(0)).map_err(e)?.filter_map(|r| r.ok()).filter_map(|s| serde_json::from_str(&s).ok()).collect();
        Ok(v)
    }
    pub fn all_agents(&self) -> Result<Vec<Agent>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT data FROM agent ORDER BY scope, name").map_err(e)?;
        let v = st.query_map([], |r| r.get::<_, String>(0)).map_err(e)?.filter_map(|r| r.ok()).filter_map(|s| serde_json::from_str(&s).ok()).collect();
        Ok(v)
    }
    pub fn delete_agent(&self, id: &str) -> Result<()> { self.conn().execute("DELETE FROM agent WHERE id=?1", [id]).map_err(e)?; Ok(()) }

    // ------------------------------------------------ providers (config only — secrets live in the OS keychain)
    pub fn save_provider(&self, id: &str, kind: &str, data: &Value, enabled: bool) -> Result<()> {
        self.conn().execute("INSERT INTO provider(id,kind,data,enabled,created_at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET kind=?2, data=?3, enabled=?4",
            params![id, kind, data.to_string(), enabled as i64, now_ms()]).map_err(e)?;
        Ok(())
    }
    pub fn providers(&self) -> Result<Vec<(String, String, Value, bool)>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, kind, data, enabled FROM provider ORDER BY created_at").map_err(e)?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null), r.get::<_, i64>(3)? != 0))).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    pub fn delete_provider(&self, id: &str) -> Result<()> { self.conn().execute("DELETE FROM provider WHERE id=?1", [id]).map_err(e)?; Ok(()) }
    /// Price in USD per million tokens for (provider kind, model): longest matching model prefix wins.
    pub fn price(&self, kind: &str, model: &str) -> Option<(f64, f64)> {
        self.conn().query_row("SELECT in_usd_mtok, out_usd_mtok FROM model_price WHERE provider_kind=?1 AND ?2 LIKE model_prefix||'%' ORDER BY length(model_prefix) DESC LIMIT 1",
            params![kind, model], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten()
    }
    pub fn set_price(&self, kind: &str, prefix: &str, i: f64, o: f64) -> Result<()> {
        self.conn().execute("INSERT INTO model_price VALUES(?1,?2,?3,?4) ON CONFLICT DO UPDATE SET in_usd_mtok=?3, out_usd_mtok=?4", params![kind, prefix, i, o]).map_err(e)?; Ok(())
    }

    // ------------------------------------------------ jobs
    pub fn save_job(&self, j: &Job) -> Result<()> {
        self.conn().execute("INSERT INTO job(id,title,status,user_id,project_id,origin_kind,origin_id,data,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
            ON CONFLICT(id) DO UPDATE SET title=?2, status=?3, data=?8, updated_at=?10",
            params![j.id, j.title, j.status.as_str(), j.principal.user_id, j.principal.project_id, serde_json::to_value(&j.origin.kind)?.as_str().unwrap_or(""), j.origin.id,
                serde_json::to_string(j)?, j.created_at, now_ms()]).map_err(e)?;
        Ok(())
    }
    pub fn job(&self, id: &str) -> Result<Job> {
        let d: String = self.conn().query_row("SELECT data FROM job WHERE id=?1", [id], |r| r.get(0)).optional().map_err(e)?.ok_or_else(|| Error::NotFound(format!("job {id}")))?;
        Ok(serde_json::from_str(&d)?)
    }
    pub fn jobs(&self, status: Option<&str>, limit: u32) -> Result<Vec<Job>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT data FROM job WHERE (?1 IS NULL OR status=?1) ORDER BY updated_at DESC LIMIT ?2").map_err(e)?;
        let v = st.query_map(params![status, limit.min(500)], |r| r.get::<_, String>(0)).map_err(e)?.filter_map(|r| r.ok()).filter_map(|s| serde_json::from_str(&s).ok()).collect();
        Ok(v)
    }
    /// Jobs that were mid-flight when the process stopped.
    pub fn unfinished_jobs(&self) -> Result<Vec<Job>> {
        let mut v = vec![];
        for s in [JobStatus::Planning, JobStatus::Running, JobStatus::Qa] { v.extend(self.jobs(Some(s.as_str()), 200)?); }
        Ok(v)
    }
    pub fn log_step(&self, job: &str, phase: Option<usize>, agent: Option<&str>, kind: &str, status: &str, summary: &str, input: Option<&str>, output: Option<&str>, trace: &str) -> Result<()> {
        self.conn().execute("INSERT INTO step(job_id,phase,agent_id,kind,status,summary,input,output,trace_id,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![job, phase.map(|p| p as i64), agent, kind, status, summary, input, output, trace, now_ms()]).map_err(e)?;
        Ok(())
    }
    pub fn steps(&self, job: &str) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, phase, agent_id, kind, status, summary, trace_id, at FROM step WHERE job_id=?1 ORDER BY id").map_err(e)?;
        let v = st.query_map([job], |r| Ok(json!({"n": r.get::<_, i64>(0)?, "phase": r.get::<_, Option<i64>>(1)?, "agent_id": r.get::<_, Option<String>>(2)?,
            "kind": r.get::<_, String>(3)?, "status": r.get::<_, String>(4)?, "summary": r.get::<_, String>(5)?, "trace_id": r.get::<_, Option<String>>(6)?, "at": r.get::<_, i64>(7)?})))
            .map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    /// Full step rows (with input/output) for a job, optionally one phase — used to rebuild agent transcripts.
    pub fn step_rows(&self, job: &str, phase: Option<usize>) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, phase, agent_id, kind, status, summary, input, output, trace_id, at FROM step WHERE job_id=?1 AND (?2 IS NULL OR phase=?2) ORDER BY id").map_err(e)?;
        let v = st.query_map(params![job, phase.map(|p| p as i64)], |r| Ok(json!({
            "id": r.get::<_, i64>(0)?, "phase": r.get::<_, Option<i64>>(1)?, "agent_id": r.get::<_, Option<String>>(2)?,
            "kind": r.get::<_, String>(3)?, "status": r.get::<_, String>(4)?, "summary": r.get::<_, String>(5)?, "input": r.get::<_, Option<String>>(6)?,
            "output": r.get::<_, Option<String>>(7)?, "trace_id": r.get::<_, Option<String>>(8)?, "at": r.get::<_, i64>(9)?}))).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    /// Step rows with `id <= max_step_id` (used for time-travel job forking & replay).
    pub fn step_rows_upto(&self, job: &str, max_step_id: i64) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, phase, agent_id, kind, status, summary, input, output, trace_id, at FROM step WHERE job_id=?1 AND id<=?2 ORDER BY id").map_err(e)?;
        let v = st.query_map(params![job, max_step_id], |r| Ok(json!({
            "id": r.get::<_, i64>(0)?, "phase": r.get::<_, Option<i64>>(1)?, "agent_id": r.get::<_, Option<String>>(2)?,
            "kind": r.get::<_, String>(3)?, "status": r.get::<_, String>(4)?, "summary": r.get::<_, String>(5)?, "input": r.get::<_, Option<String>>(6)?,
            "output": r.get::<_, Option<String>>(7)?, "trace_id": r.get::<_, Option<String>>(8)?, "at": r.get::<_, i64>(9)?}))).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    pub fn count_steps(&self, job: &str, agent: &str) -> u32 {
        self.conn().query_row("SELECT count(*) FROM step WHERE job_id=?1 AND agent_id=?2 AND kind IN ('llm','tool')", params![job, agent], |r| r.get::<_, i64>(0)).unwrap_or(0) as u32
    }

    // ------------------------------------------------ approvals
    pub fn create_approval(&self, job: Option<&str>, agent: &str, tool: &str, args: &Value, risk: &str, reason: &str) -> Result<String> {
        let id = new_id("apr");
        self.conn().execute("INSERT INTO approval(id,job_id,agent_id,tool,args,risk,reason,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, job, agent, tool, args.to_string(), risk, reason, now_ms()]).map_err(e)?;
        Ok(id)
    }
    pub fn approval(&self, id: &str) -> Result<Value> {
        self.conn().query_row("SELECT id,job_id,agent_id,tool,args,risk,reason,status,decided_by,created_at FROM approval WHERE id=?1", [id], |r| Ok(json!({
            "id": r.get::<_, String>(0)?, "job_id": r.get::<_, Option<String>>(1)?, "agent_id": r.get::<_, String>(2)?, "tool": r.get::<_, String>(3)?,
            "args": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or(Value::Null), "risk": r.get::<_, String>(5)?, "reason": r.get::<_, String>(6)?,
            "status": r.get::<_, String>(7)?, "decided_by": r.get::<_, Option<String>>(8)?, "created_at": r.get::<_, i64>(9)? }))).optional().map_err(e)?
            .ok_or_else(|| Error::NotFound(format!("approval {id}")))
    }
    pub fn approvals(&self, status: &str) -> Result<Vec<Value>> {
        let ids: Vec<String> = { let c = self.conn(); let mut st = c.prepare("SELECT id FROM approval WHERE status=?1 ORDER BY created_at DESC LIMIT 200").map_err(e)?;
            let v = st.query_map([status], |r| r.get(0)).map_err(e)?.filter_map(|r| r.ok()).collect(); v };
        ids.iter().map(|i| self.approval(i)).collect()
    }
    pub fn decide_approval(&self, id: &str, approve: bool, by: &str) -> Result<Value> {
        let n = self.conn().execute("UPDATE approval SET status=?2, decided_by=?3, decided_at=?4 WHERE id=?1 AND status='pending'",
            params![id, if approve { "approved" } else { "denied" }, by, now_ms()]).map_err(e)?;
        if n == 0 { return Err(Error::Invalid("approval not found or already decided".into())); }
        self.approval(id)
    }

    // ------------------------------------------------ inbox (mention bus)
    pub fn enqueue(&self, data: &Value, chain: &str, hop: u32) -> Result<String> {
        let id = new_id("msg");
        self.conn().execute("INSERT INTO inbox(id,data,chain_id,hop,created_at) VALUES(?1,?2,?3,?4,?5)", params![id, data.to_string(), chain, hop, now_ms()]).map_err(e)?;
        Ok(id)
    }
    /// Take the oldest queued message (atomically marks it taken).
    pub fn take(&self) -> Result<Option<(String, Value)>> {
        let c = self.conn();
        let row: Option<(String, String)> = c.query_row("SELECT id, data FROM inbox WHERE status='queued' ORDER BY created_at LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(e)?;
        if let Some((id, d)) = row { c.execute("UPDATE inbox SET status='taken' WHERE id=?1", [&id]).map_err(e)?; return Ok(Some((id, serde_json::from_str(&d)?))); }
        Ok(None)
    }
    pub fn done_msg(&self, id: &str) -> Result<()> { self.conn().execute("UPDATE inbox SET status='done' WHERE id=?1", [id]).map_err(e)?; Ok(()) }
    /// Messages exchanged between the same two agents in a chain (ping-pong guard).
    pub fn pair_count(&self, chain: &str, a: &str, b: &str) -> u32 {
        self.conn().query_row("SELECT count(*) FROM inbox WHERE chain_id=?1 AND ((json_extract(data,'$.from_agent')=?2 AND json_extract(data,'$.agent')=?3) OR (json_extract(data,'$.from_agent')=?3 AND json_extract(data,'$.agent')=?2))",
            params![chain, a, b], |r| r.get::<_, i64>(0)).unwrap_or(0) as u32
    }

    // ------------------------------------------------ usage + budgets
    pub fn record_usage(&self, u: &UsageRow) -> Result<()> {
        self.conn().execute("INSERT INTO usage(at,gateway,user_id,agent_id,job_id,project_id,provider,model,tool,in_tok,out_tok,cost_aed,ms,ok) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![now_ms(), u.gateway, u.user_id, u.agent_id, u.job_id, u.project_id, u.provider, u.model, u.tool, u.in_tok as i64, u.out_tok as i64, u.cost_aed, u.ms as i64, u.ok as i64]).map_err(e)?;
        Ok(())
    }
    /// Spend in AED since `since_ms` for a column/value pair (agent_id, provider, user_id).
    pub fn spend_aed(&self, col: &str, val: &str, since_ms: i64) -> f64 {
        if !["agent_id", "provider", "user_id", "project_id"].contains(&col) { return 0.0; }
        self.conn().query_row(&format!("SELECT COALESCE(SUM(cost_aed),0) FROM usage WHERE {col}=?1 AND at>=?2"), params![val, since_ms], |r| r.get(0)).unwrap_or(0.0)
    }
    pub fn calls_since(&self, agent: &str, since_ms: i64) -> u32 {
        self.conn().query_row("SELECT count(*) FROM usage WHERE agent_id=?1 AND gateway='llm' AND at>=?2", params![agent, since_ms], |r| r.get::<_, i64>(0)).unwrap_or(0) as u32
    }
    /// Usage grouped by a dimension (agent_id | user_id | provider | model | project_id | gateway | tool | day).
    pub fn usage_by(&self, group: &str, from_ms: i64, to_ms: i64) -> Result<Vec<Value>> {
        let col = match group { "agent" | "agent_id" => "agent_id", "user" | "user_id" => "user_id", "provider" => "provider", "model" => "model",
            "project" | "project_id" => "project_id", "gateway" => "gateway", "tool" => "tool", "day" => "date(at/1000,'unixepoch')", _ => return Err(Error::Invalid("unknown group".into())) };
        let c = self.conn();
        let mut st = c.prepare(&format!("SELECT {col} AS k, gateway, count(*), SUM(in_tok), SUM(out_tok), ROUND(SUM(cost_aed),4), CAST(AVG(ms) AS INTEGER), SUM(ok=0)
            FROM usage WHERE at BETWEEN ?1 AND ?2 GROUP BY 1, 2 ORDER BY 6 DESC, 3 DESC LIMIT 500")).map_err(e)?;
        let v = st.query_map(params![from_ms, to_ms], |r| Ok(json!({"key": r.get::<_, Option<String>>(0)?, "gateway": r.get::<_, String>(1)?, "calls": r.get::<_, i64>(2)?,
            "input_tokens": r.get::<_, Option<i64>>(3)?, "output_tokens": r.get::<_, Option<i64>>(4)?, "cost_aed": r.get::<_, Option<f64>>(5)?,
            "avg_ms": r.get::<_, Option<i64>>(6)?, "errors": r.get::<_, i64>(7)?}))).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }

    // ------------------------------------------------ spans
    pub fn traces(&self, agent: Option<&str>, user: Option<&str>, job: Option<&str>, kind: Option<&str>, limit: u32) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT trace_id, span_id, parent_id, name, kind, start_ns, end_ns, status, user_id, agent_id, job_id, attrs FROM span
            WHERE (?1 IS NULL OR agent_id=?1) AND (?2 IS NULL OR user_id=?2) AND (?3 IS NULL OR job_id=?3) AND (?4 IS NULL OR kind=?4)
            ORDER BY start_ns DESC LIMIT ?5").map_err(e)?;
        let v = st.query_map(params![agent, user, job, kind, limit.min(2000)], span_row).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    pub fn trace(&self, trace_id: &str) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT trace_id, span_id, parent_id, name, kind, start_ns, end_ns, status, user_id, agent_id, job_id, attrs FROM span WHERE trace_id=?1 ORDER BY start_ns").map_err(e)?;
        let v = st.query_map([trace_id], span_row).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    /// Delete raw spans older than `days` (usage rows are kept for rollups).
    pub fn prune_spans(&self, days: i64) -> Result<usize> {
        let cut = (now_ms() - days * 86_400_000) * 1_000_000;
        self.conn().execute("DELETE FROM span WHERE start_ns < ?1", [cut]).map_err(e)
    }

    // ------------------------------------------------ audit (append-only, hash chained)
    pub fn audit(&self, actor: &str, action: &str, target: &str, detail: &Value) -> Result<()> {
        let c = self.conn();
        let prev: String = c.query_row("SELECT hash FROM audit ORDER BY seq DESC LIMIT 1", [], |r| r.get(0)).optional().map_err(e)?.unwrap_or_default();
        let at = now_ms(); let d = detail.to_string();
        let h = hex::encode(Sha256::digest(format!("{prev}|{at}|{actor}|{action}|{target}|{d}").as_bytes()));
        c.execute("INSERT INTO audit(at,actor,action,target,detail,prev_hash,hash) VALUES(?1,?2,?3,?4,?5,?6,?7)", params![at, actor, action, target, d, prev, h]).map_err(e)?;
        Ok(())
    }
    pub fn verify_audit(&self) -> Result<(bool, i64)> {
        let c = self.conn();
        let mut st = c.prepare("SELECT seq, at, actor, action, target, detail, prev_hash, hash FROM audit ORDER BY seq").map_err(e)?;
        let mut prev = String::new(); let mut n = 0;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, String>(6)?, r.get::<_, String>(7)?))).map_err(e)?;
        for row in rows { let (_s, at, actor, action, target, d, p, h) = row.map_err(e)?;
            if p != prev || h != hex::encode(Sha256::digest(format!("{p}|{at}|{actor}|{action}|{target}|{d}").as_bytes())) { return Ok((false, n)); }
            prev = h; n += 1; }
        Ok((true, n))
    }
    pub fn audit_log(&self, limit: u32) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT seq, at, actor, action, target, detail FROM audit ORDER BY seq DESC LIMIT ?1").map_err(e)?;
        let v = st.query_map([limit.min(2000)], |r| Ok(json!({"seq": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "actor": r.get::<_, String>(2)?, "action": r.get::<_, String>(3)?,
            "target": r.get::<_, String>(4)?, "detail": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(Value::Null)}))).map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }

    // ------------------------------------------------ memory (local FTS + optional vector hybrid; Cognee via osar-memory)
    pub fn remember(&self, agent: Option<&str>, text: &str, source: &str) -> Result<String> {
        self.remember_scoped(agent, None, None, text, source, None, None)
    }
    pub fn remember_scoped(&self, agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, text: &str, source: &str, embedding: Option<&[f32]>, ttl_ms: Option<i64>) -> Result<String> {
        let id = new_id("mem"); let now = now_ms(); let exp = ttl_ms.map(|t| now + t);
        let vec_json = embedding.map(|v| serde_json::to_string(v).unwrap_or_default());
        let c = self.conn();
        c.execute("INSERT INTO memory(id,agent_id,text,source,at) VALUES(?1,?2,?3,?4,?5)", params![id, agent, text, source, now]).map_err(e)?;
        c.execute("INSERT INTO memory_fts(id,text) VALUES(?1,?2)", params![id, text]).map_err(e)?;
        c.execute("INSERT OR REPLACE INTO memory_vec(id,agent_id,user_id,project_id,vec,expires_at) VALUES(?1,?2,?3,?4,?5,?6)", params![id, agent, user_id, project_id, vec_json, exp]).map_err(e)?;
        Ok(id)
    }
    pub fn recall(&self, agent: Option<&str>, query: &str, limit: u32) -> Result<Vec<Value>> {
        self.recall_hybrid(agent, None, None, query, None, limit)
    }
    /// Hybrid recall combining SQLite FTS5 BM25 rank + cosine vector similarity via Reciprocal Rank Fusion (RRF),
    /// filtered by `(agent_id, user_id, project_id)` scope and TTL expiration.
    pub fn recall_hybrid(&self, agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, query: &str, query_vec: Option<&[f32]>, limit: u32) -> Result<Vec<Value>> {
        let now = now_ms();
        let c = self.conn();
        let mut fts_ranks: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut items: std::collections::HashMap<String, Value> = std::collections::HashMap::new();
        let q: String = query.split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() > 2).map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" OR ");
        if !q.is_empty() {
            let mut st = c.prepare(
                "SELECT m.id, m.text, m.agent_id, m.at FROM memory_fts f
                 JOIN memory m ON m.id=f.id
                 LEFT JOIN memory_vec v ON v.id=m.id
                 WHERE memory_fts MATCH ?1
                   AND (?2 IS NULL OR m.agent_id=?2 OR m.agent_id IS NULL)
                   AND (?3 IS NULL OR v.project_id IS NULL OR v.project_id=?3)
                   AND (?4 IS NULL OR v.user_id IS NULL OR v.user_id=?4)
                   AND (v.expires_at IS NULL OR v.expires_at > ?5)
                 ORDER BY bm25(memory_fts) LIMIT ?6"
            ).map_err(e)?;
            let rows = st.query_map(params![q, agent, project_id, user_id, now, (limit * 3).max(15)], |r| {
                Ok((r.get::<_, String>(0)?, json!({"id": r.get::<_, String>(0)?, "text": r.get::<_, String>(1)?, "agent_id": r.get::<_, Option<String>>(2)?, "at": r.get::<_, i64>(3)?})))
            }).map_err(e)?;
            for (rank, row) in rows.filter_map(|r| r.ok()).enumerate() {
                fts_ranks.insert(row.0.clone(), rank + 1);
                items.insert(row.0, row.1);
            }
        }
        let mut vec_ranks: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        if let Some(qv) = query_vec.filter(|v| !v.is_empty()) {
            let mut st = c.prepare(
                "SELECT m.id, m.text, m.agent_id, m.at, v.vec FROM memory_vec v
                 JOIN memory m ON m.id=v.id
                 WHERE v.vec IS NOT NULL
                   AND (?1 IS NULL OR m.agent_id=?1 OR m.agent_id IS NULL)
                   AND (?2 IS NULL OR v.project_id IS NULL OR v.project_id=?2)
                   AND (?3 IS NULL OR v.user_id IS NULL OR v.user_id=?3)
                   AND (v.expires_at IS NULL OR v.expires_at > ?4)
                 ORDER BY m.at DESC LIMIT 500"
            ).map_err(e)?;
            let mut scored: Vec<(f32, String, Value)> = st.query_map(params![agent, project_id, user_id, now], |r| {
                let id: String = r.get(0)?;
                let text: String = r.get(1)?;
                let ag: Option<String> = r.get(2)?;
                let at: i64 = r.get(3)?;
                let raw_vec: String = r.get(4)?;
                Ok((id, text, ag, at, raw_vec))
            }).map_err(e)?.filter_map(|r| r.ok()).filter_map(|(id, text, ag, at, raw_vec)| {
                let vec: Vec<f32> = serde_json::from_str(&raw_vec).ok()?;
                let sim = cosine(qv, &vec);
                if sim <= 0.05 { return None; }
                Some((sim, id.clone(), json!({"id": id, "text": text, "agent_id": ag, "at": at, "score": sim})))
            }).collect();
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            for (rank, (_, id, val)) in scored.into_iter().take((limit * 3).max(15) as usize).enumerate() {
                vec_ranks.insert(id.clone(), rank + 1);
                items.entry(id).or_insert(val);
            }
        }
        let mut fused: Vec<(f64, Value)> = items.into_iter().map(|(id, val)| {
            let rrf_fts = fts_ranks.get(&id).map(|&r| 1.0 / (60.0 + r as f64)).unwrap_or(0.0);
            let rrf_vec = vec_ranks.get(&id).map(|&r| 1.0 / (60.0 + r as f64)).unwrap_or(0.0);
            (rrf_fts + rrf_vec, val)
        }).collect();
        fused.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(fused.into_iter().take(limit as usize).map(|(_, v)| v).collect())
    }
    pub fn memories(&self, agent: Option<&str>) -> Result<Vec<Value>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, text, agent_id, source, pinned, at FROM memory WHERE (?1 IS NULL OR agent_id=?1) ORDER BY at DESC LIMIT 500").map_err(e)?;
        let v = st.query_map([agent], |r| Ok(json!({"id": r.get::<_, String>(0)?, "text": r.get::<_, String>(1)?, "agent_id": r.get::<_, Option<String>>(2)?, "source": r.get::<_, Option<String>>(3)?, "pinned": r.get::<_, i64>(4)? != 0, "at": r.get::<_, i64>(5)?})))
            .map_err(e)?.filter_map(|r| r.ok()).collect();
        Ok(v)
    }
    pub fn forget(&self, id: &str) -> Result<()> { let c = self.conn(); c.execute("DELETE FROM memory WHERE id=?1", [id]).map_err(e)?; c.execute("DELETE FROM memory_fts WHERE id=?1", [id]).map_err(e)?; c.execute("DELETE FROM memory_vec WHERE id=?1", [id]).map_err(e)?; Ok(()) }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    let mut dot = 0.0f32; let mut na = 0.0f32; let mut nb = 0.0f32;
    for (x, y) in a.iter().zip(b.iter()) { dot += x * y; na += x * x; nb += y * y; }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}

fn span_row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let (s, en): (i64, i64) = (r.get(5)?, r.get(6)?);
    Ok(json!({"trace_id": r.get::<_, String>(0)?, "span_id": r.get::<_, String>(1)?, "parent_id": r.get::<_, Option<String>>(2)?, "name": r.get::<_, Option<String>>(3)?,
        "kind": r.get::<_, Option<String>>(4)?, "start_ms": s / 1_000_000, "duration_ms": (en - s) / 1_000_000, "status": r.get::<_, Option<String>>(7)?,
        "user_id": r.get::<_, Option<String>>(8)?, "agent_id": r.get::<_, Option<String>>(9)?, "job_id": r.get::<_, Option<String>>(10)?,
        "attrs": serde_json::from_str::<Value>(&r.get::<_, Option<String>>(11)?.unwrap_or_default()).unwrap_or(Value::Null)}))
}

impl SpanSink for Store {
    fn write(&self, spans: &[SpanData]) {
        let mut c = self.conn();
        let Ok(tx) = c.transaction() else { return };
        for s in spans {
            let g = |k: &str| s.attrs.get(k).and_then(|v| v.as_str()).map(String::from);
            let _ = tx.execute("INSERT OR REPLACE INTO span VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)", params![s.trace_id, s.span_id, s.parent_id, s.name, s.kind,
                s.start_ns, s.end_ns, s.status, g("osar.user.id"), g("gen_ai.agent.id"), g("osar.job.id"), Value::Object(s.attrs.clone()).to_string()]);
        }
        let _ = tx.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agents_scopes_audit_memory_usage() {
        let s = Store::memory().unwrap();
        let g = Agent { id: "a1".into(), name: "Builder".into(), ..Default::default() };
        let p = Agent { id: "a2".into(), name: "SF Research".into(), scope: osar_core::Scope::Project, project_id: Some("p1".into()), ..Default::default() };
        s.save_agent(&g).unwrap(); s.save_agent(&p).unwrap();
        assert_eq!(s.agents(Some("p1")).unwrap()[0].name, "SF Research");
        assert_eq!(s.agents(None).unwrap().len(), 1);
        assert!(s.save_agent(&Agent { id: "a3".into(), name: "builder".into(), ..Default::default() }).is_err());
        s.audit("user:raj", "agent.create", "a1", &json!({})).unwrap(); s.audit("agent:a1", "tool.call", "tasks.create", &json!({"x":1})).unwrap();
        assert_eq!(s.verify_audit().unwrap(), (true, 2));
        s.remember(Some("a1"), "Raj prefers AED pricing", "chat").unwrap();
        assert_eq!(s.recall(Some("a1"), "pricing currency AED", 5).unwrap().len(), 1);
        s.record_usage(&UsageRow { gateway: "llm".into(), user_id: "raj".into(), agent_id: Some("a1".into()), provider: "openai".into(), model: "gpt-4o".into(), cost_aed: 0.5, ok: true, ..Default::default() }).unwrap();
        assert!((s.spend_aed("agent_id", "a1", 0) - 0.5).abs() < 1e-9);
        assert_eq!(s.usage_by("agent", 0, i64::MAX).unwrap()[0]["calls"], 1);
        assert_eq!(s.price("anthropic", "claude-sonnet-4-5").unwrap().0, 3.0);
    }
}
