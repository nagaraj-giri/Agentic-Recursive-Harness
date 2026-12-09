//! Async [`StoreBackend`] abstraction keeping SQLite as the zero-config default while providing
//! a clean seam and PostgreSQL (+ `pgvector`) migration schema for multi-replica cloud deployments.
use crate::osar_store::{Store, UsageRow};
use async_trait::async_trait;
use crate::osar_core::{Agent, Error, Job, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

#[async_trait]
pub trait StoreBackend: Send + Sync {
    fn kind(&self) -> &str;
    async fn save_agent(&self, a: &Agent) -> Result<()>;
    async fn agent(&self, id: &str) -> Result<Agent>;
    async fn all_agents(&self) -> Result<Vec<Agent>>;
    async fn save_job(&self, j: &Job) -> Result<()>;
    async fn job(&self, id: &str) -> Result<Job>;
    async fn jobs(&self, status: Option<&str>, limit: u32) -> Result<Vec<Job>>;
    async fn log_step(&self, job: &str, phase: Option<usize>, agent: Option<&str>, kind: &str, status: &str, summary: &str, input: Option<&str>, output: Option<&str>, trace: &str) -> Result<()>;
    async fn step_rows(&self, job: &str, phase: Option<usize>) -> Result<Vec<Value>>;
    async fn record_usage(&self, u: &UsageRow) -> Result<()>;
    async fn audit(&self, actor: &str, action: &str, target: &str, detail: &Value) -> Result<()>;
    async fn verify_audit(&self) -> Result<(bool, i64)>;
}

/// Local backend wrapping [`Store`] (durable SQLite by default, in-memory on request/fallback).
pub struct SqliteBackend(pub Arc<Store>);

#[async_trait]
impl StoreBackend for SqliteBackend {
    fn kind(&self) -> &str { self.0.kind() }
    async fn save_agent(&self, a: &Agent) -> Result<()> { self.0.save_agent(a) }
    async fn agent(&self, id: &str) -> Result<Agent> { self.0.agent(id) }
    async fn all_agents(&self) -> Result<Vec<Agent>> { self.0.all_agents() }
    async fn save_job(&self, j: &Job) -> Result<()> { self.0.save_job(j) }
    async fn job(&self, id: &str) -> Result<Job> { self.0.job(id) }
    async fn jobs(&self, status: Option<&str>, limit: u32) -> Result<Vec<Job>> { self.0.jobs(status, limit) }
    async fn log_step(&self, job: &str, phase: Option<usize>, agent: Option<&str>, kind: &str, status: &str, summary: &str, input: Option<&str>, output: Option<&str>, trace: &str) -> Result<()> {
        self.0.log_step(job, phase, agent, kind, status, summary, input, output, trace)
    }
    async fn step_rows(&self, job: &str, phase: Option<usize>) -> Result<Vec<Value>> { self.0.step_rows(job, phase) }
    async fn record_usage(&self, u: &UsageRow) -> Result<()> { self.0.record_usage(u) }
    async fn audit(&self, actor: &str, action: &str, target: &str, detail: &Value) -> Result<()> { self.0.audit(actor, action, target, detail) }
    async fn verify_audit(&self) -> Result<(bool, i64)> { self.0.verify_audit() }
}

/// Configuration for PostgreSQL + `pgvector` multi-replica deployments.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostgresConfig {
    pub url: String,
    #[serde(default = "d16")] pub max_connections: u32,
    #[serde(default)] pub enable_pgvector: bool,
}
fn d16() -> u32 { 16 }

impl PostgresConfig {
    pub fn validate(&self) -> Result<()> {
        if !(self.url.starts_with("postgres://") || self.url.starts_with("postgresql://")) {
            return Err(Error::Invalid("postgres url must start with postgres:// or postgresql://".into()));
        }
        Ok(())
    }
}

/// Reference PostgreSQL + `pgvector` DDL mirroring OSAR's SQLite schema for enterprise multi-replica scale.
pub const POSTGRES_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS agent (id TEXT PRIMARY KEY, name TEXT NOT NULL, scope TEXT NOT NULL DEFAULT 'global', project_id TEXT, data JSONB NOT NULL, enabled BOOLEAN NOT NULL DEFAULT TRUE, created_at BIGINT, updated_at BIGINT);
CREATE TABLE IF NOT EXISTS provider (id TEXT PRIMARY KEY, kind TEXT NOT NULL, data JSONB NOT NULL, enabled BOOLEAN NOT NULL DEFAULT TRUE, created_at BIGINT);
CREATE TABLE IF NOT EXISTS job (id TEXT PRIMARY KEY, title TEXT, status TEXT NOT NULL, user_id TEXT, project_id TEXT, origin_kind TEXT, origin_id TEXT, data JSONB NOT NULL, created_at BIGINT, updated_at BIGINT);
CREATE TABLE IF NOT EXISTS step (id BIGSERIAL PRIMARY KEY, job_id TEXT NOT NULL REFERENCES job(id), phase INT, agent_id TEXT, kind TEXT, status TEXT, summary TEXT, input TEXT, output TEXT, trace_id TEXT, at BIGINT);
CREATE TABLE IF NOT EXISTS approval (id TEXT PRIMARY KEY, job_id TEXT, agent_id TEXT, tool TEXT, args JSONB, risk TEXT, reason TEXT, status TEXT NOT NULL DEFAULT 'pending', decided_by TEXT, created_at BIGINT, decided_at BIGINT);
CREATE TABLE IF NOT EXISTS usage (id BIGSERIAL PRIMARY KEY, at BIGINT NOT NULL, gateway TEXT NOT NULL, user_id TEXT, agent_id TEXT, job_id TEXT, project_id TEXT, provider TEXT, model TEXT, tool TEXT, in_tok BIGINT DEFAULT 0, out_tok BIGINT DEFAULT 0, cost_aed DOUBLE PRECISION DEFAULT 0, ms BIGINT DEFAULT 0, ok BOOLEAN DEFAULT TRUE);
CREATE TABLE IF NOT EXISTS audit (seq BIGSERIAL PRIMARY KEY, at BIGINT, actor TEXT, action TEXT, target TEXT, detail JSONB, prev_hash TEXT, hash TEXT);
CREATE TABLE IF NOT EXISTS memory (id TEXT PRIMARY KEY, agent_id TEXT, user_id TEXT, project_id TEXT, text TEXT NOT NULL, source TEXT, pinned BOOLEAN DEFAULT FALSE, expires_at BIGINT, at BIGINT);
"#;
