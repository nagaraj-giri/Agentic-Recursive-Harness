//! # osar-plugin — plugins in any language
//! A plugin is a folder with `osar-plugin.json` and an executable. OSAR starts it and talks
//! newline-delimited JSON-RPC 2.0 over stdio (no ports). Protocol `osar-plugin/1`:
//!
//! | Method | Params | Result |
//! |---|---|---|
//! | `initialize` | `{protocol, host}` | `{name, version, tools: [ToolSpec], providers: [{id, models}]}` |
//! | `tools/call` | `{name, args, principal}` | `ToolResult {ok, output, summary}` |
//! | `llm/complete` | `{provider, request: LlmRequest}` | `LlmResponse {text, usage, model}` |
//! | `shutdown` | `{}` | `{}` |
//!
//! Manifest: `{"name": "echo", "command": ["python", "plugin.py"], "env": {}}`
use async_trait::async_trait;
use osar_core::{Ctx, Error, LlmRequest, LlmResponse, ModelInfo, Provider, Result, Tool, ToolResult, ToolSpec};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

pub const PROTOCOL: &str = "osar-plugin/1";

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest { pub name: String, pub command: Vec<String>, #[serde(default)] pub env: HashMap<String, String> }

pub struct Plugin {
    pub manifest: Manifest,
    pub info: Value,
    // Anonymous pipes + bridge threads: tokio's overlapped named pipes deadlock with
    // synchronous-stdio runtimes (e.g. Python's CRT) on Windows; std pipes work everywhere.
    writer: std::sync::mpsc::Sender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>,
    next: AtomicU64,
    child: Mutex<Option<std::process::Child>>,
}

impl Plugin {
    pub async fn start(dir: &Path) -> Result<Arc<Self>> {
        let m: Manifest = serde_json::from_str(&std::fs::read_to_string(dir.join("osar-plugin.json"))?)?;
        let (bin, args) = m.command.split_first().ok_or_else(|| Error::Invalid("plugin command empty".into()))?;
        let bin_path = if dir.join(bin).exists() { dir.join(bin) } else { std::path::PathBuf::from(bin) };
        let mut c = std::process::Command::new(bin_path);
        c.args(args).current_dir(dir).envs(&m.env).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
        let mut child = c.spawn().map_err(|e| Error::Internal(format!("plugin {}: {e}", m.name)))?;
        let mut stdin = child.stdin.take().ok_or_else(|| Error::Internal("no stdin".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| Error::Internal("no stdout".into()))?;
        let (writer, rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            use std::io::Write;
            for line in rx {
                if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() { break; }
            }
        });
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>> = Arc::new(Mutex::new(HashMap::new()));
        let p2 = pending.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(stdout).lines().flatten() {
                if let Ok(v) = serde_json::from_str::<Value>(&l) {
                    if let Some(id) = v["id"].as_u64() {
                        let tx = p2.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
                        if let Some(tx) = tx { let _ = tx.send(v); }
                    }
                }
            }
        });
        let mut p = Plugin { manifest: m, info: Value::Null, writer, pending, next: AtomicU64::new(1), child: Mutex::new(Some(child)) };
        p.info = p.request("initialize", json!({"protocol": PROTOCOL, "host": "osar"})).await?;
        Ok(Arc::new(p))
    }
    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).insert(id, tx);
        self.writer.send(format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})))
            .map_err(|_| Error::Internal(format!("plugin {} closed", self.manifest.name)))?;
        let v = tokio::time::timeout(std::time::Duration::from_secs(300), rx).await.map_err(|_| Error::Internal(format!("plugin {} timed out on {method}", self.manifest.name)))?
            .map_err(|_| Error::Internal("plugin closed".into()))?;
        if let Some(e) = v.get("error") { return Err(Error::Tool(e["message"].as_str().unwrap_or("plugin error").into())); }
        Ok(v["result"].clone())
    }
    /// Ask the plugin to shut down, then make sure the child process is gone.
    pub fn shutdown(&self) {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let _ = self.writer.send(format!("{}\n", json!({"jsonrpc": "2.0", "id": id, "method": "shutdown", "params": {}})));
        if let Some(mut c) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    pub fn tools(self: &Arc<Self>) -> Vec<Arc<dyn Tool>> {
        self.info["tools"].as_array().cloned().unwrap_or_default().into_iter().filter_map(|t| serde_json::from_value::<ToolSpec>(t.clone())
                .map_err(|e| eprintln!("osar: plugin {} tool {} ignored: {e}", self.manifest.name, t["name"])).ok())
            .map(|mut spec| { let remote = spec.name.clone(); spec.name = format!("plugin:{}/{}", self.manifest.name, remote); spec.source = format!("plugin:{}", self.manifest.name);
                Arc::new(PluginTool { p: self.clone(), remote, spec }) as Arc<dyn Tool> }).collect()
    }
    pub fn providers(self: &Arc<Self>) -> Vec<Arc<dyn Provider>> {
        self.info["providers"].as_array().cloned().unwrap_or_default().into_iter().map(|pv| Arc::new(PluginProvider { p: self.clone(), id: format!("plugin:{}", pv["id"].as_str().unwrap_or("p")),
            remote: pv["id"].as_str().unwrap_or("").into(), models: pv["models"].as_array().cloned().unwrap_or_default().iter().filter_map(|m| m.as_str().map(String::from)).collect() }) as Arc<dyn Provider>).collect()
    }
}

impl Drop for Plugin {
    fn drop(&mut self) { self.shutdown(); }
}

/// Plugins live as long as the process; kept here so `shutdown_all` can reach them at exit.
static PLUGINS: Mutex<Vec<Arc<Plugin>>> = Mutex::new(Vec::new());

/// Stop every loaded plugin child process (call on app exit).
pub fn shutdown_all() {
    for p in PLUGINS.lock().unwrap_or_else(|e| e.into_inner()).drain(..) { p.shutdown(); }
}

struct PluginTool { p: Arc<Plugin>, remote: String, spec: ToolSpec }
#[async_trait]
impl Tool for PluginTool {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, cx: &Ctx) -> Result<ToolResult> {
        let r = self.p.request("tools/call", json!({"name": self.remote, "args": args, "principal": cx.principal})).await?;
        Ok(serde_json::from_value(r).unwrap_or_else(|_| ToolResult::fail("plugin returned an invalid result")))
    }
}
struct PluginProvider { p: Arc<Plugin>, id: String, remote: String, models: Vec<String> }
#[async_trait]
impl Provider for PluginProvider {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "plugin" }
    async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(self.models.iter().map(|m| ModelInfo { id: m.clone(), name: m.clone() }).collect()) }
    async fn complete(&self, req: &LlmRequest, _cx: &Ctx) -> Result<LlmResponse> {
        let r = self.p.request("llm/complete", json!({"provider": self.remote, "request": req})).await?;
        serde_json::from_value(r).map_err(|e| Error::Provider(format!("plugin returned an invalid response: {e}")))
    }
}

/// Start every plugin folder under `dir` and register its tools and providers.
pub async fn load_all(dir: &Path, tools: &osar_tools::ToolGateway, llm: &osar_llm::Gateway) -> Vec<String> {
    let mut log = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return log };
    for e in rd.flatten() {
        let p = e.path();
        if !p.join("osar-plugin.json").exists() { continue; }
        match Plugin::start(&p).await {
            Ok(pl) => {
                let ts = pl.tools(); let ps = pl.providers();
                log.push(format!("{}: {} tools, {} providers", pl.manifest.name, ts.len(), ps.len()));
                for t in ts { tools.register(t); }
                for pr in ps { let id = pr.id().to_string(); llm.register(pr, osar_llm::ProviderConfig { id, kind: "plugin".into(), preset: "plugin".into(), ..Default::default() }); }
                PLUGINS.lock().unwrap_or_else(|e| e.into_inner()).push(pl);
            }
            Err(e) => log.push(format!("{}: {e}", p.display())),
        }
    }
    log
}
