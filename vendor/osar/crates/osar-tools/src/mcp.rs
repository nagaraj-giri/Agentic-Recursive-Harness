//! MCP gateway.
//! * [`McpServer::connect`] starts an outside MCP server (stdio), lists its tools and registers each as
//!   `mcp:<server>/<tool>` in the gateway — so MCP calls get the same grants, approvals, spans and audit.
//!   Tool risk comes from MCP annotations (readOnlyHint → read, destructiveHint → destructive, openWorldHint → external).
//! * [`serve_stdio`] exposes the gateway as an MCP server for outside agents (governed by a fixed agent identity).
use crate::ToolGateway;
use osar_core::{Agent, Ctx, Error, Result, Risk, Tool, ToolResult, ToolSpec};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{oneshot, Mutex};

pub const PROTOCOL: &str = "2025-06-18";

pub struct McpServer {
    pub name: String,
    stdin: Mutex<ChildStdin>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next: AtomicU64,
    _child: Mutex<Child>,
}

impl McpServer {
    /// Start `cmd args…` and complete the MCP handshake.
    pub async fn connect(name: &str, cmd: &str, args: &[String], env: &[(String, String)]) -> Result<Arc<Self>> {
        let mut c = tokio::process::Command::new(cmd);
        c.args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).kill_on_drop(true);
        for (k, v) in env { c.env(k, v); }
        #[cfg(windows)] { c.creation_flags(0x08000000); }
        let mut child = c.spawn().map_err(|e| Error::Tool(format!("could not start MCP server {name}: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| Error::Tool("no stdin".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| Error::Tool("no stdout".into()))?;
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> = Arc::new(Mutex::new(HashMap::new()));
        let p2 = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if let Some(id) = v["id"].as_u64() { if let Some(tx) = p2.lock().await.remove(&id) { let _ = tx.send(v); } }
            }
        });
        let s = Arc::new(McpServer { name: name.into(), stdin: Mutex::new(stdin), pending, next: AtomicU64::new(1), _child: Mutex::new(child) });
        s.request("initialize", json!({"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "osar", "version": env!("CARGO_PKG_VERSION")}})).await?;
        s.notify("notifications/initialized", json!({})).await?;
        Ok(s)
    }
    async fn send(&self, v: &Value) -> Result<()> {
        let mut w = self.stdin.lock().await;
        w.write_all(format!("{v}\n").as_bytes()).await.map_err(|e| Error::Tool(e.to_string()))?;
        w.flush().await.map_err(|e| Error::Tool(e.to_string()))
    }
    pub async fn notify(&self, method: &str, params: Value) -> Result<()> { self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params})).await }
    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await?;
        let v = tokio::time::timeout(std::time::Duration::from_secs(120), rx).await.map_err(|_| Error::Tool(format!("{} did not answer {method}", self.name)))?
            .map_err(|_| Error::Tool("MCP server closed".into()))?;
        if let Some(e) = v.get("error") { return Err(Error::Tool(format!("{}: {}", self.name, e["message"].as_str().unwrap_or("error")))); }
        Ok(v["result"].clone())
    }
    /// List tools and register them in the gateway. Returns the registered names.
    pub async fn register_tools(self: &Arc<Self>, gw: &ToolGateway) -> Result<Vec<String>> { self.register_tools_with(gw, &Default::default(), &[]).await }

    /// Register this server's tools. `overrides`: tool name → "read" | "write" | "external" | "destructive" | "deny"
    /// ("deny" = never registered). `path_args`: argument names the policy must keep inside the shared folders.
    pub async fn register_tools_with(self: &Arc<Self>, gw: &ToolGateway, overrides: &std::collections::HashMap<String, String>, path_args: &[String]) -> Result<Vec<String>> {
        let r = self.request("tools/list", json!({})).await?;
        let mut names = vec![];
        gw.unregister_prefix(&format!("mcp:{}/", self.name));
        for t in r["tools"].as_array().cloned().unwrap_or_default() {
            let ann = &t["annotations"];
            let tname = t["name"].as_str().unwrap_or("");
            let risk = match overrides.get(tname).map(|s| s.as_str()) {
                Some("deny") => continue,
                Some("read") => Risk::Read, Some("write") => Risk::Write, Some("external") => Risk::External, Some("destructive") => Risk::Destructive,
                _ => if ann["destructiveHint"] == true { Risk::Destructive } else if ann["openWorldHint"] == true { Risk::External } else if ann["readOnlyHint"] == true { Risk::Read } else { Risk::Write },
            };
            let props = t["inputSchema"]["properties"].as_object();
            let pa: Vec<String> = path_args.iter().filter(|k| props.is_some_and(|p| p.contains_key(k.as_str()))).cloned().collect();
            let spec = ToolSpec { name: format!("mcp:{}/{}", self.name, t["name"].as_str().unwrap_or("")), description: t["description"].as_str().unwrap_or("").chars().take(500).collect(),
                params: t["inputSchema"].clone(), risk, source: format!("mcp:{}", self.name), path_args: pa };
            names.push(spec.name.clone());
            gw.register(Arc::new(McpTool { server: self.clone(), remote: t["name"].as_str().unwrap_or("").into(), spec }));
        }
        Ok(names)
    }
}

struct McpTool { server: Arc<McpServer>, remote: String, spec: ToolSpec }
#[async_trait::async_trait]
impl Tool for McpTool {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, _cx: &Ctx) -> Result<ToolResult> {
        let r = self.server.request("tools/call", json!({"name": self.remote, "arguments": args})).await?;
        let text: String = r["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        let ok = r["isError"] != true;
        // MCP output comes from outside → fenced and marked untrusted.
        Ok(ToolResult { ok, summary: text.chars().take(200).collect(), output: json!({"text": osar_policy::fence(&format!("mcp:{}", self.server.name), &text), "structured": r["structuredContent"], "untrusted": true}) })
    }
}


/// Answer one MCP JSON-RPC request (shared by stdio and HTTP transports). None for notifications.
pub async fn handle_request(gw: &ToolGateway, as_agent: &Agent, principal_user: &str, req: &Value) -> Option<Value> {
    let id = req["id"].clone();
    if id.is_null() { return None; }
    let result: std::result::Result<Value, String> = match req["method"].as_str().unwrap_or("") {
        "initialize" => Ok(json!({"protocolVersion": PROTOCOL, "capabilities": {"tools": {}}, "serverInfo": {"name": "osar", "version": env!("CARGO_PKG_VERSION")}})),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": gw.specs_for(as_agent).iter().filter(|s| !s.source.starts_with("mcp:")).map(|s| json!({"name": s.name, "description": s.description, "inputSchema": s.params,
            "annotations": {"readOnlyHint": s.risk == Risk::Read, "destructiveHint": s.risk == Risk::Destructive}})).collect::<Vec<_>>()})),
        "tools/call" => {
            let cx = Ctx { principal: osar_core::Principal { user_id: principal_user.into(), agent_id: Some(as_agent.id.clone()), surface: osar_core::SurfaceKind::Api, ..Default::default() },
                trace_id: osar_telemetry::new_trace_id(), ..Default::default() };
            match gw.call(as_agent, req["params"]["name"].as_str().unwrap_or(""), req["params"]["arguments"].clone(), &cx).await {
                Ok(crate::Outcome::Done { result }) => Ok(json!({"content": [{"type": "text", "text": if result.summary.is_empty() { result.output.to_string() } else { format!("{}\n{}", result.summary, result.output) }}], "isError": !result.ok})),
                Ok(crate::Outcome::NeedsApproval { approval_id, reason }) => Ok(json!({"content": [{"type": "text", "text": format!("Waiting for human approval ({reason}). Approval id: {approval_id}")}], "isError": false})),
                Ok(crate::Outcome::Denied { reason }) => Ok(json!({"content": [{"type": "text", "text": format!("Denied: {reason}")}], "isError": true})),
                Err(e) => Err(e.to_string()),
            }
        }
        m => Err(format!("method not found: {m}")),
    };
    Some(match result { Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}), Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": e}}) })
}

/// Expose the tool gateway as an MCP server on stdio (for Claude Code, Cursor, etc.).
pub async fn serve_stdio(gw: Arc<ToolGateway>, as_agent: Agent, principal_user: &str) -> Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    while let Ok(Some(l)) = lines.next_line().await {
        let Ok(req) = serde_json::from_str::<Value>(&l) else { continue };
        if let Some(resp) = handle_request(&gw, &as_agent, principal_user, &req).await {
            let _ = out.write_all(format!("{resp}\n").as_bytes()).await; let _ = out.flush().await;
        }
    }
    Ok(())
}
