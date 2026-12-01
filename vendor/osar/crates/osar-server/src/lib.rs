//! # osar-server
//! Local HTTP API (binds 127.0.0.1). Every route except `/v1/health` needs the token:
//! `Authorization: Bearer <token>` (or `X-OSAR-Token`). The caller names the user with `X-OSAR-User`.
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::Stream;
use osar_core::{Agent, Error, LlmRequest, Message, Principal, Role, SurfaceKind, Thread, WorkRequest};
use osar_runtime::Runtime;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

#[derive(Clone)]
pub struct AppState { pub rt: Arc<Runtime>, pub token: String }

pub struct ApiError(Error);
impl From<Error> for ApiError { fn from(e: Error) -> Self { ApiError(e) } }
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let code = match self.0.code() { "not_found" => StatusCode::NOT_FOUND, "invalid" => StatusCode::BAD_REQUEST, "forbidden" => StatusCode::FORBIDDEN,
            "budget_exceeded" => StatusCode::PAYMENT_REQUIRED, "provider" => StatusCode::BAD_GATEWAY, _ => StatusCode::INTERNAL_SERVER_ERROR };
        (code, Json(json!({"error": {"code": self.0.code(), "message": self.0.to_string()}}))).into_response()
    }
}
type R<T> = std::result::Result<Json<T>, ApiError>;

/// A random token for `osar serve` (hex, 32 bytes).
pub fn new_token() -> String { hex::encode(rand::random::<[u8; 32]>()) }

fn user(h: &HeaderMap) -> Principal {
    let mut p = Principal::user(h.get("x-osar-user").and_then(|v| v.to_str().ok()).filter(|s| !s.is_empty()).unwrap_or("local"));
    p.project_id = h.get("x-osar-project").and_then(|v| v.to_str().ok()).map(String::from);
    p.surface = SurfaceKind::Api; p
}

async fn auth(State(s): State<AppState>, req: Request<axum::body::Body>, next: Next) -> Response {
    let h = req.headers();
    let given = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).or_else(|| h.get("x-osar-token").and_then(|v| v.to_str().ok()))
        .map(String::from).or_else(|| req.uri().query().and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=").map(String::from))));
    if !s.token.is_empty() && given.as_deref() != Some(s.token.as_str()) {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": {"code": "unauthorized", "message": "missing or wrong token"}}))).into_response();
    }
    next.run(req).await
}

pub fn router(rt: Arc<Runtime>, token: String) -> Router {
    let st = AppState { rt, token };
    let api = Router::new()
        .route("/v1/jobs", get(jobs).post(create_job))
        .route("/v1/jobs/{id}", get(job))
        .route("/v1/jobs/{id}/reply", post(reply))
        .route("/v1/jobs/{id}/cancel", post(cancel))
        .route("/v1/events", get(events))
        .route("/v1/mentions", post(mention))
        .route("/v1/agents", get(agents).post(save_agent))
        .route("/v1/agents/{id}", get(agent).put(update_agent).delete(delete_agent))
        .route("/v1/providers", get(providers).post(add_provider))
        .route("/v1/providers/presets", get(presets))
        .route("/v1/providers/{id}", axum::routing::delete(remove_provider))
        .route("/v1/providers/{id}/test", post(test_provider))
        .route("/v1/providers/{id}/models", get(models))
        .route("/v1/approvals", get(approvals))
        .route("/v1/approvals/{id}", post(decide))
        .route("/v1/tools", get(tools))
        .route("/v1/mcp", post(mcp))
        .route("/v1/llm/chat/completions", post(chat_completions))
        .route("/v1/llm/models", get(llm_models))
        .route("/v1/telemetry/traces", get(traces))
        .route("/v1/telemetry/traces/{id}", get(trace))
        .route("/v1/telemetry/usage", get(usage))
        .route("/v1/audit", get(audit))
        .route("/v1/memory", get(memories))
        .route("/metrics", get(metrics))
        .route_layer(middleware::from_fn_with_state(st.clone(), auth));
    Router::new().route("/v1/health", get(health)).merge(api).with_state(st)
}

/// Serve on 127.0.0.1:port until the process stops.
pub async fn serve(rt: Arc<Runtime>, port: u16, token: String) -> std::io::Result<()> {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    axum::serve(l, router(rt, token)).await
}

async fn health(State(s): State<AppState>) -> Json<Value> {
    Json(json!({"ok": true, "version": env!("CARGO_PKG_VERSION"), "providers": s.rt.llm.list().len(), "default_provider": s.rt.llm.default_provider(),
        "agents": s.rt.store.all_agents().map(|a| a.len()).unwrap_or(0), "tools": s.rt.tools.specs().len()}))
}

#[derive(Deserialize)] struct NewJob { text: String, #[serde(default)] agent: Option<String>, #[serde(default)] origin: Option<Thread>, #[serde(default)] dry_run: bool, #[serde(default)] project_id: Option<String> }
async fn create_job(State(s): State<AppState>, h: HeaderMap, Json(b): Json<NewJob>) -> R<Value> {
    let mut p = user(&h); if b.project_id.is_some() { p.project_id = b.project_id; }
    let job = s.rt.submit(WorkRequest { text: b.text, principal: p, origin: b.origin.unwrap_or(Thread { kind: SurfaceKind::Api, id: "api".into(), parent: None }), agent: b.agent, dry_run: b.dry_run, ..Default::default() }).await?;
    Ok(Json(json!(job)))
}
#[derive(Deserialize)] struct JobQ { status: Option<String>, limit: Option<u32> }
async fn jobs(State(s): State<AppState>, Query(q): Query<JobQ>) -> R<Value> { Ok(Json(json!(s.rt.store.jobs(q.status.as_deref(), q.limit.unwrap_or(50))?))) }
async fn job(State(s): State<AppState>, Path(id): Path<String>) -> R<Value> { Ok(Json(s.rt.job_view(&id)?)) }
#[derive(Deserialize)] struct Text { text: String }
async fn reply(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>, Json(b): Json<Text>) -> R<Value> { Ok(Json(json!(s.rt.reply(&id, &b.text, &user(&h)).await?))) }
async fn cancel(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R<Value> { Ok(Json(json!(s.rt.cancel(&id, &user(&h)).await?))) }

#[derive(Deserialize)] struct EvQ { job: Option<String> }
async fn events(State(s): State<AppState>, Query(q): Query<EvQ>) -> Sse<impl Stream<Item = std::result::Result<SseEvent, std::convert::Infallible>>> {
    let st = BroadcastStream::new(s.rt.subscribe()).filter_map(move |e| {
        let e = e.ok()?;
        if let Some(j) = &q.job { if e.job_id.as_deref() != Some(j) { return None; } }
        Some(Ok(SseEvent::default().event(e.kind.clone()).data(serde_json::to_string(&e).unwrap_or_default())))
    });
    Sse::new(st).keep_alive(KeepAlive::default())
}

#[derive(Deserialize)] struct MentionB { text: String, #[serde(default)] origin: Option<Thread> }
async fn mention(State(s): State<AppState>, h: HeaderMap, Json(b): Json<MentionB>) -> R<Value> {
    let jobs = s.rt.mention(&b.text, user(&h), b.origin.unwrap_or_default()).await?;
    Ok(Json(json!({"jobs": jobs.iter().map(|j| json!({"id": j.id, "title": j.title})).collect::<Vec<_>>()})))
}

async fn agents(State(s): State<AppState>) -> R<Value> { Ok(Json(json!(s.rt.store.all_agents()?))) }
async fn agent(State(s): State<AppState>, Path(id): Path<String>) -> R<Value> { Ok(Json(json!(s.rt.store.agent(&id)?))) }
async fn save_agent(State(s): State<AppState>, h: HeaderMap, Json(mut a): Json<Agent>) -> R<Value> {
    if a.name.trim().is_empty() { return Err(Error::Invalid("name required".into()).into()); }
    if a.id.is_empty() { a.id = osar_core::new_id("agt"); }
    s.rt.store.save_agent(&a)?; s.rt.store.audit(&user(&h).actor(), "agent.save", &a.id, &json!({"name": a.name}))?;
    Ok(Json(json!(a)))
}
async fn update_agent(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>, Json(mut a): Json<Agent>) -> R<Value> { a.id = id; save_agent(State(s), h, Json(a)).await }
async fn delete_agent(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R<Value> {
    s.rt.store.delete_agent(&id)?; s.rt.store.audit(&user(&h).actor(), "agent.delete", &id, &json!({}))?; Ok(Json(json!({"ok": true})))
}

async fn providers(State(s): State<AppState>) -> R<Value> { Ok(Json(json!({"providers": s.rt.llm.list(), "default": s.rt.llm.default_provider()}))) }
async fn presets() -> Json<Value> { Json(osar_llm::presets_json()) }
#[derive(Deserialize)] struct AddProv { #[serde(flatten)] config: osar_llm::ProviderConfig, #[serde(default)] api_key: Option<String>, #[serde(default)] make_default: bool }
async fn add_provider(State(s): State<AppState>, Json(b): Json<AddProv>) -> R<Value> {
    let id = b.config.id.clone();
    s.rt.llm.add_provider(b.config, b.api_key.as_deref())?;
    if b.make_default { s.rt.store.set_setting("default_provider", &id)?; }
    Ok(Json(json!({"ok": true, "id": id})))
}
async fn remove_provider(State(s): State<AppState>, Path(id): Path<String>) -> R<Value> { s.rt.llm.remove_provider(&id)?; Ok(Json(json!({"ok": true}))) }
async fn test_provider(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>) -> R<Value> {
    let cx = osar_core::Ctx { principal: user(&h), trace_id: osar_runtime_trace(), ..Default::default() };
    match s.rt.llm.test(&id, &cx).await { Ok((reply, secs)) => Ok(Json(json!({"ok": true, "reply": reply, "seconds": secs}))), Err(e) => Ok(Json(json!({"ok": false, "error": e.to_string()}))) }
}
fn osar_runtime_trace() -> String { format!("{:032x}", rand::random::<u128>()) }
async fn models(State(s): State<AppState>, Path(id): Path<String>) -> R<Value> { Ok(Json(json!(s.rt.llm.models(&id).await?))) }

#[derive(Deserialize)] struct ApQ { status: Option<String> }
async fn approvals(State(s): State<AppState>, Query(q): Query<ApQ>) -> R<Value> { Ok(Json(json!(s.rt.store.approvals(q.status.as_deref().unwrap_or("pending"))?))) }
#[derive(Deserialize)] struct Decide { approve: bool }
async fn decide(State(s): State<AppState>, h: HeaderMap, Path(id): Path<String>, Json(b): Json<Decide>) -> R<Value> { Ok(Json(s.rt.decide(&id, b.approve, &user(&h)).await?)) }

async fn tools(State(s): State<AppState>) -> Json<Value> { Json(json!(s.rt.tools.specs())) }

/// MCP over HTTP (JSON-RPC body in, JSON-RPC body out). Acts as the agent named in `X-OSAR-Agent` (default: Orchestrator).
async fn mcp(State(s): State<AppState>, h: HeaderMap, Json(req): Json<Value>) -> Response {
    let agent = h.get("x-osar-agent").and_then(|v| v.to_str().ok()).and_then(|n| s.rt.store.all_agents().ok()?.into_iter().find(|a| a.name.eq_ignore_ascii_case(n) || a.id == n))
        .or_else(|| s.rt.orchestrator().ok()).unwrap_or_default();
    match osar_tools::mcp::handle_request(&s.rt.tools, &agent, &user(&h).user_id, &req).await {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// OpenAI-compatible chat completions. `model` = "agent:<name>" (use that agent's chain + budgets)
/// or "<provider>[:model]". Lets any OpenAI SDK go through the gateway and get telemetry/budgets.
async fn chat_completions(State(s): State<AppState>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let model = b["model"].as_str().unwrap_or("").to_string();
    let msgs: Vec<Message> = b["messages"].as_array().cloned().unwrap_or_default().iter().map(|m| {
        let role = match m["role"].as_str().unwrap_or("user") { "system" | "developer" => Role::System, "assistant" => Role::Assistant, _ => Role::User };
        let content = match &m["content"] { Value::String(t) => t.clone(), Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"), _ => String::new() };
        Message { role, content }
    }).collect();
    let agent = if let Some(n) = model.strip_prefix("agent:") {
        match s.rt.store.all_agents().ok().and_then(|v| v.into_iter().find(|a| a.name.eq_ignore_ascii_case(n) || a.id == n)) { Some(a) => a, None => return ApiError(Error::NotFound(format!("agent {n}"))).into_response() }
    } else { Agent { id: "api".into(), name: "api".into(), provider: model.clone(), enabled: true, ..Default::default() } };
    let cx = osar_core::Ctx { principal: user(&h), trace_id: osar_runtime_trace(), ..Default::default() };
    let req = LlmRequest { messages: msgs, max_tokens: b["max_tokens"].as_u64().map(|x| x as u32), temperature: b["temperature"].as_f64().map(|x| x as f32), ..Default::default() };
    match s.rt.llm.chat(&agent, req, &cx).await {
        Ok(r) => Json(json!({"id": format!("chatcmpl-{}", &cx.trace_id[..16]), "object": "chat.completion", "created": osar_core::now_ms() / 1000, "model": r.model,
            "choices": [{"index": 0, "message": {"role": "assistant", "content": r.text}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": r.usage.input_tokens, "completion_tokens": r.usage.output_tokens, "total_tokens": r.usage.input_tokens + r.usage.output_tokens}})).into_response(),
        Err(e) => ApiError(e).into_response(),
    }
}
async fn llm_models(State(s): State<AppState>) -> Json<Value> {
    let mut data: Vec<Value> = s.rt.llm.list().iter().map(|p| json!({"id": if p.default_model.is_empty() { p.id.clone() } else { format!("{}:{}", p.id, p.default_model) }, "object": "model", "owned_by": p.kind})).collect();
    data.extend(s.rt.store.all_agents().unwrap_or_default().iter().map(|a| json!({"id": format!("agent:{}", a.name), "object": "model", "owned_by": "osar-agent"})));
    Json(json!({"object": "list", "data": data}))
}

#[derive(Deserialize)] struct TrQ { agent: Option<String>, user: Option<String>, job: Option<String>, kind: Option<String>, limit: Option<u32> }
async fn traces(State(s): State<AppState>, Query(q): Query<TrQ>) -> R<Value> { Ok(Json(json!(s.rt.store.traces(q.agent.as_deref(), q.user.as_deref(), q.job.as_deref(), q.kind.as_deref(), q.limit.unwrap_or(100))?))) }
async fn trace(State(s): State<AppState>, Path(id): Path<String>) -> R<Value> { Ok(Json(json!(s.rt.store.trace(&id)?))) }
async fn usage(State(s): State<AppState>, Query(q): Query<HashMap<String, String>>) -> R<Value> {
    let from = q.get("from").and_then(|v| v.parse().ok()).unwrap_or(osar_core::now_ms() - 30 * 86_400_000);
    let to = q.get("to").and_then(|v| v.parse().ok()).unwrap_or(i64::MAX);
    Ok(Json(json!({"group": q.get("group").map(String::as_str).unwrap_or("agent"), "currency": "AED", "rows": s.rt.store.usage_by(q.get("group").map(String::as_str).unwrap_or("agent"), from, to)?})))
}
async fn audit(State(s): State<AppState>, Query(q): Query<HashMap<String, String>>) -> R<Value> {
    let (ok, n) = s.rt.store.verify_audit()?;
    Ok(Json(json!({"chain_ok": ok, "entries": n, "log": s.rt.store.audit_log(q.get("limit").and_then(|l| l.parse().ok()).unwrap_or(100))?})))
}
async fn memories(State(s): State<AppState>, Query(q): Query<HashMap<String, String>>) -> R<Value> { Ok(Json(json!(s.rt.store.memories(q.get("agent").map(String::as_str))?))) }

/// Prometheus text format: calls, tokens, cost (AED), errors and latency by gateway/provider/agent over 30 days.
async fn metrics(State(s): State<AppState>) -> Response {
    let mut out = String::from("# HELP osar_calls_total Calls through OSAR gateways (30 days)\n# TYPE osar_calls_total counter\n");
    let from = osar_core::now_ms() - 30 * 86_400_000;
    let mut lines = vec![];
    for g in ["agent", "provider", "user"] {
        for r in s.rt.store.usage_by(g, from, i64::MAX).unwrap_or_default() {
            let k = r["key"].as_str().unwrap_or("none").replace('"', "'");
            let gw = r["gateway"].as_str().unwrap_or("");
            lines.push(format!("osar_calls_total{{by=\"{g}\",key=\"{k}\",gateway=\"{gw}\"}} {}", r["calls"]));
            lines.push(format!("osar_errors_total{{by=\"{g}\",key=\"{k}\",gateway=\"{gw}\"}} {}", r["errors"]));
            lines.push(format!("osar_tokens_total{{by=\"{g}\",key=\"{k}\",gateway=\"{gw}\",dir=\"in\"}} {}", r["input_tokens"].as_i64().unwrap_or(0)));
            lines.push(format!("osar_tokens_total{{by=\"{g}\",key=\"{k}\",gateway=\"{gw}\",dir=\"out\"}} {}", r["output_tokens"].as_i64().unwrap_or(0)));
            lines.push(format!("osar_cost_aed_total{{by=\"{g}\",key=\"{k}\",gateway=\"{gw}\"}} {}", r["cost_aed"].as_f64().unwrap_or(0.0)));
            lines.push(format!("osar_latency_ms_avg{{by=\"{g}\",key=\"{k}\",gateway=\"{gw}\"}} {}", r["avg_ms"].as_i64().unwrap_or(0)));
        }
    }
    out.push_str(&lines.join("\n")); out.push('\n');
    ([("content-type", "text/plain; version=0.0.4")], out).into_response()
}
