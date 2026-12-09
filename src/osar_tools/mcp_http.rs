//! Streamable HTTP / SSE MCP client + OAuth 2.1 PKCE helper.
//! Connects to remote hosted MCP servers (e.g. GitHub, Linear, Notion, Slack) over HTTP,
//! preserving OSAR's default-deny tool grants, approvals, untrusted-content fencing, and telemetry.
use crate::osar_tools::builtin::b64url_encode;
use crate::osar_tools::mcp::PROTOCOL;
use crate::osar_tools::ToolGateway;
use crate::osar_core::{Ctx, Error, Result, Risk, Tool, ToolResult, ToolSpec};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// Remote Streamable HTTP MCP client supporting both JSON and SSE responses plus `Mcp-Session-Id`.
pub struct HttpMcpServer {
    pub name: String,
    pub url: String,
    bearer: RwLock<Option<String>>,
    headers: HashMap<String, String>,
    session_id: RwLock<Option<String>>,
    next: AtomicU64,
    http: reqwest::Client,
}

impl HttpMcpServer {
    pub async fn connect(name: &str, url: &str, bearer: Option<String>, headers: HashMap<String, String>) -> Result<Arc<Self>> {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(120)).build().map_err(|e| Error::Tool(e.to_string()))?;
        let s = Arc::new(Self {
            name: name.into(),
            url: url.into(),
            bearer: RwLock::new(bearer),
            headers,
            session_id: RwLock::new(None),
            next: AtomicU64::new(1),
            http,
        });
        s.request("initialize", json!({"protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": {"name": "osar", "version": env!("CARGO_PKG_VERSION")}})).await?;
        let _ = s.notify("notifications/initialized", json!({})).await;
        Ok(s)
    }

    pub fn set_bearer(&self, token: Option<String>) { *self.bearer.write().unwrap_or_else(|e| e.into_inner()) = token; }
    pub fn session_id(&self) -> Option<String> { self.session_id.read().unwrap_or_else(|e| e.into_inner()).clone() }

    fn build_post(&self, body: &Value) -> reqwest::RequestBuilder {
        let mut rq = self.http.post(&self.url)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", PROTOCOL)
            .json(body);
        if let Some(tok) = self.bearer.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            rq = rq.bearer_auth(tok);
        }
        if let Some(sid) = self.session_id.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            rq = rq.header("Mcp-Session-Id", sid);
        }
        for (k, v) in &self.headers { rq = rq.header(k, v); }
        rq
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<()> {
        let body = json!({"jsonrpc": "2.0", "method": method, "params": params});
        let _ = self.build_post(&body).send().await.map_err(|e| Error::Tool(e.to_string()))?;
        Ok(())
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let resp = self.build_post(&body).send().await.map_err(|e| Error::Tool(format!("{}: {e}", self.name)))?;
        if let Some(sid) = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            *self.session_id.write().unwrap_or_else(|e| e.into_inner()) = Some(sid.to_string());
        }
        let st = resp.status();
        let ctype = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        let text = resp.text().await.map_err(|e| Error::Tool(e.to_string()))?;
        if !st.is_success() {
            return Err(Error::Tool(format!("{} HTTP {}: {}", self.name, st.as_u16(), text.chars().take(300).collect::<String>())));
        }
        let v: Value = if ctype.contains("text/event-stream") {
            parse_sse_jsonrpc(&text, id).ok_or_else(|| Error::Tool(format!("{}: no JSON-RPC message in SSE stream", self.name)))?
        } else {
            serde_json::from_str(&text).map_err(|e| Error::Tool(format!("{}: bad JSON: {e}", self.name)))?
        };
        if let Some(e) = v.get("error") {
            return Err(Error::Tool(format!("{}: {}", self.name, e["message"].as_str().unwrap_or("error"))));
        }
        Ok(v["result"].clone())
    }

    pub async fn register_tools(self: &Arc<Self>, gw: &ToolGateway) -> Result<Vec<String>> {
        self.register_tools_with(gw, &Default::default(), &[]).await
    }

    pub async fn register_tools_with(self: &Arc<Self>, gw: &ToolGateway, overrides: &HashMap<String, String>, path_args: &[String]) -> Result<Vec<String>> {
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
            let spec = ToolSpec {
                name: format!("mcp:{}/{}", self.name, tname),
                description: t["description"].as_str().unwrap_or("").chars().take(500).collect(),
                params: t["inputSchema"].clone(),
                risk,
                source: format!("mcp:{}", self.name),
                path_args: pa,
            };
            names.push(spec.name.clone());
            gw.register(Arc::new(HttpMcpTool { server: self.clone(), remote: tname.into(), spec }));
        }
        Ok(names)
    }

    /// Expose remote MCP `resources/*` and `prompts/*` as read-only tools in the gateway.
    pub async fn register_resources_and_prompts(self: &Arc<Self>, gw: &ToolGateway) -> Vec<String> {
        let mut added = vec![];
        if self.request("resources/list", json!({})).await.is_ok() {
            let n1 = format!("mcp:{}/_resources_list", self.name);
            gw.register(Arc::new(HttpMcpMethodTool {
                server: self.clone(), method: "resources/list".into(),
                spec: ToolSpec { name: n1.clone(), description: format!("List MCP resources from {}", self.name), params: json!({"type":"object"}), risk: Risk::Read, source: format!("mcp:{}", self.name), path_args: vec![] },
            }));
            added.push(n1);
            let n2 = format!("mcp:{}/_resource_read", self.name);
            gw.register(Arc::new(HttpMcpMethodTool {
                server: self.clone(), method: "resources/read".into(),
                spec: ToolSpec { name: n2.clone(), description: format!("Read an MCP resource URI from {}", self.name), params: json!({"type":"object","required":["uri"],"properties":{"uri":{"type":"string"}}}), risk: Risk::Read, source: format!("mcp:{}", self.name), path_args: vec![] },
            }));
            added.push(n2);
        }
        if self.request("prompts/list", json!({})).await.is_ok() {
            let n3 = format!("mcp:{}/_prompt_get", self.name);
            gw.register(Arc::new(HttpMcpMethodTool {
                server: self.clone(), method: "prompts/get".into(),
                spec: ToolSpec { name: n3.clone(), description: format!("Fetch a named MCP prompt from {}", self.name), params: json!({"type":"object","required":["name"],"properties":{"name":{"type":"string"},"arguments":{"type":"object"}}}), risk: Risk::Read, source: format!("mcp:{}", self.name), path_args: vec![] },
            }));
            added.push(n3);
        }
        added
    }
}

fn parse_sse_jsonrpc(sse: &str, id: u64) -> Option<Value> {
    let mut last = None;
    for line in sse.lines() {
        let Some(data) = line.trim().strip_prefix("data:") else { continue };
        let data = data.trim();
        if data.is_empty() { continue; }
        if let Ok(v) = serde_json::from_str::<Value>(data) {
            if v["id"].as_u64() == Some(id) { return Some(v); }
            last = Some(v);
        }
    }
    last
}

struct HttpMcpTool { server: Arc<HttpMcpServer>, remote: String, spec: ToolSpec }
#[async_trait::async_trait]
impl Tool for HttpMcpTool {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, _cx: &Ctx) -> Result<ToolResult> {
        let r = self.server.request("tools/call", json!({"name": self.remote, "arguments": args})).await?;
        let text: String = r["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        let ok = r["isError"] != true;
        Ok(ToolResult { ok, summary: text.chars().take(200).collect(), output: json!({"text": crate::osar_policy::fence(&format!("mcp:{}", self.server.name), &text), "structured": r["structuredContent"], "untrusted": true}) })
    }
}

struct HttpMcpMethodTool { server: Arc<HttpMcpServer>, method: String, spec: ToolSpec }
#[async_trait::async_trait]
impl Tool for HttpMcpMethodTool {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, _cx: &Ctx) -> Result<ToolResult> {
        let r = self.server.request(&self.method, args).await?;
        let text = serde_json::to_string(&r).unwrap_or_default();
        Ok(ToolResult::ok(json!({"text": crate::osar_policy::fence(&format!("mcp:{}:{}", self.server.name, self.method), &text), "untrusted": true}), format!("{} ok", self.method)))
    }
}

/// OAuth 2.1 PKCE (S256) flow helper for remote MCP servers (`osar mcp login`).
#[derive(Debug, Clone)]
pub struct OAuthPkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl OAuthPkce {
    pub fn generate() -> Self {
        let v_bytes: [u8; 32] = rand::random();
        let s_bytes: [u8; 16] = rand::random();
        let verifier = b64url_encode(&v_bytes);
        let challenge = b64url_encode(&Sha256::digest(verifier.as_bytes()));
        let state = b64url_encode(&s_bytes);
        Self { verifier, challenge, state }
    }

    pub fn authorization_url(&self, auth_endpoint: &str, client_id: &str, redirect_uri: &str, scopes: &[&str]) -> String {
        let sep = if auth_endpoint.contains('?') { '&' } else { '?' };
        let scope = scopes.join(" ");
        format!(
            "{auth_endpoint}{sep}response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}&scope={}",
            url_encode(client_id), url_encode(redirect_uri), self.challenge, self.state, url_encode(&scope)
        )
    }

    pub async fn exchange_code(&self, token_endpoint: &str, client_id: &str, redirect_uri: &str, code: &str) -> Result<Value> {
        let resp = reqwest::Client::new()
            .post(token_endpoint)
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client_id),
                ("redirect_uri", redirect_uri),
                ("code", code),
                ("code_verifier", &self.verifier),
            ])
            .timeout(Duration::from_secs(30))
            .send().await.map_err(|e| Error::Tool(e.to_string()))?;
        let st = resp.status();
        let body = resp.text().await.map_err(|e| Error::Tool(e.to_string()))?;
        if !st.is_success() { return Err(Error::Tool(format!("OAuth token exchange HTTP {}: {body}", st.as_u16()))); }
        serde_json::from_str(&body).map_err(|e| Error::Tool(format!("bad OAuth token JSON: {e}")))
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { out.push(b as char); }
        else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::Agent;
    use crate::osar_store::Store;
    use crate::osar_telemetry::Telemetry;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn streamable_http_mcp_tools_resources_and_federation() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16384];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let raw = String::from_utf8_lossy(&buf[..n]);
                    let body = raw.split("\r\n\r\n").nth(1).unwrap_or("{}");
                    let req: Value = serde_json::from_str(body).unwrap_or_default();
                    let id = req["id"].clone();
                    let (ctype, resp_body) = match req["method"].as_str().unwrap_or("") {
                        "initialize" => ("application/json", json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":PROTOCOL,"capabilities":{"tools":{},"resources":{}}}}).to_string()),
                        "tools/list" => ("text/event-stream", format!("event: message\ndata: {}\n\n", json!({"jsonrpc":"2.0","id":id,"result":{"tools":[{"name":"search","description":"search issues","inputSchema":{"type":"object","properties":{"q":{"type":"string"}}},"annotations":{"readOnlyHint":true}}]}}))),
                        "tools/call" => ("application/json", json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":"issue #42"}],"isError":false}}).to_string()),
                        "resources/list" => ("application/json", json!({"jsonrpc":"2.0","id":id,"result":{"resources":[{"uri":"linear://team/eng"}]}}).to_string()),
                        "resources/read" => ("application/json", json!({"jsonrpc":"2.0","id":id,"result":{"contents":[{"uri":"linear://team/eng","text":"Roadmap Q3"}]}}).to_string()),
                        _ => ("application/json", json!({"jsonrpc":"2.0","id":id,"result":{}}).to_string()),
                    };
                    let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nMcp-Session-Id: sess-1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}", resp_body.len());
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.shutdown().await;
                });
            }
        });
        let store = Arc::new(Store::memory().unwrap());
        let gw = ToolGateway::new(store, Telemetry::disabled());
        let srv = HttpMcpServer::connect("linear", &format!("http://{addr}/mcp"), Some("tok-123".into()), HashMap::new()).await.unwrap();
        assert_eq!(srv.session_id().as_deref(), Some("sess-1"));
        let names = srv.register_tools(&gw).await.unwrap();
        assert_eq!(names, vec!["mcp:linear/search"]);
        let aux = srv.register_resources_and_prompts(&gw).await;
        assert!(aux.iter().any(|n| n == "mcp:linear/_resource_read"), "{aux:?}");

        let agent = Agent { id: "a".into(), name: "A".into(), tools: vec!["mcp:linear/*".into()], ..Default::default() };
        match gw.call(&agent, "mcp:linear/search", json!({"q": "bug"}), &Ctx::default()).await.unwrap() {
            crate::osar_tools::Outcome::Done { result } => {
                assert!(result.ok);
                assert_eq!(result.output["untrusted"], true);
                assert!(result.output["text"].as_str().unwrap().contains("issue #42"));
            }
            o => panic!("unexpected {o:?}"),
        }
        // Federation off vs on
        let hidden = crate::osar_tools::mcp::handle_request_with_opts(&gw, &agent, "raj", &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}), false).await.unwrap();
        assert!(hidden["result"]["tools"].as_array().unwrap().is_empty());
        let fed = crate::osar_tools::mcp::handle_request_with_opts(&gw, &agent, "raj", &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), true).await.unwrap();
        assert!(fed["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "mcp:linear/search"), "{fed}");

        // OAuth PKCE S256 sanity check
        let pkce = OAuthPkce::generate();
        let url = pkce.authorization_url("https://auth.example.com/authorize", "cid", "http://127.0.0.1:9999/cb", &["read", "write"]);
        assert!(url.contains("code_challenge_method=S256") && url.contains(&pkce.challenge) && url.contains(&pkce.state));
    }
}
