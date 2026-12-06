//! Agent-to-Agent (A2A) protocol interoperability:
//! - Server: `GET /.well-known/agent.json` (Agent Card) + `POST /v1/a2a` (`tasks/send`, `tasks/get`, `tasks/cancel`).
//! - Client: `A2aRemoteClient` + `a2a_delegate_tool` to route work from OSAR to remote A2A agents (MAF, ADK, CrewAI).
use osar_core::{Ctx, Error, Job, JobStatus, Principal, Result, Risk, SurfaceKind, Thread, Tool, ToolResult, ToolSpec, WorkRequest};
use osar_runtime::Runtime;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// Build an A2A-compliant Agent Card advertising OSAR's enabled agents as skills.
pub fn agent_card(rt: &Runtime, base_url: &str) -> Value {
    let skills: Vec<Value> = rt.store.all_agents().unwrap_or_default().into_iter().filter(|a| a.enabled).map(|a| {
        json!({
            "id": a.name.to_lowercase().replace(' ', "-"),
            "name": a.name,
            "description": if a.instructions.is_empty() { format!("{} agent", a.role) } else { a.instructions },
            "tags": a.skills,
        })
    }).collect();
    json!({
        "name": "OSAR — OneSpace Agent Runtime",
        "description": "Local-first multi-agent runtime with policy governance, approvals, BYOK LLM gateway, and audit trail.",
        "url": format!("{}/v1/a2a", base_url.trim_end_matches('/')),
        "version": env!("CARGO_PKG_VERSION"),
        "protocolVersion": "0.2",
        "capabilities": { "streaming": true, "pushNotifications": false, "stateTransitionHistory": true },
        "authentication": { "schemes": ["Bearer"] },
        "defaultInputModes": ["text/plain", "application/json"],
        "defaultOutputModes": ["text/plain", "application/json"],
        "skills": skills
    })
}

fn job_to_a2a_task(j: &Job) -> Value {
    let state = match j.status {
        JobStatus::Planning => "submitted",
        JobStatus::Running | JobStatus::Qa => "working",
        JobStatus::WaitingUser | JobStatus::Paused | JobStatus::Review => "input-required",
        JobStatus::Done => "completed",
        JobStatus::Failed => "failed",
        JobStatus::Cancelled => "canceled",
    };
    let artifacts = match &j.result {
        Some(res) => json!([{"name": "result", "parts": [{"type": "text", "text": res}]}]),
        None => json!([]),
    };
    json!({
        "id": j.id,
        "status": { "state": state, "timestamp": j.updated_at },
        "artifacts": artifacts,
        "metadata": { "title": j.title, "qa_loops": j.qa_loops }
    })
}

/// Handle one A2A JSON-RPC 2.0 request (`tasks/send`, `tasks/get`, `tasks/cancel`).
pub async fn handle_rpc(rt: &Arc<Runtime>, req: &Value, principal: Principal) -> Value {
    let id = req["id"].clone();
    let params = &req["params"];
    let res: Result<Value> = match req["method"].as_str().unwrap_or("") {
        "tasks/send" => {
            let text = params["message"]["parts"].as_array()
                .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"))
                .filter(|s| !s.trim().is_empty())
                .or_else(|| params["text"].as_str().map(String::from))
                .unwrap_or_default();
            let agent = params["skill"].as_str().or(params["agent"].as_str()).map(String::from);
            let wait_ms = params["wait_ms"].as_u64().unwrap_or(0).min(15_000);
            let job = rt.submit(WorkRequest {
                text,
                principal,
                origin: Thread { kind: SurfaceKind::Api, id: format!("a2a:{}", params["id"].as_str().unwrap_or("task")), parent: None },
                agent,
                ..Default::default()
            }).await;
            match job {
                Ok(mut j) => {
                    if wait_ms > 0 {
                        let deadline = std::time::Instant::now() + Duration::from_millis(wait_ms);
                        while std::time::Instant::now() < deadline {
                            if let Ok(cur) = rt.store.job(&j.id) {
                                j = cur;
                                if matches!(j.status, JobStatus::Done | JobStatus::Failed | JobStatus::WaitingUser | JobStatus::Cancelled) { break; }
                            }
                            tokio::time::sleep(Duration::from_millis(25)).await;
                        }
                    }
                    Ok(job_to_a2a_task(&j))
                }
                Err(e) => Err(e),
            }
        }
        "tasks/get" => {
            let tid = params["id"].as_str().unwrap_or("");
            rt.store.job(tid).map(|j| job_to_a2a_task(&j))
        }
        "tasks/cancel" => {
            let tid = params["id"].as_str().unwrap_or("");
            rt.cancel(tid, &principal).await.map(|j| job_to_a2a_task(&j))
        }
        m => Err(Error::Invalid(format!("unsupported A2A method: {m}"))),
    };
    match res {
        Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": e.to_string()}}),
    }
}

/// Client for delegating tasks to external A2A-compliant agents (Google ADK, MAF, CrewAI, other OSAR nodes).
pub struct A2aRemoteClient {
    pub name: String,
    pub base_url: String,
    pub bearer: Option<String>,
    http: reqwest::Client,
}

impl A2aRemoteClient {
    pub fn new(name: impl Into<String>, base_url: impl Into<String>, bearer: Option<String>) -> Self {
        Self { name: name.into(), base_url: base_url.into().trim_end_matches('/').into(), bearer, http: reqwest::Client::new() }
    }

    pub async fn fetch_card(&self) -> Result<Value> {
        let r = self.http.get(format!("{}/.well-known/agent.json", self.base_url)).timeout(Duration::from_secs(15)).send().await.map_err(|e| Error::Tool(e.to_string()))?;
        if !r.status().is_success() { return Err(Error::Tool(format!("A2A card HTTP {}", r.status()))); }
        r.json().await.map_err(|e| Error::Tool(e.to_string()))
    }

    pub async fn send_task(&self, text: &str, skill: Option<&str>, wait_ms: u64) -> Result<Value> {
        let endpoint = if self.base_url.ends_with("/a2a") { self.base_url.clone() } else { format!("{}/v1/a2a", self.base_url) };
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tasks/send",
            "params": {
                "skill": skill,
                "wait_ms": wait_ms,
                "message": { "role": "user", "parts": [{ "type": "text", "text": text }] }
            }
        });
        let mut rq = self.http.post(&endpoint).json(&body).timeout(Duration::from_secs(60));
        if let Some(tok) = &self.bearer { rq = rq.bearer_auth(tok); }
        let r = rq.send().await.map_err(|e| Error::Tool(e.to_string()))?;
        if !r.status().is_success() { return Err(Error::Tool(format!("A2A task HTTP {}", r.status()))); }
        let v: Value = r.json().await.map_err(|e| Error::Tool(e.to_string()))?;
        if let Some(e) = v.get("error") { return Err(Error::Tool(format!("A2A error: {}", e["message"].as_str().unwrap_or("error")))); }
        Ok(v["result"].clone())
    }
}

/// Expose a remote A2A agent as a policy-governed `a2a:<name>` tool (`Risk::External`, untrusted output).
pub fn a2a_delegate_tool(client: Arc<A2aRemoteClient>, description: impl Into<String>) -> Arc<dyn Tool> {
    Arc::new(A2aTool { client, description: description.into() })
}

struct A2aTool { client: Arc<A2aRemoteClient>, description: String }
#[async_trait::async_trait]
impl Tool for A2aTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: format!("a2a:{}", self.client.name),
            description: self.description.clone(),
            params: json!({"type":"object","required":["text"],"properties":{"text":{"type":"string"},"skill":{"type":"string"}}}),
            risk: Risk::External,
            source: format!("a2a:{}", self.client.name),
            path_args: vec![],
        }
    }
    async fn call(&self, args: Value, _cx: &Ctx) -> Result<ToolResult> {
        let text = args["text"].as_str().unwrap_or("");
        let skill = args["skill"].as_str();
        let res = self.client.send_task(text, skill, 10_000).await?;
        let raw = res.to_string();
        Ok(ToolResult::ok(json!({"task": res, "text": osar_policy::fence(&format!("a2a:{}", self.client.name), &raw), "untrusted": true}), format!("A2A task {}", res["status"]["state"].as_str().unwrap_or("sent"))))
    }
}
