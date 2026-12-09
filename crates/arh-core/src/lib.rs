//! Headless core abstractions shared by `musaid-desktop` and `musaid-heartbeat`.
use async_trait::async_trait;
use serde_json::Value;

/// Replaces direct `tauri::Emitter` calls so core loops work identically
/// in Tauri Desktop (WebView events) and Cloud Heartbeat (Supabase/realtime).
#[async_trait]
pub trait EventSink: Send + Sync {
    async fn emit(&self, topic: &str, payload: Value);
}

/// No-op sink for unit tests or headless runs without a UI listener.
pub struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _topic: &str, _payload: Value) {}
}

/// Storage seam for Spaces, Nodes, Chats, Schedules, and Proactive items.
/// Implemented by `SqliteSpaceStore` on Desktop and `PgSpaceStore` in Heartbeat.
#[async_trait]
pub trait SpaceStore: Send + Sync {
    async fn schedule_due(&self, now_ms: i64) -> Result<Vec<(String, Option<String>, String, String, String)>, String>;
    async fn claim_schedule(&self, id: &str, runner: &str, lease_ms: i64) -> Result<bool, String>;
    async fn schedule_mark(&self, id: &str, status: &str, job_id: &str, next_run: i64) -> Result<(), String>;
}
