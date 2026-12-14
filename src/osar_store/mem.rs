//! In-memory backend: same semantics as the SQLite store, no database, no dependencies.
//! Used for `--no-persist` sessions and as the fallback in builds without the `sqlite` feature.

use super::{cosine, UsageRow, PRICES};
use crate::osar_core::{new_id, now_ms, Agent, Error, Job, Result};
use crate::osar_telemetry::SpanData;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone)]
struct StepRow { id: i64, job_id: String, phase: Option<usize>, agent_id: Option<String>, kind: String, status: String, summary: String, input: Option<String>, output: Option<String>, trace_id: String, at: i64 }

#[derive(Clone)]
struct ApprovalRow { id: String, job_id: Option<String>, agent_id: String, tool: String, args: Value, risk: String, reason: String, status: String, decided_by: Option<String>, created_at: i64 }

#[derive(Clone)]
struct InboxRow { id: String, data: Value, status: String, chain_id: String, created_at: i64 }

#[derive(Clone)]
struct MemRow { id: String, agent_id: Option<String>, text: String, source: String, pinned: bool, at: i64 }

#[derive(Clone)]
struct VecRow { user_id: Option<String>, project_id: Option<String>, vec: Option<Vec<f32>>, expires_at: Option<i64> }

#[derive(Clone)]
struct AuditRow { at: i64, actor: String, action: String, target: String, detail: String, prev_hash: String, hash: String }

#[derive(Default)]
struct State {
    settings: HashMap<String, String>,
    agents: HashMap<String, Agent>,
    providers: HashMap<String, (String, Value, bool, i64)>,
    prices: Vec<(String, String, f64, f64)>,
    jobs: HashMap<String, Job>,
    job_updated: HashMap<String, i64>,
    steps: Vec<StepRow>,
    approvals: HashMap<String, ApprovalRow>,
    inbox: Vec<InboxRow>,
    usage: Vec<(i64, UsageRow)>,
    spans: HashMap<(String, String), SpanData>,
    audit: Vec<AuditRow>,
    memory: HashMap<String, MemRow>,
    memvec: HashMap<String, VecRow>,
}

pub struct MemStore { s: Mutex<State> }

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// UTC `yyyy-mm-dd` for a unix-ms timestamp (matches SQLite `date(at/1000,'unixepoch')`).
fn day_utc(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    // civil-from-days (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

impl MemStore {
    pub fn new() -> Self {
        let mut s = State::default();
        for (k, m, i, o) in PRICES { s.prices.push((k.to_string(), m.to_string(), *i, *o)); }
        Self { s: Mutex::new(s) }
    }
    fn st(&self) -> std::sync::MutexGuard<'_, State> { self.s.lock().unwrap_or_else(|x| x.into_inner()) }

    // ------------------------------------------------ settings
    pub fn setting(&self, k: &str) -> Option<String> { self.st().settings.get(k).cloned() }
    pub fn set_setting(&self, k: &str, v: &str) -> Result<()> { self.st().settings.insert(k.into(), v.into()); Ok(()) }

    // ------------------------------------------------ agents
    pub fn save_agent(&self, a: &Agent) -> Result<()> {
        if a.name.trim().is_empty() { return Err(Error::Invalid("agent name required".into())); }
        if a.scope == crate::osar_core::Scope::Project && a.project_id.is_none() { return Err(Error::Invalid("project agents need project_id".into())); }
        let mut s = self.st();
        let key = (a.name.trim().to_lowercase(), a.project_id.clone().unwrap_or_default());
        if s.agents.values().any(|o| o.id != a.id && (o.name.to_lowercase(), o.project_id.clone().unwrap_or_default()) == key) {
            return Err(Error::Invalid(format!("an agent named {} already exists here", a.name)));
        }
        s.agents.insert(a.id.clone(), a.clone());
        Ok(())
    }
    pub fn agent(&self, id: &str) -> Result<Agent> {
        let s = self.st();
        let mut cands: Vec<&Agent> = s.agents.values().filter(|a| a.id == id || a.name.to_lowercase() == id.to_lowercase()).collect();
        cands.sort_by_key(|a| a.project_id.is_none());
        cands.first().map(|a| (*a).clone()).ok_or_else(|| Error::NotFound(format!("agent {id}")))
    }
    pub fn agents(&self, project: Option<&str>) -> Result<Vec<Agent>> {
        let s = self.st();
        let mut v: Vec<Agent> = s.agents.values()
            .filter(|a| a.scope != crate::osar_core::Scope::Project || project.is_some_and(|p| a.project_id.as_deref() == Some(p)))
            .cloned().collect();
        v.sort_by(|a, b| (a.scope != crate::osar_core::Scope::Project).cmp(&(b.scope != crate::osar_core::Scope::Project)).then(a.name.cmp(&b.name)));
        Ok(v)
    }
    pub fn all_agents(&self) -> Result<Vec<Agent>> {
        let s = self.st();
        let mut v: Vec<Agent> = s.agents.values().cloned().collect();
        v.sort_by(|a, b| (a.scope == crate::osar_core::Scope::Project).cmp(&(b.scope == crate::osar_core::Scope::Project)).then(a.name.cmp(&b.name)));
        Ok(v)
    }
    pub fn delete_agent(&self, id: &str) -> Result<()> { self.st().agents.remove(id); Ok(()) }

    // ------------------------------------------------ providers
    pub fn save_provider(&self, id: &str, kind: &str, data: &Value, enabled: bool) -> Result<()> {
        let mut s = self.st();
        let created = s.providers.get(id).map(|p| p.3).unwrap_or_else(now_ms);
        s.providers.insert(id.into(), (kind.into(), data.clone(), enabled, created));
        Ok(())
    }
    pub fn providers(&self) -> Result<Vec<(String, String, Value, bool)>> {
        let s = self.st();
        let mut v: Vec<(String, String, Value, bool, i64)> = s.providers.iter().map(|(id, (k, d, e, at))| (id.clone(), k.clone(), d.clone(), *e, *at)).collect();
        v.sort_by_key(|p| p.4);
        Ok(v.into_iter().map(|(id, k, d, e, _)| (id, k, d, e)).collect())
    }
    pub fn delete_provider(&self, id: &str) -> Result<()> { self.st().providers.remove(id); Ok(()) }
    pub fn price(&self, kind: &str, model: &str) -> Option<(f64, f64)> {
        let s = self.st();
        s.prices.iter().filter(|(k, p, _, _)| k == kind && model.starts_with(p.as_str()))
            .max_by_key(|(_, p, _, _)| p.len()).map(|(_, _, i, o)| (*i, *o))
    }
    pub fn set_price(&self, kind: &str, prefix: &str, i: f64, o: f64) -> Result<()> {
        let mut s = self.st();
        if let Some(p) = s.prices.iter_mut().find(|(k, p, _, _)| k == kind && p == prefix) { p.2 = i; p.3 = o; }
        else { s.prices.push((kind.into(), prefix.into(), i, o)); }
        Ok(())
    }

    // ------------------------------------------------ jobs
    pub fn save_job(&self, j: &Job) -> Result<()> {
        let mut s = self.st();
        s.jobs.insert(j.id.clone(), j.clone());
        s.job_updated.insert(j.id.clone(), now_ms());
        Ok(())
    }
    pub fn job(&self, id: &str) -> Result<Job> { self.st().jobs.get(id).cloned().ok_or_else(|| Error::NotFound(format!("job {id}"))) }
    pub fn jobs(&self, status: Option<&str>, limit: u32) -> Result<Vec<Job>> {
        let s = self.st();
        let mut v: Vec<(&Job, i64)> = s.jobs.values()
            .filter(|j| status.is_none_or(|st| j.status.as_str() == st))
            .map(|j| (j, s.job_updated.get(&j.id).copied().unwrap_or(0))).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        Ok(v.into_iter().take(limit.min(500) as usize).map(|(j, _)| j.clone()).collect())
    }
    pub fn log_step(&self, job: &str, phase: Option<usize>, agent: Option<&str>, kind: &str, status: &str, summary: &str, input: Option<&str>, output: Option<&str>, trace: &str) -> Result<()> {
        let mut s = self.st();
        let id = s.steps.len() as i64 + 1;
        s.steps.push(StepRow { id, job_id: job.into(), phase, agent_id: agent.map(String::from), kind: kind.into(), status: status.into(), summary: summary.into(), input: input.map(String::from), output: output.map(String::from), trace_id: trace.into(), at: now_ms() });
        Ok(())
    }
    pub fn steps(&self, job: &str) -> Result<Vec<Value>> {
        let s = self.st();
        Ok(s.steps.iter().filter(|r| r.job_id == job).map(|r| json!({"n": r.id, "phase": r.phase, "agent_id": r.agent_id, "kind": r.kind, "status": r.status, "summary": r.summary, "trace_id": r.trace_id, "at": r.at})).collect())
    }
    pub fn step_rows(&self, job: &str, phase: Option<usize>) -> Result<Vec<Value>> {
        let s = self.st();
        Ok(s.steps.iter().filter(|r| r.job_id == job && phase.is_none_or(|p| r.phase == Some(p))).map(Self::step_json).collect())
    }
    pub fn step_rows_upto(&self, job: &str, max_step_id: i64) -> Result<Vec<Value>> {
        let s = self.st();
        Ok(s.steps.iter().filter(|r| r.job_id == job && r.id <= max_step_id).map(Self::step_json).collect())
    }
    fn step_json(r: &StepRow) -> Value {
        json!({"id": r.id, "phase": r.phase, "agent_id": r.agent_id, "kind": r.kind, "status": r.status, "summary": r.summary, "input": r.input, "output": r.output, "trace_id": r.trace_id, "at": r.at})
    }
    pub fn count_steps(&self, job: &str, agent: &str) -> u32 {
        self.st().steps.iter().filter(|r| r.job_id == job && r.agent_id.as_deref() == Some(agent) && (r.kind == "llm" || r.kind == "tool")).count() as u32
    }

    // ------------------------------------------------ approvals
    pub fn create_approval(&self, job: Option<&str>, agent: &str, tool: &str, args: &Value, risk: &str, reason: &str) -> Result<String> {
        let id = new_id("apr");
        self.st().approvals.insert(id.clone(), ApprovalRow { id: id.clone(), job_id: job.map(String::from), agent_id: agent.into(), tool: tool.into(), args: args.clone(), risk: risk.into(), reason: reason.into(), status: "pending".into(), decided_by: None, created_at: now_ms() });
        Ok(id)
    }
    pub fn approval(&self, id: &str) -> Result<Value> {
        self.st().approvals.get(id).map(Self::approval_json).ok_or_else(|| Error::NotFound(format!("approval {id}")))
    }
    fn approval_json(a: &ApprovalRow) -> Value {
        json!({"id": a.id, "job_id": a.job_id, "agent_id": a.agent_id, "tool": a.tool, "args": a.args, "risk": a.risk, "reason": a.reason, "status": a.status, "decided_by": a.decided_by, "created_at": a.created_at})
    }
    pub fn approvals(&self, status: &str) -> Result<Vec<Value>> {
        let s = self.st();
        let mut v: Vec<&ApprovalRow> = s.approvals.values().filter(|a| a.status == status).collect();
        v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(v.into_iter().take(200).map(Self::approval_json).collect())
    }
    pub fn decide_approval(&self, id: &str, approve: bool, by: &str) -> Result<Value> {
        let mut s = self.st();
        let a = s.approvals.get_mut(id).filter(|a| a.status == "pending").ok_or_else(|| Error::Invalid("approval not found or already decided".into()))?;
        a.status = if approve { "approved" } else { "denied" }.into();
        a.decided_by = Some(by.into());
        Ok(Self::approval_json(a))
    }

    // ------------------------------------------------ inbox (mention bus)
    pub fn enqueue(&self, data: &Value, chain: &str, hop: u32) -> Result<String> {
        let id = new_id("msg");
        let _ = hop;
        self.st().inbox.push(InboxRow { id: id.clone(), data: data.clone(), status: "queued".into(), chain_id: chain.into(), created_at: now_ms() });
        Ok(id)
    }
    pub fn take(&self) -> Result<Option<(String, Value)>> {
        let mut s = self.st();
        let idx = s.inbox.iter().enumerate().filter(|(_, r)| r.status == "queued").min_by_key(|(_, r)| r.created_at).map(|(i, _)| i);
        if let Some(i) = idx { s.inbox[i].status = "taken".into(); return Ok(Some((s.inbox[i].id.clone(), s.inbox[i].data.clone()))); }
        Ok(None)
    }
    pub fn done_msg(&self, id: &str) -> Result<()> {
        if let Some(r) = self.st().inbox.iter_mut().find(|r| r.id == id) { r.status = "done".into(); }
        Ok(())
    }
    pub fn pair_count(&self, chain: &str, a: &str, b: &str) -> u32 {
        self.st().inbox.iter().filter(|r| {
            if r.chain_id != chain { return false; }
            let f = r.data["from_agent"].as_str().unwrap_or("");
            let t = r.data["agent"].as_str().unwrap_or("");
            (f == a && t == b) || (f == b && t == a)
        }).count() as u32
    }

    // ------------------------------------------------ usage + budgets
    pub fn record_usage(&self, u: &UsageRow) -> Result<()> { self.st().usage.push((now_ms(), u.clone())); Ok(()) }
    pub fn spend_aed(&self, col: &str, val: &str, since_ms: i64) -> f64 {
        if !["agent_id", "provider", "user_id", "project_id"].contains(&col) { return 0.0; }
        self.st().usage.iter().filter(|(at, u)| *at >= since_ms && Self::usage_col(u, col).as_deref() == Some(val)).map(|(_, u)| u.cost_aed).sum()
    }
    fn usage_col(u: &UsageRow, col: &str) -> Option<String> {
        match col { "agent_id" => u.agent_id.clone(), "provider" => Some(u.provider.clone()), "user_id" => Some(u.user_id.clone()), "project_id" => u.project_id.clone(), _ => None }
    }
    pub fn calls_since(&self, agent: &str, since_ms: i64) -> u32 {
        self.st().usage.iter().filter(|(at, u)| *at >= since_ms && u.agent_id.as_deref() == Some(agent) && u.gateway == "llm").count() as u32
    }
    pub fn usage_by(&self, group: &str, from_ms: i64, to_ms: i64) -> Result<Vec<Value>> {
        let col = match group { "agent" | "agent_id" => "agent_id", "user" | "user_id" => "user_id", "provider" => "provider", "model" => "model",
            "project" | "project_id" => "project_id", "gateway" => "gateway", "tool" => "tool", "day" => "day", _ => return Err(Error::Invalid("unknown group".into())) };
        let s = self.st();
        let mut groups: HashMap<(Option<String>, String), (i64, i64, i64, f64, i64, i64)> = HashMap::new();
        for (at, u) in s.usage.iter().filter(|(at, _)| *at >= from_ms && *at <= to_ms) {
            let key = if col == "day" { Some(day_utc(*at)) } else if col == "model" { Some(u.model.clone()) } else if col == "gateway" { Some(u.gateway.clone()) } else if col == "tool" { Some(u.tool.clone()) } else { Self::usage_col(u, col) };
            let e = groups.entry((key, u.gateway.clone())).or_default();
            e.0 += 1; e.1 += u.in_tok as i64; e.2 += u.out_tok as i64; e.3 += u.cost_aed; e.4 += u.ms as i64; e.5 += !u.ok as i64;
        }
        let mut v: Vec<Value> = groups.into_iter().map(|((key, gateway), (calls, it, ot, cost, ms, err))| {
            json!({"key": key, "gateway": gateway, "calls": calls, "input_tokens": it, "output_tokens": ot,
                "cost_aed": (cost * 10000.0).round() / 10000.0, "avg_ms": ms / calls, "errors": err})
        }).collect();
        v.sort_by(|a, b| b["cost_aed"].as_f64().unwrap_or(0.0).partial_cmp(&a["cost_aed"].as_f64().unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal)
            .then(b["calls"].as_i64().unwrap_or(0).cmp(&a["calls"].as_i64().unwrap_or(0))));
        v.truncate(500);
        Ok(v)
    }

    /// Per-(provider, model) rollup for capability profiles (spec v2 §2.2).
    pub fn usage_by_model(&self, from_ms: i64, to_ms: i64) -> Result<Vec<Value>> {
        let s = self.st();
        let mut groups: HashMap<(String, String), (i64, i64, i64, f64)> = HashMap::new();
        for (_, u) in s.usage.iter().filter(|(at, u)| *at >= from_ms && *at <= to_ms && !u.provider.is_empty()) {
            let e = groups.entry((u.provider.clone(), u.model.clone())).or_default();
            e.0 += 1; e.1 += !u.ok as i64; e.2 += u.ms as i64; e.3 += u.cost_aed;
        }
        let mut v: Vec<Value> = groups.into_iter().map(|((provider, model), (calls, err, ms, cost))| {
            json!({"provider": provider, "model": model, "calls": calls, "errors": err,
                "avg_ms": ms / calls, "cost_aed": (cost * 10000.0).round() / 10000.0})
        }).collect();
        v.sort_by(|a, b| b["calls"].as_i64().unwrap_or(0).cmp(&a["calls"].as_i64().unwrap_or(0)));
        v.truncate(500);
        Ok(v)
    }

    // ------------------------------------------------ spans
    pub fn write_spans(&self, spans: &[SpanData]) {
        let mut s = self.st();
        for sp in spans { s.spans.insert((sp.trace_id.clone(), sp.span_id.clone()), sp.clone()); }
    }
    fn span_json(sp: &SpanData) -> Value {
        let g = |k: &str| sp.attrs.get(k).and_then(|v| v.as_str()).map(String::from);
        json!({"trace_id": sp.trace_id, "span_id": sp.span_id, "parent_id": sp.parent_id, "name": sp.name, "kind": sp.kind,
            "start_ms": sp.start_ns / 1_000_000, "duration_ms": (sp.end_ns - sp.start_ns) / 1_000_000, "status": sp.status,
            "user_id": g("osar.user.id"), "agent_id": g("gen_ai.agent.id"), "job_id": g("osar.job.id"), "attrs": Value::Object(sp.attrs.clone())})
    }
    pub fn traces(&self, agent: Option<&str>, user: Option<&str>, job: Option<&str>, kind: Option<&str>, limit: u32) -> Result<Vec<Value>> {
        let s = self.st();
        let g = |sp: &SpanData, k: &str| sp.attrs.get(k).and_then(|v| v.as_str()).map(String::from);
        let mut v: Vec<&SpanData> = s.spans.values().filter(|sp| {
            agent.is_none_or(|a| g(sp, "gen_ai.agent.id").as_deref() == Some(a))
                && user.is_none_or(|u| g(sp, "osar.user.id").as_deref() == Some(u))
                && job.is_none_or(|j| g(sp, "osar.job.id").as_deref() == Some(j))
                && kind.is_none_or(|k| sp.kind == k)
        }).collect();
        v.sort_by(|a, b| b.start_ns.cmp(&a.start_ns));
        Ok(v.into_iter().take(limit.min(2000) as usize).map(Self::span_json).collect())
    }
    pub fn trace(&self, trace_id: &str) -> Result<Vec<Value>> {
        let s = self.st();
        let mut v: Vec<&SpanData> = s.spans.values().filter(|sp| sp.trace_id == trace_id).collect();
        v.sort_by_key(|sp| sp.start_ns);
        Ok(v.into_iter().map(Self::span_json).collect())
    }
    pub fn prune_spans(&self, days: i64) -> Result<usize> {
        let cut = (now_ms() - days * 86_400_000) * 1_000_000;
        let mut s = self.st();
        let before = s.spans.len();
        s.spans.retain(|_, sp| sp.start_ns >= cut);
        Ok(before - s.spans.len())
    }

    // ------------------------------------------------ audit (append-only, hash chained)
    pub fn audit(&self, actor: &str, action: &str, target: &str, detail: &Value) -> Result<()> {
        let mut s = self.st();
        let prev = s.audit.last().map(|a| a.hash.clone()).unwrap_or_default();
        let at = now_ms(); let d = detail.to_string();
        let hash = hex::encode(Sha256::digest(format!("{prev}|{at}|{actor}|{action}|{target}|{d}").as_bytes()));
        s.audit.push(AuditRow { at, actor: actor.into(), action: action.into(), target: target.into(), detail: d, prev_hash: prev, hash });
        Ok(())
    }
    pub fn verify_audit(&self) -> Result<(bool, i64)> {
        let s = self.st();
        let mut prev = String::new(); let mut n = 0;
        for a in &s.audit {
            if a.prev_hash != prev || a.hash != hex::encode(Sha256::digest(format!("{}|{}|{}|{}|{}|{}", a.prev_hash, a.at, a.actor, a.action, a.target, a.detail).as_bytes())) { return Ok((false, n)); }
            prev = a.hash.clone(); n += 1;
        }
        Ok((true, n))
    }
    pub fn audit_log(&self, limit: u32) -> Result<Vec<Value>> {
        let s = self.st();
        Ok(s.audit.iter().enumerate().rev().take(limit.min(2000) as usize).map(|(i, a)| {
            json!({"seq": i as i64 + 1, "at": a.at, "actor": a.actor, "action": a.action, "target": a.target,
                "detail": serde_json::from_str::<Value>(&a.detail).unwrap_or(Value::Null)})
        }).collect())
    }

    // ------------------------------------------------ memory (keyword + optional vector hybrid)
    pub fn remember_scoped(&self, agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, text: &str, source: &str, embedding: Option<&[f32]>, ttl_ms: Option<i64>) -> Result<String> {
        let id = new_id("mem"); let now = now_ms();
        let mut s = self.st();
        s.memory.insert(id.clone(), MemRow { id: id.clone(), agent_id: agent.map(String::from), text: text.into(), source: source.into(), pinned: false, at: now });
        s.memvec.insert(id.clone(), VecRow { user_id: user_id.map(String::from), project_id: project_id.map(String::from), vec: embedding.map(|v| v.to_vec()), expires_at: ttl_ms.map(|t| now + t) });
        Ok(id)
    }
    fn scope_ok(m: &MemRow, v: Option<&VecRow>, agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, now: i64) -> bool {
        agent.is_none_or(|a| m.agent_id.is_none() || m.agent_id.as_deref() == Some(a))
            && project_id.is_none_or(|p| v.and_then(|v| v.project_id.as_deref()).is_none_or(|vp| vp == p))
            && user_id.is_none_or(|u| v.and_then(|v| v.user_id.as_deref()).is_none_or(|vu| vu == u))
            && v.and_then(|v| v.expires_at).is_none_or(|e| e > now)
    }
    pub fn recall_hybrid(&self, agent: Option<&str>, user_id: Option<&str>, project_id: Option<&str>, query: &str, query_vec: Option<&[f32]>, limit: u32) -> Result<Vec<Value>> {
        let now = now_ms();
        let s = self.st();
        let top_n = (limit * 3).max(15) as usize;
        let q_words: Vec<String> = query.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(|w| w.to_lowercase()).collect();
        let mut fts_ranks: HashMap<String, usize> = HashMap::new();
        let mut items: HashMap<String, Value> = HashMap::new();
        if !q_words.is_empty() {
            let mut scored: Vec<(usize, usize, i64, &MemRow)> = s.memory.values()
                .filter(|m| Self::scope_ok(m, s.memvec.get(&m.id), agent, user_id, project_id, now))
                .filter_map(|m| {
                    let toks = tokens(&m.text);
                    let hits = q_words.iter().filter(|w| toks.contains(w)).count();
                    if hits == 0 { None } else { Some((hits, toks.len(), m.at, m)) }
                }).collect();
            // bm25 approximation: more matched words first, shorter documents first, newest first
            scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)));
            for (rank, (_, _, _, m)) in scored.into_iter().take(top_n).enumerate() {
                fts_ranks.insert(m.id.clone(), rank + 1);
                items.insert(m.id.clone(), json!({"id": m.id, "text": m.text, "agent_id": m.agent_id, "at": m.at}));
            }
        }
        let mut vec_ranks: HashMap<String, usize> = HashMap::new();
        if let Some(qv) = query_vec.filter(|v| !v.is_empty()) {
            let mut recent: Vec<&MemRow> = s.memory.values()
                .filter(|m| s.memvec.get(&m.id).and_then(|v| v.vec.as_ref()).is_some())
                .filter(|m| Self::scope_ok(m, s.memvec.get(&m.id), agent, user_id, project_id, now))
                .collect();
            recent.sort_by(|a, b| b.at.cmp(&a.at));
            let mut scored: Vec<(f32, &MemRow)> = recent.into_iter().take(500).filter_map(|m| {
                let v = s.memvec.get(&m.id)?.vec.as_ref()?;
                let sim = cosine(qv, v);
                if sim <= 0.05 { None } else { Some((sim, m)) }
            }).collect();
            scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            for (rank, (sim, m)) in scored.into_iter().take(top_n).enumerate() {
                vec_ranks.insert(m.id.clone(), rank + 1);
                items.entry(m.id.clone()).or_insert_with(|| json!({"id": m.id, "text": m.text, "agent_id": m.agent_id, "at": m.at, "score": sim}));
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
        let s = self.st();
        let mut v: Vec<&MemRow> = s.memory.values().filter(|m| agent.is_none_or(|a| m.agent_id.as_deref() == Some(a))).collect();
        v.sort_by(|a, b| b.at.cmp(&a.at));
        Ok(v.into_iter().take(500).map(|m| json!({"id": m.id, "text": m.text, "agent_id": m.agent_id, "source": m.source, "pinned": m.pinned, "at": m.at})).collect())
    }
    pub fn forget(&self, id: &str) -> Result<()> {
        let mut s = self.st();
        s.memory.remove(id); s.memvec.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::Scope;
    #[test]
    fn agents_scopes_audit_memory_usage() {
        let s = MemStore::new();
        let g = Agent { id: "a1".into(), name: "Builder".into(), ..Default::default() };
        let p = Agent { id: "a2".into(), name: "SF Research".into(), scope: Scope::Project, project_id: Some("p1".into()), ..Default::default() };
        s.save_agent(&g).unwrap(); s.save_agent(&p).unwrap();
        assert_eq!(s.agents(Some("p1")).unwrap()[0].name, "SF Research");
        assert_eq!(s.agents(None).unwrap().len(), 1);
        assert!(s.save_agent(&Agent { id: "a3".into(), name: "builder".into(), ..Default::default() }).is_err());
        s.audit("user:raj", "agent.create", "a1", &json!({})).unwrap(); s.audit("agent:a1", "tool.call", "tasks.create", &json!({"x":1})).unwrap();
        assert_eq!(s.verify_audit().unwrap(), (true, 2));
        s.remember_scoped(Some("a1"), None, None, "Raj prefers AED pricing", "chat", None, None).unwrap();
        assert_eq!(s.recall_hybrid(Some("a1"), None, None, "pricing currency AED", None, 5).unwrap().len(), 1);
        s.record_usage(&UsageRow { gateway: "llm".into(), user_id: "raj".into(), agent_id: Some("a1".into()), provider: "openai".into(), model: "gpt-4o".into(), cost_aed: 0.5, ok: true, ..Default::default() }).unwrap();
        assert!((s.spend_aed("agent_id", "a1", 0) - 0.5).abs() < 1e-9);
        assert_eq!(s.usage_by("agent", 0, i64::MAX).unwrap()[0]["calls"], 1);
        assert_eq!(s.price("anthropic", "claude-sonnet-4-5").unwrap().0, 3.0);
    }
}