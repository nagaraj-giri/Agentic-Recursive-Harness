//! # serve — Headless ARH HTTP + SSE Daemon (`arh serve`) & Remote Client (`arh attach`)
//!
//! Enables OpenCode-style client/server decoupling:
//! - `arh serve [--host 127.0.0.1] [--port 4096] [--token <secret>]`
//!   - `GET /health`
//!   - `GET /sessions` / `POST /sessions`
//!   - `POST /sessions/{id}/message`
//!   - `GET /sessions/{id}/events` (real-time SSE stream)
//!   - `POST /approvals/{id}`
//! - `arh attach <url> [--token <secret>]` — lightweight terminal client streaming SSE responses.
use arh::arh_harness::{run_tool_loop, Harness, HarnessMode, LoopConfig, TaskGraph, ToolHook};
use axum::{
    extract::{Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse,
    },
    routing::{get, post},
    Json, Router,
};
use futures::StreamExt;
use arh::osar_core::{Agent, Ctx, LlmRequest, Message, Principal, ToolResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex};
use tokio_stream::wrappers::BroadcastStream;

#[derive(Clone)]
pub struct ServerState {
    pub harness: Arc<Harness>,
    pub workdir: PathBuf,
    pub user: String,
    pub provider: String,
    pub model: String,
    pub mode: HarnessMode,
    pub token: Option<String>,
    pub sessions: Arc<Mutex<HashMap<String, LiveSession>>>,
}

pub struct LiveSession {
    pub id: String,
    pub title: String,
    pub history: Vec<Message>,
    pub busy: bool,
    pub events_tx: broadcast::Sender<String>,
}

#[derive(Debug, Deserialize)]
struct CreateSessionReq {
    #[serde(default)]
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MessageReq {
    text: String,
}

#[derive(Debug, Deserialize)]
struct ApprovalReq {
    approve: bool,
}

#[derive(Debug, Serialize)]
struct SessionInfo {
    id: String,
    title: String,
    messages: usize,
    busy: bool,
}

fn check_auth(headers: &HeaderMap, expected: &Option<String>) -> Result<(), StatusCode> {
    let Some(secret) = expected else {
        return Ok(());
    };
    let provided = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .or_else(|| headers.get("x-arh-token").and_then(|v| v.to_str().ok()));
    if provided == Some(secret.as_str()) {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

struct ServerToolHook {
    tx: broadcast::Sender<String>,
}

impl ToolHook for ServerToolHook {
    fn tool_label(&self, name: &str, _args: &Value) -> String {
        name.to_string()
    }
    fn on_tool_done(&self, name: &str, args: &Value, result: &ToolResult) {
        if name == "code.edit" && result.ok {
            if let Some(diff) = result.output["diff"].as_str() {
                let _ = self.tx.send(
                    json!({"type": "diff", "path": args["path"], "diff": diff}).to_string(),
                );
            }
        }
    }
    fn on_approval_needed(&self, name: &str, approval_id: &str, reason: &str) {
        let _ = self.tx.send(
            json!({"type": "approval", "id": approval_id, "tool": name, "reason": reason})
                .to_string(),
        );
    }
    fn on_staged(&self, name: &str, approval_id: &str, tool: &str) {
        let _ = self.tx.send(
            json!({"type": "approval", "id": approval_id, "tool": format!("{name} -> {tool}"), "reason": "staged"})
                .to_string(),
        );
    }
}

async fn health(State(st): State<ServerState>) -> impl IntoResponse {
    let g = TaskGraph::load(&st.workdir);
    let (done, total) = g.progress();
    let sessions = st.sessions.lock().await.len();
    Json(json!({
        "ok": true,
        "service": "arh-serve",
        "version": env!("CARGO_PKG_VERSION"),
        "provider": st.provider,
        "model": st.model,
        "workdir": st.workdir.display().to_string(),
        "tools": st.harness.rt.tools.specs().len(),
        "sessions": sessions,
        "tasks": {"done": done, "total": total}
    }))
}

async fn list_sessions(
    headers: HeaderMap,
    State(st): State<ServerState>,
) -> Result<Json<Vec<SessionInfo>>, StatusCode> {
    check_auth(&headers, &st.token)?;
    let map = st.sessions.lock().await;
    let mut out: Vec<SessionInfo> = map
        .values()
        .map(|s| SessionInfo {
            id: s.id.clone(),
            title: s.title.clone(),
            messages: s.history.len(),
            busy: s.busy,
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Json(out))
}

async fn create_session(
    headers: HeaderMap,
    State(st): State<ServerState>,
    payload: Option<Json<CreateSessionReq>>,
) -> Result<Json<SessionInfo>, StatusCode> {
    check_auth(&headers, &st.token)?;
    let id = arh::osar_core::new_id("sess");
    let title = payload
        .and_then(|p| p.0.title)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "remote".into());
    let (tx, _) = broadcast::channel(256);
    let agent = Agent {
        id: "arh-serve".into(),
        name: "ARH".into(),
        provider: st.provider.clone(),
        model: st.model.clone(),
        tools: vec!["*".into()],
        ..Default::default()
    };
    let sys = st
        .harness
        .build_system_prompt("", &agent, Some(&st.workdir), st.mode);
    let sess = LiveSession {
        id: id.clone(),
        title: title.clone(),
        history: vec![Message::system(sys)],
        busy: false,
        events_tx: tx,
    };
    st.sessions.lock().await.insert(id.clone(), sess);
    Ok(Json(SessionInfo {
        id,
        title,
        messages: 1,
        busy: false,
    }))
}

async fn post_message(
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    State(st): State<ServerState>,
    Json(req): Json<MessageReq>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &st.token)?;
    let prompt = req.text.trim().to_string();
    if prompt.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let (history, tx) = {
        let mut map = st.sessions.lock().await;
        let Some(sess) = map.get_mut(&id) else {
            return Err(StatusCode::NOT_FOUND);
        };
        if sess.busy {
            return Err(StatusCode::CONFLICT);
        }
        sess.busy = true;
        sess.history.push(Message::user(&prompt));
        (sess.history.clone(), sess.events_tx.clone())
    };

    let st_bg = st.clone();
    let sid = id.clone();
    tokio::spawn(async move {
        let agent = Agent {
            id: "arh-serve".into(),
            name: "ARH".into(),
            provider: st_bg.provider.clone(),
            model: st_bg.model.clone(),
            tools: vec!["*".into()],
            ..Default::default()
        };
        let native = st_bg.harness.rt.llm.agent_caps(&agent).native_tools;
        let llm_req = LlmRequest {
            messages: history,
            cache_system: true,
            max_tokens: Some(4096),
            timeout_secs: Some(300),
            ..Default::default()
        };
        let mut principal = Principal::user(&st_bg.user);
        principal.job_id = Some(sid.clone());
        let cx = Ctx {
            principal,
            workdir: Some(st_bg.workdir.clone()),
            ..Default::default()
        };
        let cfg = LoopConfig {
            tools: st_bg.harness.tools_for_message(&agent, st_bg.mode, &prompt, &llm_req.messages),
            granted_patterns: vec!["*".into()],
            native_tools: native,
            ..Default::default()
        };
        let hook = ServerToolHook { tx: tx.clone() };
        let tx_think = tx.clone();
        let tx_chunk = tx.clone();

        match run_tool_loop(
            &st_bg.harness.rt,
            &agent,
            &cx,
            llm_req,
            cfg,
            &hook,
            &move |msg, kind| {
                let _ = tx_think.send(json!({"type": kind, "message": msg}).to_string());
            },
            &move |chunk| {
                let _ = tx_chunk.send(json!({"type": "chunk", "text": chunk}).to_string());
            },
        )
        .await
        {
            Ok(res) => {
                if let Some(sess) = st_bg.sessions.lock().await.get_mut(&sid) {
                    sess.busy = false;
                    sess.history.push(Message::assistant(res.response.text.clone()));
                }
                let _ = tx.send(
                    json!({
                        "type": "done",
                        "text": res.response.text,
                        "turns": res.turns_used,
                        "tools": res.tool_calls_made,
                        "elapsed_ms": res.elapsed_ms
                    })
                    .to_string(),
                );
            }
            Err(e) => {
                if let Some(sess) = st_bg.sessions.lock().await.get_mut(&sid) {
                    sess.busy = false;
                }
                let _ = tx.send(json!({"type": "error", "error": e.to_string()}).to_string());
            }
        }
    });

    Ok(Json(json!({"accepted": true, "session_id": id})))
}

async fn session_events(
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    State(st): State<ServerState>,
) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    check_auth(&headers, &st.token)?;
    let rx = {
        let map = st.sessions.lock().await;
        let Some(sess) = map.get(&id) else {
            return Err(StatusCode::NOT_FOUND);
        };
        sess.events_tx.subscribe()
    };
    let stream = BroadcastStream::new(rx).filter_map(|item| async move {
        match item {
            Ok(payload) => Some(Ok(Event::default().data(payload))),
            Err(_) => None,
        }
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

async fn decide_approval(
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    State(st): State<ServerState>,
    Json(req): Json<ApprovalReq>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &st.token)?;
    let by = Principal::user(&st.user);
    match st.harness.rt.decide(&id, req.approve, &by).await {
        Ok(v) => Ok(Json(v)),
        Err(_) => Err(StatusCode::NOT_FOUND),
    }
}

pub fn build_router(state: ServerState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/sessions", get(list_sessions).post(create_session))
        .route("/sessions/{id}/message", post(post_message))
        .route("/sessions/{id}/events", get(session_events))
        .route("/approvals/{id}", post(decide_approval))
        .with_state(state)
}

/// Start the headless HTTP + SSE server.
pub async fn run_server(state: ServerState, host: &str, port: u16) -> io::Result<()> {
    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!(
        "ARH Server listening on http://{addr} (provider={}, workdir={}, auth={})",
        state.provider,
        state.workdir.display(),
        if state.token.is_some() { "bearer-token" } else { "open-local" }
    );
    println!("Attach from another terminal with: `arh attach http://{addr}`");
    axum::serve(listener, build_router(state)).await
}

/// Attach a lightweight remote terminal client to a running `arh serve` instance.
pub async fn run_attach(base_url: &str, token: Option<String>) -> io::Result<()> {
    let base = base_url.trim_end_matches('/');
    let client = reqwest::Client::new();

    let mut hreq = client.get(format!("{base}/health"));
    if let Some(t) = &token {
        hreq = hreq.bearer_auth(t);
    }
    let health: Value = hreq
        .send()
        .await
        .map_err(|e| io::Error::other(format!("connect failed: {e}")))?
        .json()
        .await
        .map_err(|e| io::Error::other(format!("invalid health JSON: {e}")))?;

    println!(
        "Attached to ARH Server {} · provider={} · workdir={} · {} tools",
        base,
        health["provider"].as_str().unwrap_or(""),
        health["workdir"].as_str().unwrap_or(""),
        health["tools"].as_u64().unwrap_or(0)
    );

    let mut creq = client
        .post(format!("{base}/sessions"))
        .json(&json!({"title": "attach-cli"}));
    if let Some(t) = &token {
        creq = creq.bearer_auth(t);
    }
    let sess: Value = creq
        .send()
        .await
        .map_err(|e| io::Error::other(format!("create session: {e}")))?
        .json()
        .await
        .map_err(|e| io::Error::other(format!("session JSON: {e}")))?;
    let sid = sess["id"].as_str().unwrap_or("").to_string();
    println!("Session `{sid}` ready. Type a prompt or `/exit` to detach.\n");

    // Background SSE listener printing live events
    let sse_url = format!("{base}/sessions/{sid}/events");
    let sse_client = client.clone();
    let sse_token = token.clone();
    let sse_task = tokio::spawn(async move {
        let mut req = sse_client.get(&sse_url);
        if let Some(t) = &sse_token {
            req = req.bearer_auth(t);
        }
        if let Ok(resp) = req.send().await {
            let mut stream = resp.bytes_stream();
            let mut buf = String::new();
            while let Some(Ok(bytes)) = stream.next().await {
                buf.push_str(&String::from_utf8_lossy(&bytes));
                while let Some(pos) = buf.find("\n\n") {
                    let frame = buf[..pos].to_string();
                    buf.drain(..pos + 2);
                    for line in frame.lines() {
                        if let Some(data) = line.strip_prefix("data:") {
                            if let Ok(v) = serde_json::from_str::<Value>(data.trim()) {
                                match v["type"].as_str().unwrap_or("") {
                                    "chunk" => {
                                        print!("{}", v["text"].as_str().unwrap_or(""));
                                        let _ = io::stdout().flush();
                                    }
                                    "done" => {
                                        println!(
                                            "\n[done: {} turns · {} tools · {}ms]\n",
                                            v["turns"].as_u64().unwrap_or(0),
                                            v["tools"].as_u64().unwrap_or(0),
                                            v["elapsed_ms"].as_u64().unwrap_or(0)
                                        );
                                    }
                                    "error" => {
                                        eprintln!("\n[server error] {}\n", v["error"].as_str().unwrap_or(""));
                                    }
                                    "approval" => {
                                        eprintln!(
                                            "\n[APPROVAL NEEDED] id={} tool={} reason={}\n",
                                            v["id"].as_str().unwrap_or(""),
                                            v["tool"].as_str().unwrap_or(""),
                                            v["reason"].as_str().unwrap_or("")
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
        }
    });

    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("arh@{base}> ");
        let _ = stdout.flush();
        let mut line = String::new();
        if stdin.lock().read_line(&mut line)? == 0 {
            break;
        }
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if text == "/exit" || text == "/quit" {
            break;
        }
        let mut mreq = client
            .post(format!("{base}/sessions/{sid}/message"))
            .json(&json!({"text": text}));
        if let Some(t) = &token {
            mreq = mreq.bearer_auth(t);
        }
        if let Err(e) = mreq.send().await {
            eprintln!("send failed: {e}");
        }
    }
    sse_task.abort();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn serve_health_and_session_lifecycle_roundtrip() {
        let dir = std::env::temp_dir().join(format!("arh_srv_{}", arh::osar_core::new_id("t")));
        let h = Harness::boot(dir.clone(), false).await.unwrap();
        let state = ServerState {
            harness: h,
            workdir: dir.clone(),
            user: "test".into(),
            provider: "ollama".into(),
            model: "qwen".into(),
            mode: HarnessMode::Auto,
            token: Some("secret123".into()),
            sessions: Arc::new(Mutex::new(HashMap::new())),
        };

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, build_router(state)).await;
        });

        let client = reqwest::Client::new();
        let health: Value = client
            .get(format!("http://{addr}/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health["ok"], true);
        assert_eq!(health["service"], "arh-serve");

        // Unauthorized without token
        let unauth = client
            .post(format!("http://{addr}/sessions"))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // Authorized session creation
        let sess: Value = client
            .post(format!("http://{addr}/sessions"))
            .bearer_auth("secret123")
            .json(&json!({"title": "ci-check"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(sess["title"], "ci-check");

        srv.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
