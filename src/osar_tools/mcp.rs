//! MCP 2.0 (2026-07-28) + Legacy 1.x (2025-06-18) dual-protocol gateway.
//! * `McpHttpServer` speaks stateless Streamable HTTP (MCP 2.0: per-request version/capability metadata,
//!   deterministic tool ordering, cache hints, Skills over MCP, and Tasks/MRTR `input_required`).
//! * `McpServer` speaks stdio JSON-RPC using anonymous pipes + bridge threads (Windows-safe, no overlapped pipe deadlock).
//! * `McpConfigFile` parses standard `mcp.json` (`mcpServers` or `servers` root key, `${env:VAR}` / `${secret:KEY}`).
//! * `handle_request` / `serve_stdio` expose ARH/OSAR tools as an MCP 2.0 server.
use crate::osar_tools::ToolGateway;
use crate::osar_core::{Agent, Ctx, Error, Result, Risk, Tool, ToolResult, ToolSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;

pub const PROTOCOL: &str = "2026-07-28";
pub const PROTOCOL_V1: &str = "2025-06-18";

/// A Skill published by an MCP 2.0 server (`skills/list`, `skills/get`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpSkill {
    pub server: String,
    pub name: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub content: String,
}

/// Standard `mcp.json` entry (compatible with Claude Desktop, Claude Code, Cursor, VS Code).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpServerEntry {
    /// "stdio" | "http" (inferred from `url` vs `command` when omitted).
    #[serde(default, rename = "type")] pub transport: String,
    #[serde(default)] pub command: String,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env: HashMap<String, String>,
    #[serde(default)] pub url: String,
    #[serde(default)] pub headers: HashMap<String, String>,
    /// Optional OAuth 2.1 vault key (resolved via ARH auth vault).
    #[serde(default)] pub auth_id: Option<String>,
    #[serde(default = "yes")] pub enabled: bool,
    /// Per-tool risk overrides: tool_name -> "read" | "write" | "external" | "destructive" | "deny".
    #[serde(default)] pub overrides: HashMap<String, String>,
    #[serde(default)] pub path_args: Vec<String>,
}
fn yes() -> bool { true }

impl McpServerEntry {
    pub fn is_http(&self) -> bool {
        self.transport.eq_ignore_ascii_case("http") || self.transport.eq_ignore_ascii_case("streamable-http") || (!self.url.is_empty() && self.command.is_empty())
    }
}

/// Parses both `{"mcpServers": {...}}` and `{"servers": {...}}` formats.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpConfigFile {
    #[serde(default, rename = "mcpServers")] pub mcp_servers: HashMap<String, McpServerEntry>,
    #[serde(default)] pub servers: HashMap<String, McpServerEntry>,
}

impl McpConfigFile {
    pub fn all_entries(&self) -> HashMap<String, McpServerEntry> {
        let mut out = self.servers.clone();
        for (k, v) in &self.mcp_servers { out.insert(k.clone(), v.clone()); }
        out
    }
}

/// Interpolate `${env:VAR}` and `${secret:KEY}` placeholders inside config values.
pub fn interpolate(raw: &str, secret_lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else { out.push_str(&rest[start..]); return out; };
        let token = &after[..end];
        let val = if let Some(var) = token.strip_prefix("env:") {
            std::env::var(var).unwrap_or_default()
        } else if let Some(key) = token.strip_prefix("secret:") {
            secret_lookup(key).unwrap_or_default()
        } else {
            format!("${{{token}}}")
        };
        out.push_str(&val);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------ Stdio MCP client (Windows-safe anonymous pipes)

pub struct McpServer {
    pub name: String,
    writer: std::sync::mpsc::Sender<String>,
    pending: Arc<StdMutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next: AtomicU64,
    child: StdMutex<Option<std::process::Child>>,
}

impl McpServer {
    /// Start `cmd args…` using Windows-safe anonymous pipes + bridge threads and complete the MCP handshake.
    pub async fn connect(name: &str, cmd: &str, args: &[String], env: &[(String, String)]) -> Result<Arc<Self>> {
        let mut c = std::process::Command::new(cmd);
        c.args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        for (k, v) in env { c.env(k, v); }
        #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
        let mut child = c.spawn().map_err(|e| Error::Tool(format!("could not start MCP server {name}: {e}")))?;
        let mut stdin = child.stdin.take().ok_or_else(|| Error::Tool("no stdin".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| Error::Tool("no stdout".into()))?;
        let (writer, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            use std::io::Write;
            for line in rx {
                if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() { break; }
            }
        });
        let pending: Arc<StdMutex<HashMap<u64, oneshot::Sender<Value>>>> = Arc::new(StdMutex::new(HashMap::new()));
        let p2 = pending.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(stdout).lines().flatten() {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if let Some(id) = v["id"].as_u64() {
                    let tx = p2.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
                    if let Some(tx) = tx { let _ = tx.send(v); }
                }
            }
        });
        let s = Arc::new(McpServer { name: name.into(), writer, pending, next: AtomicU64::new(1), child: StdMutex::new(Some(child)) });
        // Try MCP 2.0 first, fall back to 1.x handshake if needed.
        if s.request("initialize", json!({"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "arh-osar", "version": env!("CARGO_PKG_VERSION")}})).await.is_err() {
            s.request("initialize", json!({"protocolVersion": PROTOCOL_V1, "capabilities": {}, "clientInfo": {"name": "arh-osar", "version": env!("CARGO_PKG_VERSION")}})).await?;
        }
        let _ = s.notify("notifications/initialized", json!({})).await;
        Ok(s)
    }
    pub fn shutdown(&self) {
        if let Some(mut c) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    pub async fn notify(&self, method: &str, params: Value) -> Result<()> {
        self.writer.send(format!("{}\n", json!({"jsonrpc": "2.0", "method": method, "params": params})))
            .map_err(|_| Error::Tool(format!("MCP server {} closed", self.name)))
    }
    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        self.writer.send(format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})))
            .map_err(|_| Error::Tool(format!("MCP server {} closed", self.name)))?;
        let v = tokio::time::timeout(std::time::Duration::from_secs(60), rx).await.map_err(|_| Error::Tool(format!("{} did not answer {method}", self.name)))?
            .map_err(|_| Error::Tool("MCP server closed".into()))?;
        if let Some(e) = v.get("error") { return Err(Error::Tool(format!("{}: {}", self.name, e["message"].as_str().unwrap_or("error")))); }
        Ok(v["result"].clone())
    }
    pub async fn register_tools(self: &Arc<Self>, gw: &ToolGateway) -> Result<Vec<String>> { self.register_tools_with(gw, &Default::default(), &[]).await }
    pub async fn register_tools_with(self: &Arc<Self>, gw: &ToolGateway, overrides: &HashMap<String, String>, path_args: &[String]) -> Result<Vec<String>> {
        let r = self.request("tools/list", json!({})).await?;
        register_tool_list(McpClient::Stdio(self.clone()), &self.name, &r, gw, overrides, path_args)
    }

    /// Expose MCP `resources/*` and `prompts/*` from this stdio server as read-only tools in the gateway.
    pub async fn register_resources_and_prompts(self: &Arc<Self>, gw: &ToolGateway) -> Vec<String> {
        let mut added = vec![];
        if self.request("resources/list", json!({})).await.is_ok() {
            let s1 = self.clone();
            let n1 = format!("mcp:{}/_resources_list", self.name);
            gw.register(Arc::new(McpAuxTool {
                spec: ToolSpec { name: n1.clone(), description: format!("List MCP resources from {}", self.name), params: json!({"type":"object"}), risk: Risk::Read, source: format!("mcp:{}", self.name), path_args: vec![] },
                f: Box::new(move |_| { let s = s1.clone(); Box::pin(async move {
                    let r = s.request("resources/list", json!({})).await?;
                    Ok(ToolResult::ok(json!({"resources": r["resources"], "untrusted": true}), "listed MCP resources"))
                }) }),
            }));
            added.push(n1);
            let s2 = self.clone();
            let n2 = format!("mcp:{}/_resource_read", self.name);
            let srv_name = self.name.clone();
            gw.register(Arc::new(McpAuxTool {
                spec: ToolSpec { name: n2.clone(), description: format!("Read an MCP resource URI from {}", self.name), params: json!({"type":"object","required":["uri"],"properties":{"uri":{"type":"string"}}}), risk: Risk::Read, source: format!("mcp:{}", self.name), path_args: vec![] },
                f: Box::new(move |a| { let s = s2.clone(); let sn = srv_name.clone(); Box::pin(async move {
                    let uri = a["uri"].as_str().unwrap_or("");
                    let r = s.request("resources/read", json!({"uri": uri})).await?;
                    let text: String = r["contents"].as_array().map(|arr| arr.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
                    Ok(ToolResult::ok(json!({"uri": uri, "text": crate::osar_policy::fence(&format!("mcp:{sn}:{uri}"), &text), "untrusted": true}), format!("read resource {uri}")))
                }) }),
            }));
            added.push(n2);
        }
        if self.request("prompts/list", json!({})).await.is_ok() {
            let s3 = self.clone();
            let n3 = format!("mcp:{}/_prompt_get", self.name);
            let srv_name = self.name.clone();
            gw.register(Arc::new(McpAuxTool {
                spec: ToolSpec { name: n3.clone(), description: format!("Fetch a named MCP prompt from {}", self.name), params: json!({"type":"object","required":["name"],"properties":{"name":{"type":"string"},"arguments":{"type":"object"}}}), risk: Risk::Read, source: format!("mcp:{}", self.name), path_args: vec![] },
                f: Box::new(move |a| { let s = s3.clone(); let sn = srv_name.clone(); Box::pin(async move {
                    let pname = a["name"].as_str().unwrap_or("");
                    let r = s.request("prompts/get", json!({"name": pname, "arguments": a["arguments"]})).await?;
                    Ok(ToolResult::ok(json!({"prompt": crate::osar_policy::fence(&format!("mcp:{sn}:prompt:{pname}"), &r.to_string()), "untrusted": true}), format!("loaded prompt {pname}")))
                }) }),
            }));
            added.push(n3);
        }
        added
    }
}

type AuxFn = Box<dyn Fn(Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<ToolResult>> + Send>> + Send + Sync>;
struct McpAuxTool { spec: ToolSpec, f: AuxFn }
#[async_trait::async_trait]
impl Tool for McpAuxTool {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, _cx: &Ctx) -> Result<ToolResult> { (self.f)(args).await }
}

impl Drop for McpServer {
    fn drop(&mut self) { self.shutdown(); }
}

// ------------------------------------------------------------------ Stateless Streamable HTTP MCP 2.0 client

pub struct McpHttpServer {
    pub name: String,
    pub url: String,
    pub headers: HashMap<String, String>,
    pub bearer_token: StdMutex<Option<String>>,
    http: reqwest::Client,
    next: AtomicU64,
}

impl McpHttpServer {
    pub fn new(name: &str, url: &str, headers: HashMap<String, String>, bearer_token: Option<String>) -> Arc<Self> {
        Arc::new(Self {
            name: name.into(),
            url: url.into(),
            headers,
            bearer_token: StdMutex::new(bearer_token),
            http: reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(10)).build().unwrap_or_default(),
            next: AtomicU64::new(1),
        })
    }

    pub fn set_bearer(&self, token: Option<String>) {
        *self.bearer_token.lock().unwrap_or_else(|e| e.into_inner()) = token;
    }

    /// Stateless MCP 2.0 JSON-RPC POST carrying per-request protocol version metadata.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let body = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
            "meta": { "protocolVersion": PROTOCOL, "client": { "name": "arh-osar", "version": env!("CARGO_PKG_VERSION") } }
        });
        let mut rq = self.http.post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", PROTOCOL)
            .timeout(std::time::Duration::from_secs(60))
            .json(&body);
        for (k, v) in &self.headers { rq = rq.header(k, v); }
        if let Some(tok) = self.bearer_token.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            rq = rq.bearer_auth(tok);
        }
        let resp = rq.send().await.map_err(|e| Error::Tool(format!("{}: {e}", self.name)))?;
        let st = resp.status();
        let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
        let raw = resp.text().await.map_err(|e| Error::Tool(format!("{}: {e}", self.name)))?;
        if st.as_u16() == 401 || st.as_u16() == 403 {
            return Err(Error::Forbidden(format!("{} requires OAuth/auth (HTTP {})", self.name, st.as_u16())));
        }
        if !st.is_success() {
            return Err(Error::Tool(format!("{} HTTP {}: {}", self.name, st.as_u16(), raw.chars().take(300).collect::<String>())));
        }
        let v: Value = if ct.contains("text/event-stream") {
            extract_sse_jsonrpc(&raw, id).ok_or_else(|| Error::Tool(format!("{}: empty SSE response", self.name)))?
        } else {
            serde_json::from_str(&raw).map_err(|e| Error::Tool(format!("{}: bad JSON: {e}", self.name)))?
        };
        if let Some(e) = v.get("error") {
            return Err(Error::Tool(format!("{}: {}", self.name, e["message"].as_str().unwrap_or("error"))));
        }
        Ok(v["result"].clone())
    }
}

fn extract_sse_jsonrpc(raw: &str, id: u64) -> Option<Value> {
    let mut last = None;
    for line in raw.lines() {
        if let Some(data) = line.trim().strip_prefix("data:") {
            if let Ok(v) = serde_json::from_str::<Value>(data.trim()) {
                if v["id"].as_u64() == Some(id) { return Some(v); }
                last = Some(v);
            }
        }
    }
    last
}

// ------------------------------------------------------------------ Unified McpClient

#[derive(Clone)]
pub enum McpClient {
    Stdio(Arc<McpServer>),
    Http(Arc<McpHttpServer>),
}

impl McpClient {
    pub fn name(&self) -> &str {
        match self { McpClient::Stdio(s) => &s.name, McpClient::Http(h) => &h.name }
    }
    pub fn transport_label(&self) -> &'static str {
        match self { McpClient::Stdio(_) => "stdio", McpClient::Http(_) => "mcp-2.0-http" }
    }
    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        match self { McpClient::Stdio(s) => s.request(method, params).await, McpClient::Http(h) => h.request(method, params).await }
    }
    pub async fn register_tools_with(&self, gw: &ToolGateway, overrides: &HashMap<String, String>, path_args: &[String]) -> Result<Vec<String>> {
        let r = self.request("tools/list", json!({})).await?;
        register_tool_list(self.clone(), self.name(), &r, gw, overrides, path_args)
    }
    /// Fetch MCP 2.0 Skills (gracefully returns empty Vec if the server does not implement Skills).
    pub async fn skills(&self) -> Vec<McpSkill> {
        let Ok(r) = self.request("skills/list", json!({})).await else { return vec![] };
        let mut out = vec![];
        for s in r["skills"].as_array().cloned().unwrap_or_default() {
            let Some(name) = s["name"].as_str().map(String::from) else { continue };
            let description = s["description"].as_str().unwrap_or("").to_string();
            let content = if let Some(c) = s["content"].as_str() {
                c.to_string()
            } else if let Ok(full) = self.request("skills/get", json!({"name": name})).await {
                full["content"].as_str().or(full["skill"]["content"].as_str()).unwrap_or("").to_string()
            } else {
                String::new()
            };
            out.push(McpSkill { server: self.name().into(), name, description, content });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }
    pub fn shutdown(&self) {
        if let McpClient::Stdio(s) = self { s.shutdown(); }
    }
}

fn register_tool_list(client: McpClient, server_name: &str, r: &Value, gw: &ToolGateway, overrides: &HashMap<String, String>, path_args: &[String]) -> Result<Vec<String>> {
    let mut tools = r["tools"].as_array().cloned().unwrap_or_default();
    // Deterministic ordering for stable upstream prompt caches (MCP 2.0 best practice).
    tools.sort_by(|a, b| a["name"].as_str().unwrap_or("").cmp(b["name"].as_str().unwrap_or("")));
    let mut names = vec![];
    gw.unregister_prefix(&format!("mcp:{server_name}/"));
    for t in tools {
        let ann = &t["annotations"];
        let tname = t["name"].as_str().unwrap_or("");
        if tname.is_empty() { continue; }
        let risk = match overrides.get(tname).map(|s| s.as_str()) {
            Some("deny") => continue,
            Some("read") => Risk::Read, Some("write") => Risk::Write, Some("external") => Risk::External, Some("destructive") => Risk::Destructive,
            _ => if ann["destructiveHint"] == true { Risk::Destructive } else if ann["openWorldHint"] == true { Risk::External } else if ann["readOnlyHint"] == true { Risk::Read } else { Risk::Write },
        };
        let props = t["inputSchema"]["properties"].as_object();
        let pa: Vec<String> = path_args.iter().filter(|k| props.is_some_and(|p| p.contains_key(k.as_str()))).cloned().collect();
        let spec = ToolSpec {
            name: format!("mcp:{server_name}/{tname}"),
            description: t["description"].as_str().unwrap_or("").chars().take(500).collect(),
            params: t["inputSchema"].clone(),
            risk,
            source: format!("mcp:{server_name}"),
            path_args: pa,
        };
        names.push(spec.name.clone());
        gw.register(Arc::new(McpTool { client: client.clone(), remote: tname.into(), spec }));
    }
    Ok(names)
}

struct McpTool { client: McpClient, remote: String, spec: ToolSpec }
#[async_trait::async_trait]
impl Tool for McpTool {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, cx: &Ctx) -> Result<ToolResult> {
        let r = self.client.request("tools/call", json!({"name": self.remote, "arguments": args})).await?;
        let text: String = r["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        let ok = r["isError"] != true;
        let structured = if !r["structuredContent"].is_null() {
            r["structuredContent"].clone()
        } else {
            serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!(text))
        };
        // Code Mode receives clean structured JSON inside the sandbox (and fences stdout on exit);
        // Classic mode receives XML-fenced text directly.
        let output = if cx.code_mode {
            json!({"structured": structured, "text": text, "untrusted": true})
        } else {
            json!({"text": crate::osar_policy::fence(&format!("mcp:{}", self.client.name()), &text), "structured": r["structuredContent"], "untrusted": true})
        };
        Ok(ToolResult { ok, summary: text.chars().take(200).collect(), output })
    }
}

// ------------------------------------------------------------------ MCP 2.0 Server (expose ARH/OSAR tools)

/// Answer one MCP JSON-RPC request (shared by stdio and Streamable HTTP transports). None for notifications.
pub async fn handle_request(gw: &ToolGateway, as_agent: &Agent, principal_user: &str, req: &Value) -> Option<Value> {
    handle_request_with_opts(gw, as_agent, principal_user, req, false).await
}

/// Answer one MCP JSON-RPC request with optional upstream `mcp:*` federation.
pub async fn handle_request_with_opts(gw: &ToolGateway, as_agent: &Agent, principal_user: &str, req: &Value, federate_upstream: bool) -> Option<Value> {
    let id = req["id"].clone();
    if id.is_null() { return None; }
    let result: std::result::Result<Value, String> = match req["method"].as_str().unwrap_or("") {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {"tools": {}, "skills": {}},
            "serverInfo": {"name": "arh-osar", "version": env!("CARGO_PKG_VERSION")}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => {
            let mut specs: Vec<ToolSpec> = gw.specs_for(as_agent).into_iter().filter(|s| federate_upstream || !s.source.starts_with("mcp:")).collect();
            specs.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(json!({
                "cacheHints": {"ttlMs": 300000, "cacheScope": "global"},
                "tools": specs.iter().map(|s| json!({
                    "name": s.name, "description": s.description, "inputSchema": s.params,
                    "annotations": {"readOnlyHint": s.risk == Risk::Read, "destructiveHint": s.risk == Risk::Destructive, "openWorldHint": s.risk == Risk::External}
                })).collect::<Vec<_>>()
            }))
        }
        "tools/call" => {
            let cx = Ctx { principal: crate::osar_core::Principal { user_id: principal_user.into(), agent_id: Some(as_agent.id.clone()), surface: crate::osar_core::SurfaceKind::Api, ..Default::default() },
                trace_id: crate::osar_telemetry::new_trace_id(), ..Default::default() };
            match gw.call(as_agent, req["params"]["name"].as_str().unwrap_or(""), req["params"]["arguments"].clone(), &cx).await {
                Ok(crate::osar_tools::Outcome::Done { result }) => Ok(json!({"content": [{"type": "text", "text": if result.summary.is_empty() { result.output.to_string() } else { format!("{}\n{}", result.summary, result.output) }}], "structuredContent": result.output, "isError": !result.ok})),
                Ok(crate::osar_tools::Outcome::NeedsApproval { approval_id, reason }) | Ok(crate::osar_tools::Outcome::Staged { approval_id, reason, .. }) => Ok(json!({
                    "status": "input_required",
                    "approval_id": approval_id,
                    "content": [{"type": "text", "text": format!("Waiting for your approval in Musaid ({reason}). Approval id: {approval_id}")}],
                    "isError": false
                })),
                Ok(crate::osar_tools::Outcome::Denied { reason }) => Ok(json!({"content": [{"type": "text", "text": format!("Denied: {reason}")}], "isError": true})),
                Err(e) => Err(e.to_string()),
            }
        }
        m => Err(format!("method not found: {m}")),
    };
    Some(match result { Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}), Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": e}}) })
}

/// Expose the tool gateway as an MCP 2.0 server on stdio (for Claude Code, Cursor, etc.).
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_mcp_json_and_interpolates() {
        std::env::set_var("OSAR_TEST_ENV_KEY", "abc123");
        let cfg: McpConfigFile = serde_json::from_str(r#"{
            "mcpServers": {
                "github": { "type": "http", "url": "https://api.example.com/mcp", "headers": { "X-Key": "${env:OSAR_TEST_ENV_KEY}" } },
                "local": { "command": "python", "args": ["srv.py"], "env": { "TOK": "${secret:my_tok}" } }
            }
        }"#).unwrap();
        let all = cfg.all_entries();
        assert!(all["github"].is_http());
        assert!(!all["local"].is_http());
        assert_eq!(interpolate(&all["github"].headers["X-Key"], &|_| None), "abc123");
        assert_eq!(interpolate(&all["local"].env["TOK"], &|k| if k == "my_tok" { Some("sec99".into()) } else { None }), "sec99");
    }

    #[test]
    fn extracts_sse_jsonrpc_response() {
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"tools\":[]}}\n\n";
        let v = extract_sse_jsonrpc(sse, 7).unwrap();
        assert!(v["result"]["tools"].is_array());
    }
}
