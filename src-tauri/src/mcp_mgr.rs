//! ARH MCP 2.0 Manager: canonical `mcp.json` registry, live client lifecycle,
//! neural tool & Skill indexing into `arh-memory`, and 1-click import from Claude/Cursor.
use osar_runtime::Runtime;
use osar_tools::mcp::{interpolate, McpClient, McpConfigFile, McpHttpServer, McpServer, McpServerEntry, McpSkill};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const TOOLS_NS: &str = "mcp_tools";
pub const SKILLS_NS: &str = "mcp_skills";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus {
    pub name: String,
    pub transport: String,
    pub enabled: bool,
    pub connected: bool,
    pub url_or_cmd: String,
    pub tools: Vec<String>,
    pub skills: Vec<String>,
    pub error: Option<String>,
    pub auth_required: bool,
}

struct LiveServer {
    client: Option<McpClient>,
    status: ServerStatus,
    skills: Vec<McpSkill>,
}

pub struct McpManager {
    data_dir: PathBuf,
    rt: Arc<Runtime>,
    mem: Arc<arh_memory::MemoryEngine>,
    live: Mutex<HashMap<String, LiveServer>>,
}

impl McpManager {
    pub fn new(data_dir: PathBuf, rt: Arc<Runtime>, mem: Arc<arh_memory::MemoryEngine>) -> Self {
        Self { data_dir, rt, mem, live: Mutex::new(HashMap::new()) }
    }

    pub fn config_path(&self) -> PathBuf { self.data_dir.join("mcp.json") }

    pub fn load_config(&self) -> McpConfigFile {
        let p = self.config_path();
        std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save_config(&self, cfg: &McpConfigFile) -> Result<(), String> {
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
        std::fs::write(self.config_path(), text).map_err(|e| e.to_string())
    }

    /// Connect all enabled servers from `mcp.json` (best-effort; never blocks app boot on a broken server).
    pub async fn connect_all(self: &Arc<Self>) {
        let cfg = self.load_config();
        for (name, entry) in cfg.all_entries() {
            if entry.enabled {
                let _ = self.connect_one(&name, &entry).await;
            } else {
                let mut map = self.live.lock().unwrap_or_else(|e| e.into_inner());
                map.insert(name.clone(), LiveServer {
                    client: None,
                    skills: vec![],
                    status: ServerStatus {
                        name: name.clone(),
                        transport: if entry.is_http() { "mcp-2.0-http".into() } else { "stdio".into() },
                        enabled: false,
                        connected: false,
                        url_or_cmd: if entry.is_http() { entry.url.clone() } else { entry.command.clone() },
                        tools: vec![],
                        skills: vec![],
                        error: None,
                        auth_required: false,
                    },
                });
            }
        }
        self.reindex_gateway_tools().await;
    }

    pub async fn connect_one(&self, name: &str, entry: &McpServerEntry) -> Result<ServerStatus, String> {
        // Shut down any existing instance of this server first.
        if let Some(old) = self.live.lock().unwrap_or_else(|e| e.into_inner()).remove(name) {
            if let Some(c) = old.client { c.shutdown(); }
            self.rt.tools.unregister_prefix(&format!("mcp:{name}/"));
        }
        let secret_lookup = |k: &str| osar_llm::secrets::resolve(k);
        let url_or_cmd = if entry.is_http() { entry.url.clone() } else { format!("{} {}", entry.command, entry.args.join(" ")).trim().to_string() };
        let transport = if entry.is_http() { "mcp-2.0-http".to_string() } else { "stdio".to_string() };

        if !entry.enabled {
            let st = ServerStatus { name: name.into(), transport, enabled: false, connected: false, url_or_cmd, tools: vec![], skills: vec![], error: None, auth_required: false };
            self.live.lock().unwrap_or_else(|e| e.into_inner()).insert(name.into(), LiveServer { client: None, status: st.clone(), skills: vec![] });
            return Ok(st);
        }

        let client_res: Result<McpClient, osar_core::Error> = if entry.is_http() {
            let mut headers = HashMap::new();
            for (k, v) in &entry.headers { headers.insert(k.clone(), interpolate(v, &secret_lookup)); }
            let auth_key = entry.auth_id.as_deref().unwrap_or(name);
            let bearer = crate::auth::get_valid_access_token(auth_key).await;
            let url = interpolate(&entry.url, &secret_lookup);
            Ok(McpClient::Http(McpHttpServer::new(name, &url, headers, bearer)))
        } else {
            let cmd = interpolate(&entry.command, &secret_lookup);
            let args: Vec<String> = entry.args.iter().map(|a| interpolate(a, &secret_lookup)).collect();
            let env: Vec<(String, String)> = entry.env.iter().map(|(k, v)| (k.clone(), interpolate(v, &secret_lookup))).collect();
            McpServer::connect(name, &cmd, &args, &env).await.map(McpClient::Stdio)
        };

        let client = match client_res {
            Ok(c) => c,
            Err(e) => {
                let st = ServerStatus { name: name.into(), transport, enabled: true, connected: false, url_or_cmd, tools: vec![], skills: vec![], error: Some(e.to_string()), auth_required: false };
                self.live.lock().unwrap_or_else(|e| e.into_inner()).insert(name.into(), LiveServer { client: None, status: st.clone(), skills: vec![] });
                return Ok(st);
            }
        };

        match client.register_tools_with(&self.rt.tools, &entry.overrides, &entry.path_args).await {
            Ok(tools) => {
                let skills = client.skills().await;
                let skill_names: Vec<String> = skills.iter().map(|s| s.name.clone()).collect();
                // Audit SHA-256 of any loaded MCP 2.0 Skills (guards against silent third-party skill tampering).
                for sk in &skills {
                    let h = hex::encode(Sha256::digest(sk.content.as_bytes()));
                    let _ = self.rt.store.audit("mcp", "mcp.skill.loaded", &format!("{name}/{}", sk.name), &json!({"sha256": h}));
                    let idx_text = format!("MCP Skill {}/{}: {} — {}", sk.server, sk.name, sk.description, sk.content.chars().take(600).collect::<String>());
                    let _ = self.mem.add(SKILLS_NS, arh_memory::Kind::Shared, &idx_text, arh_memory::AddOpts { importance: Some(0.6), ..Default::default() }).await;
                }
                let st = ServerStatus { name: name.into(), transport, enabled: true, connected: true, url_or_cmd, tools, skills: skill_names, error: None, auth_required: false };
                self.live.lock().unwrap_or_else(|e| e.into_inner()).insert(name.into(), LiveServer { client: Some(client), status: st.clone(), skills });
                Ok(st)
            }
            Err(e) => {
                let auth_req = matches!(e, osar_core::Error::Forbidden(_));
                let st = ServerStatus { name: name.into(), transport, enabled: true, connected: false, url_or_cmd, tools: vec![], skills: vec![], error: Some(e.to_string()), auth_required: auth_req };
                self.live.lock().unwrap_or_else(|e| e.into_inner()).insert(name.into(), LiveServer { client: None, status: st.clone(), skills: vec![] });
                Ok(st)
            }
        }
    }

    pub async fn upsert_server(&self, name: String, entry: McpServerEntry) -> Result<ServerStatus, String> {
        let clean = name.trim().to_string();
        if clean.is_empty() || clean.contains(['/', '\\', ' ']) {
            return Err("Server name must be non-empty with no slashes or spaces.".into());
        }
        let mut cfg = self.load_config();
        cfg.mcp_servers.insert(clean.clone(), entry.clone());
        cfg.servers.remove(&clean);
        self.save_config(&cfg)?;
        let st = self.connect_one(&clean, &entry).await?;
        self.reindex_gateway_tools().await;
        Ok(st)
    }

    pub async fn remove_server(&self, name: &str) -> Result<(), String> {
        if let Some(old) = self.live.lock().unwrap_or_else(|e| e.into_inner()).remove(name) {
            if let Some(c) = old.client { c.shutdown(); }
        }
        self.rt.tools.unregister_prefix(&format!("mcp:{name}/"));
        let mut cfg = self.load_config();
        cfg.mcp_servers.remove(name);
        cfg.servers.remove(name);
        self.save_config(&cfg)?;
        Ok(())
    }

    pub fn list(&self) -> Vec<Value> {
        let cfg = self.load_config();
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<Value> = cfg.all_entries().into_iter().map(|(name, entry)| {
            let st = live.get(&name).map(|l| l.status.clone()).unwrap_or_else(|| ServerStatus {
                name: name.clone(),
                transport: if entry.is_http() { "mcp-2.0-http".into() } else { "stdio".into() },
                enabled: entry.enabled,
                connected: false,
                url_or_cmd: if entry.is_http() { entry.url.clone() } else { entry.command.clone() },
                tools: vec![],
                skills: vec![],
                error: None,
                auth_required: false,
            });
            json!({ "status": st, "config": entry })
        }).collect();
        out.sort_by(|a, b| a["status"]["name"].as_str().cmp(&b["status"]["name"].as_str()));
        out
    }

    /// Index all registered tools in ToolGateway into `arh-memory` (`mcp_tools` namespace) for semantic discovery.
    pub async fn reindex_gateway_tools(&self) {
        let existing: std::collections::HashSet<String> = self.mem.list(TOOLS_NS, None, 500).unwrap_or_default().into_iter().map(|n| n.text).collect();
        for spec in self.rt.tools.specs() {
            let text = format!("{} [{}]: {}", spec.name, format!("{:?}", spec.risk).to_lowercase(), spec.description);
            if !existing.contains(&text) {
                let _ = self.mem.add(TOOLS_NS, arh_memory::Kind::Shared, &text, arh_memory::AddOpts { importance: Some(0.5), ..Default::default() }).await;
            }
        }
    }

    /// Neural + FTS semantic discovery of tools and MCP 2.0 Skills (used by `tools.discover` and Code Mode).
    pub async fn discover(&self, query: &str, limit: usize) -> Value {
        let tool_hits = self.mem.search(TOOLS_NS, query, limit, false).await.unwrap_or_default();
        let skill_hits = self.mem.search(SKILLS_NS, query, 3, false).await.unwrap_or_default();
        let specs: HashMap<String, osar_core::ToolSpec> = self.rt.tools.specs().into_iter().map(|s| (s.name.clone(), s)).collect();
        let mut matched_tools = vec![];
        for h in tool_hits {
            if let Some(name) = h.node.text.split_whitespace().next() {
                if let Some(spec) = specs.get(name) {
                    matched_tools.push(json!({
                        "name": spec.name,
                        "description": spec.description,
                        "risk": format!("{:?}", spec.risk).to_lowercase(),
                        "params": spec.params,
                        "score": h.score
                    }));
                }
            }
        }
        // Fallback substring match if memory index is empty or query is exact tool name
        if matched_tools.is_empty() {
            let q = query.to_lowercase();
            for spec in specs.values() {
                if spec.name.to_lowercase().contains(&q) || spec.description.to_lowercase().contains(&q) {
                    matched_tools.push(json!({
                        "name": spec.name, "description": spec.description,
                        "risk": format!("{:?}", spec.risk).to_lowercase(), "params": spec.params, "score": 0.5
                    }));
                }
            }
            matched_tools.truncate(limit);
        }
        let skills: Vec<Value> = skill_hits.into_iter().map(|h| json!({"text": h.node.text, "score": h.score})).collect();
        json!({ "tools": matched_tools, "skills": skills })
    }

    /// 1-click import from Claude Desktop, Claude Code, and Cursor `mcp.json` files (read-only; never modifies source files).
    pub async fn import_external(&self) -> Result<Value, String> {
        let mut candidates: Vec<(&str, PathBuf)> = vec![];
        if let Some(appdata) = std::env::var_os("APPDATA") {
            candidates.push(("Claude Desktop", PathBuf::from(&appdata).join("Claude").join("claude_desktop_config.json")));
        }
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let h = PathBuf::from(home);
            candidates.push(("Claude Code", h.join(".claude.json")));
            candidates.push(("Cursor", h.join(".cursor").join("mcp.json")));
        }
        let mut cfg = self.load_config();
        let mut imported = vec![];
        let mut sources = vec![];
        for (label, path) in candidates {
            if !Path::new(&path).is_file() { continue; }
            let Ok(raw) = std::fs::read_to_string(&path) else { continue };
            let Ok(parsed) = serde_json::from_str::<McpConfigFile>(&raw) else { continue };
            let entries = parsed.all_entries();
            if entries.is_empty() { continue; }
            sources.push(label.to_string());
            for (name, mut entry) in entries {
                if !cfg.mcp_servers.contains_key(&name) {
                    entry.enabled = false; // imported disabled by default for safety until user toggles on
                    cfg.mcp_servers.insert(name.clone(), entry);
                    imported.push(name);
                }
            }
        }
        if !imported.is_empty() { self.save_config(&cfg)?; }
        Ok(json!({ "imported": imported, "sources": sources }))
    }

    pub fn shutdown_all(&self) {
        let mut map = self.live.lock().unwrap_or_else(|e| e.into_inner());
        for (_, l) in map.drain() { if let Some(c) = l.client { c.shutdown(); } }
    }
}
