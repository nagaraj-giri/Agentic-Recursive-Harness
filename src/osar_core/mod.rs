//! # osar-core
//! Types and traits shared by every OSAR crate. A host application (your app) implements [`Host`];
//! LLM adapters implement [`Provider`]; tools implement [`Tool`]. Everything else is the runtime's job.
pub mod json;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

pub type Result<T> = std::result::Result<T, Error>;

/// Every error carries a stable machine code (used by the API and telemetry).
#[derive(Debug, thiserror::Error, Clone, Serialize)]
#[serde(tag = "code", content = "message", rename_all = "snake_case")]
pub enum Error {
    #[error("not found: {0}")] NotFound(String),
    #[error("invalid: {0}")] Invalid(String),
    #[error("forbidden: {0}")] Forbidden(String),
    #[error("approval required: {0}")] ApprovalRequired(String),
    #[error("budget exceeded: {0}")] BudgetExceeded(String),
    #[error("rate limited: {0}")] RateLimited(String),
    #[error("provider error: {0}")] Provider(String),
    #[error("tool error: {0}")] Tool(String),
    #[error("internal: {0}")] Internal(String),
}
impl Error {
    pub fn code(&self) -> &'static str {
        match self { Error::NotFound(_) => "not_found", Error::Invalid(_) => "invalid", Error::Forbidden(_) => "forbidden",
            Error::ApprovalRequired(_) => "approval_required", Error::BudgetExceeded(_) => "budget_exceeded", Error::RateLimited(_) => "rate_limited",
            Error::Provider(_) => "provider_error", Error::Tool(_) => "tool_error", Error::Internal(_) => "internal" }
    }
}
macro_rules! from_err { ($t:ty, $v:ident) => { impl From<$t> for Error { fn from(e: $t) -> Self { Error::$v(e.to_string()) } } }; }
from_err!(serde_json::Error, Invalid);
from_err!(std::io::Error, Internal);

/// Time-sortable unique id: 48-bit unix ms + 80 random bits, hex-encoded (no UUID dependency).
pub fn new_id(prefix: &str) -> String {
    let ms = now_ms().max(0) as u64;
    let mut b = [0u8; 16];
    b[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    b[6..].copy_from_slice(&rand::random::<[u8; 10]>());
    format!("{prefix}_{}", hex::encode(b))
}
pub fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// Where a request came from — replies always go back here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceKind { #[default] Chat, Task, Comment, Doc, Channel, Project, Api, Schedule, Event }

/// A thread in the host app (chat, comment thread, channel thread…) that can be replied to.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Thread { pub kind: SurfaceKind, pub id: String, #[serde(default)] pub parent: Option<String> }

/// Who is acting. Attached to every call → per-user / per-agent telemetry, budgets and policy.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Principal {
    pub user_id: String,
    #[serde(default)] pub agent_id: Option<String>,
    #[serde(default)] pub job_id: Option<String>,
    #[serde(default)] pub project_id: Option<String>,
    #[serde(default)] pub surface: SurfaceKind,
    /// Extra folders this request may touch (path, writable), e.g. a folder the user attached to the message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub roots: Vec<(String, bool)>,
}
impl Principal {
    pub fn user(u: &str) -> Self { Self { user_id: u.into(), ..Default::default() } }
    pub fn as_agent(&self, agent: &str) -> Self { Self { agent_id: Some(agent.into()), ..self.clone() } }
    pub fn actor(&self) -> String { self.agent_id.as_ref().map(|a| format!("agent:{a}")).unwrap_or_else(|| format!("user:{}", self.user_id)) }
}

/// Call context: principal + trace position + cancellation flag.
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub principal: Principal,
    pub trace_id: String,
    pub parent_span: Option<String>,
    /// Untrusted content was read in this step (web page, email, outside doc) → stricter approvals.
    pub tainted: bool,
    /// Run without side effects: tools describe what they would do.
    pub dry_run: bool,
    /// Working folder for this job (files the agents build).
    pub workdir: Option<std::path::PathBuf>,
    /// True when executing inside a Code Mode script (approval-gated calls stage instead of blocking).
    pub code_mode: bool,
}

// ---------------------------------------------------------------- agents
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Scope { #[default] Global, Project }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Limits {
    #[serde(default = "d40")] pub max_steps_per_job: u32,
    #[serde(default = "d3")] pub max_handoffs: u32,
    #[serde(default = "d200")] pub max_calls_per_day: u32,
    #[serde(default)] pub daily_budget_aed: Option<f64>,
}
impl Default for Limits { fn default() -> Self { Self { max_steps_per_job: 40, max_handoffs: 3, max_calls_per_day: 200, daily_budget_aed: None } } }
fn d40() -> u32 { 40 } fn d3() -> u32 { 3 } fn d200() -> u32 { 200 }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Agent {
    pub id: String,
    pub name: String,
    #[serde(default)] pub scope: Scope,
    #[serde(default)] pub project_id: Option<String>,
    #[serde(default)] pub role: String,
    #[serde(default)] pub skills: Vec<String>,
    #[serde(default)] pub instructions: String,
    /// Provider id ("anthropic", "openai", "cli:claude-code", "ollama"…); empty = runtime default.
    #[serde(default)] pub provider: String,
    #[serde(default)] pub model: String,
    /// Fallback chain: ["openai:gpt-4.1-mini", "ollama:llama3.2"].
    #[serde(default)] pub fallback: Vec<String>,
    /// Tool name patterns this agent may call ("tasks.*", "files.*", "mcp:github/*").
    #[serde(default)] pub tools: Vec<String>,
    /// Agents this one may hand work to (names or ids); empty = any in scope.
    #[serde(default)] pub handoff_to: Vec<String>,
    #[serde(default)] pub limits: Limits,
    #[serde(default = "yes")] pub enabled: bool,
    /// Built-in orchestrator role.
    #[serde(default)] pub is_orchestrator: bool,
    /// Optional faster provider for planning only (e.g. the same model without tools). Work phases use `provider`.
    #[serde(default)] pub plan_provider: String,
    /// Store prompts/outputs in telemetry (off by default for privacy).
    #[serde(default)] pub record_content: bool,
}
fn yes() -> bool { true }

// ---------------------------------------------------------------- LLM
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Role { System, User, Assistant, Tool }

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    #[serde(default)] pub args: Value,
}

/// Multimodal content part (image or PDF document) carried alongside plain text on [`Message`] or [`WorkRequest`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
    Text { text: String },
    ImageUrl { url: String },
    ImageBase64 { media_type: String, data: String },
    DocumentPdf { media_type: String, data: String, #[serde(default)] filename: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub parts: Vec<ContentPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub tool_calls: Vec<ToolCall>,
}
impl Message {
    pub fn system(s: impl Into<String>) -> Self { Self { role: Role::System, content: s.into(), parts: vec![], tool_call_id: None, tool_calls: vec![] } }
    pub fn user(s: impl Into<String>) -> Self { Self { role: Role::User, content: s.into(), parts: vec![], tool_call_id: None, tool_calls: vec![] } }
    pub fn user_parts(s: impl Into<String>, parts: Vec<ContentPart>) -> Self { Self { role: Role::User, content: s.into(), parts, tool_call_id: None, tool_calls: vec![] } }
    pub fn assistant(s: impl Into<String>) -> Self { Self { role: Role::Assistant, content: s.into(), parts: vec![], tool_call_id: None, tool_calls: vec![] } }
    pub fn assistant_tools(text: impl Into<String>, calls: Vec<ToolCall>) -> Self { Self { role: Role::Assistant, content: text.into(), parts: vec![], tool_call_id: None, tool_calls: calls } }
    pub fn tool_result(call_id: impl Into<String>, content: impl Into<String>) -> Self { Self { role: Role::Tool, content: content.into(), parts: vec![], tool_call_id: Some(call_id.into()), tool_calls: vec![] } }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmRequest {
    pub model: String,
    pub messages: Vec<Message>,
    /// When set, the answer must be JSON matching this (simplified) JSON Schema.
    #[serde(default)] pub json_schema: Option<Value>,
    /// Native tools offered to the model (used when provider supports native function calling).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub tools: Vec<ToolSpec>,
    /// Hint to enable prompt caching on static system/tool prefixes (e.g. Anthropic cache_control).
    #[serde(default)] pub cache_system: bool,
    #[serde(default)] pub max_tokens: Option<u32>,
    #[serde(default)] pub temperature: Option<f32>,
    #[serde(default)] pub timeout_secs: Option<u64>,
    /// "none" | "low" | "medium" | "high". `None` leaves the provider's default. Local thinking
    /// models (Qwen3.x, DeepSeek-R1 via Ollama) think unboundedly by default: on a CPU a plain
    /// "hi" measured >240s with thinking and 1.1s with "none".
    #[serde(default, skip_serializing_if = "Option::is_none")] pub reasoning_effort: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default)] pub cost_usd: Option<f64>,
    #[serde(default)] pub cached_input_tokens: u64,
    #[serde(default)] pub cache_write_tokens: u64,
    #[serde(default)] pub reasoning_tokens: u64,
}
/// Structured streaming delta emitted during token & tool-call streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LlmDelta {
    Text { delta: String },
    ToolCallDelta { index: usize, id: Option<String>, name: Option<String>, args_chunk: String },
    Done { response: LlmResponse },
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LlmResponse {
    pub text: String,
    pub usage: Usage,
    pub model: String,
    #[serde(default)] pub json: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelInfo { pub id: String, #[serde(default)] pub name: String }
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Caps {
    pub json_mode: bool,
    pub builds_files: bool,
    pub subscription: bool,
    pub local: bool,
    #[serde(default)] pub native_tools: bool,
    #[serde(default)] pub streaming: bool,
    #[serde(default)] pub prompt_caching: bool,
}

/// An LLM adapter. Implement this to support a new provider.
#[async_trait]
pub trait Provider: Send + Sync {
    fn id(&self) -> &str;
    fn kind(&self) -> &str;
    fn caps(&self) -> Caps { Caps::default() }
    async fn models(&self) -> Result<Vec<ModelInfo>>;
    async fn complete(&self, req: &LlmRequest, cx: &Ctx) -> Result<LlmResponse>;
    /// Stream text chunks through `on_chunk` as they arrive, then return the full response.
    /// Default: non-streaming fallback (the whole text as one chunk).
    async fn complete_stream(&self, req: &LlmRequest, cx: &Ctx, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        let resp = self.complete(req, cx).await?;
        if !resp.text.is_empty() { on_chunk(resp.text.clone()); }
        Ok(resp)
    }
}

// ---------------------------------------------------------------- tools
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "snake_case")]
pub enum Risk { #[default] #[serde(alias = "Read")] Read, #[serde(alias = "Write")] Write, #[serde(alias = "Destructive")] Destructive, #[serde(alias = "External")] External }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema of the arguments.
    pub params: Value,
    #[serde(default)] pub risk: Risk,
    /// "host", "builtin", "mcp:<server>", "plugin:<name>"
    #[serde(default)] pub source: String,
    /// Argument names that hold file-system paths. The policy keeps those inside the allowed folders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub path_args: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolResult { pub ok: bool, pub output: Value, #[serde(default)] pub summary: String }
impl ToolResult {
    pub fn ok(output: Value, summary: impl Into<String>) -> Self { Self { ok: true, output, summary: summary.into() } }
    pub fn fail(msg: impl Into<String>) -> Self { let m = msg.into(); Self { ok: false, output: Value::String(m.clone()), summary: m } }
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    async fn call(&self, args: Value, cx: &Ctx) -> Result<ToolResult>;
}

// ---------------------------------------------------------------- host
/// A reference to an object in the host app (a task, doc, comment…).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ItemRef { pub kind: String, pub id: String, #[serde(default)] pub url: Option<String> }

/// What the runtime asks the host to create for a job.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct JobItems { pub job: ItemRef, pub phases: Vec<ItemRef>, pub requirement_doc: Option<ItemRef> }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Mention { pub kind: String /* "agent" | "user" */, pub id: String, pub name: String }

/// The application the runtime works inside. OneSpace implements this; so can any app.
#[async_trait]
pub trait Host: Send + Sync {
    fn name(&self) -> &str;
    /// Create the job's work items: one parent item, one per phase (with steps as checklist), one requirement doc.
    async fn materialize(&self, job: &crate::osar_core::Job, cx: &Ctx) -> Result<JobItems>;
    /// Reflect progress (phase/step state, job status) onto the host items.
    async fn sync(&self, job: &crate::osar_core::Job, items: &JobItems, cx: &Ctx) -> Result<()>;
    /// Write/replace the requirement doc body (markdown).
    async fn write_requirement(&self, items: &JobItems, markdown: &str, cx: &Ctx) -> Result<()>;
    /// Post a message in a thread (reply where the work started). Mentions notify people/agents.
    async fn post(&self, thread: &Thread, text: &str, mentions: &[Mention], cx: &Ctx) -> Result<()>;
    /// Attach a produced file to an item.
    async fn attach(&self, item: &ItemRef, path: &std::path::Path, cx: &Ctx) -> Result<()> { let _ = (item, path, cx); Ok(()) }
    /// Host-specific tools (tasks.create, docs.write, search…).
    fn tools(&self) -> Vec<Arc<dyn Tool>>;
    /// Short context the planner should know (project names, users…).
    async fn context(&self, cx: &Ctx) -> Result<String> { let _ = cx; Ok(String::new()) }
}

// ---------------------------------------------------------------- jobs
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus { #[default] Planning, Running, WaitingUser, Qa, Review, Done, Failed, Cancelled, Paused }
impl JobStatus { pub fn as_str(&self) -> &'static str { match self { JobStatus::Planning => "planning", JobStatus::Running => "running", JobStatus::WaitingUser => "waiting_user", JobStatus::Qa => "qa", JobStatus::Review => "review", JobStatus::Done => "done", JobStatus::Failed => "failed", JobStatus::Cancelled => "cancelled", JobStatus::Paused => "paused" } }
    pub fn parse(s: &str) -> Self { serde_json::from_value(Value::String(s.into())).unwrap_or_default() } }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum StepState { #[default] Pending, Running, Done, Blocked, NeedsUser, Skipped, Failed }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlanStep { pub title: String, #[serde(default)] pub state: StepState }
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Phase {
    #[serde(default)] pub id: String,
    pub name: String,
    /// Optional DAG dependencies (phase ids that must finish before this phase runs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub depends_on: Vec<String>,
    /// Agent id assigned by the router.
    #[serde(default)] pub agent_id: String,
    /// Role the planner asked for (analyst, builder, reviewer, researcher…).
    #[serde(default)] pub role: String,
    #[serde(default)] pub steps: Vec<PlanStep>,
    #[serde(default)] pub done_criteria: String,
    #[serde(default)] pub state: StepState,
    /// "work" | "qa" | "deliver" | "requirements"
    #[serde(default)] pub kind: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Plan { pub phases: Vec<Phase>, #[serde(default)] pub acceptance: Vec<String>, #[serde(default)] pub summary: String }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Job {
    pub id: String,
    pub title: String,
    pub request: String,
    pub principal: Principal,
    pub origin: Thread,
    pub status: JobStatus,
    pub plan: Plan,
    #[serde(default)] pub items: Option<JobItems>,
    #[serde(default)] pub current_phase: usize,
    #[serde(default)] pub qa_loops: u32,
    #[serde(default)] pub waiting_for: Option<String>,
    #[serde(default)] pub result: Option<String>,
    /// True once any untrusted external/web/MCP output was read in this job (persisted across pauses/restarts).
    #[serde(default)] pub tainted: bool,
    /// Optional multimodal attachments (images, PDFs) submitted with the request.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub attachments: Vec<ContentPart>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A request to start work.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkRequest {
    pub text: String,
    pub principal: Principal,
    #[serde(default)] pub origin: Thread,
    /// Agent addressed directly (@mention or assignment); None = orchestrator decides.
    #[serde(default)] pub agent: Option<String>,
    #[serde(default)] pub dry_run: bool,
    /// Hop count for agent→agent chains (loop guard).
    #[serde(default)] pub hop: u32,
    #[serde(default)] pub chain_id: Option<String>,
    /// Optional multimodal attachments (images, PDFs) passed to planner and work phases.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub attachments: Vec<ContentPart>,
}

/// Runtime events (streamed to UIs via SSE / host callbacks).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event { pub at: i64, pub kind: String, pub job_id: Option<String>, pub agent_id: Option<String>, pub data: Value }
