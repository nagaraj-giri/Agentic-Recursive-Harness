//! `osar` — OneSpace Agent Runtime command line.
use clap::{Parser, Subcommand};
use osar_core::{Agent, JobStatus, Principal, Scope, SurfaceKind, Thread, WorkRequest};
use osar_runtime::{Config, Runtime};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "osar", version, about = "OneSpace Agent Runtime — one local runtime for agents, tools/MCP and LLMs (BYOK)")]
struct Cli {
    /// Data folder (database, job folders, plugins, config). Default: OS data dir/osar
    #[arg(long, env = "OSAR_HOME", global = true)] data_dir: Option<PathBuf>,
    /// User id for this command (telemetry + budgets are per user)
    #[arg(long, env = "OSAR_USER", default_value = "local", global = true)] user: String,
    #[command(subcommand)] cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create the data folder, token and config; show what was detected
    Init,
    /// Start the local HTTP API on 127.0.0.1
    Serve { #[arg(long, default_value_t = 7400)] port: u16 },
    /// Run one request and stream progress until it finishes
    Run { text: String, #[arg(long)] agent: Option<String>, #[arg(long)] dry_run: bool, #[arg(long)] project: Option<String> },
    /// Manage LLM providers (BYOK)
    Providers { #[command(subcommand)] cmd: ProvCmd },
    /// Manage agents
    Agents { #[command(subcommand)] cmd: AgentCmd },
    /// List jobs, or show one
    Jobs { id: Option<String>, #[arg(long)] status: Option<String> },
    /// Pending approvals; approve or deny one
    Approvals { #[arg(long)] approve: Option<String>, #[arg(long)] deny: Option<String> },
    /// Recent spans (agent / LLM / tool / MCP)
    Traces { #[arg(long)] agent: Option<String>, #[arg(long)] job: Option<String>, #[arg(long)] kind: Option<String>, #[arg(long, default_value_t = 30)] limit: u32 },
    /// Usage and cost (AED) by agent | user | provider | model | tool | day
    Usage { #[arg(long, default_value = "agent")] group: String, #[arg(long, default_value_t = 30)] days: i64 },
    /// Check the setup
    Doctor,
    /// Serve OSAR tools as an MCP server on stdio (for Claude Code, Cursor, …)
    McpServe { #[arg(long)] agent: Option<String> },
}
#[derive(Subcommand)]
enum ProvCmd {
    List,
    Presets,
    /// Add a provider. The key goes to the OS keychain (or pass --key-env NAME to read it from an env var).
    Add { id: String, #[arg(long)] preset: Option<String>, #[arg(long)] kind: Option<String>, #[arg(long)] base_url: Option<String>, #[arg(long)] model: Option<String>,
        #[arg(long)] key: Option<String>, #[arg(long)] key_env: Option<String>, #[arg(long)] budget_aed: Option<f64>, #[arg(long)] default: bool },
    Test { id: String },
    Remove { id: String },
    Default { id: String },
}
#[derive(Subcommand)]
enum AgentCmd {
    List,
    Add { #[arg(long)] name: String, #[arg(long, default_value = "builder")] role: String, #[arg(long, default_value = "")] skills: String,
        #[arg(long, default_value = "")] provider: String, #[arg(long, default_value = "")] model: String, #[arg(long, default_value = "")] instructions: String,
        #[arg(long)] project: Option<String>, #[arg(long, default_value = "")] tools: String, #[arg(long)] budget_aed: Option<f64> },
    Remove { id: String },
}

#[derive(Deserialize, Default)]
struct FileConfig {
    #[serde(default)] otlp_endpoint: Option<String>,
    #[serde(default)] memory: Option<String>,
    #[serde(default)] cognee: Option<CogneeCfg>,
    #[serde(default)] mcp_servers: HashMap<String, McpCfg>,
}
#[derive(Deserialize)] struct CogneeCfg { url: String, #[serde(default)] api_key: String, #[serde(default = "ds")] dataset: String }
fn ds() -> String { "osar".into() }
#[derive(Deserialize)] struct McpCfg { command: String, #[serde(default)] args: Vec<String>, #[serde(default)] env: HashMap<String, String> }

fn home(c: &Cli) -> PathBuf { c.data_dir.clone().unwrap_or_else(|| Config::default().data_dir) }
fn read_cfg(dir: &std::path::Path) -> FileConfig { std::fs::read_to_string(dir.join("config.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }

async fn boot(dir: &std::path::Path, background: bool) -> Arc<Runtime> {
    let fc = read_cfg(dir);
    let mut cfg = Config { data_dir: dir.to_path_buf(), background, ..Default::default() };
    if fc.otlp_endpoint.is_some() { cfg.otlp_endpoint = fc.otlp_endpoint.clone(); }
    let mut b = Runtime::builder().config(cfg);
    if fc.memory.as_deref() == Some("cognee") { if let Some(c) = &fc.cognee { b = b.memory(Arc::new(osar_memory::Cognee::new(&c.url, &c.api_key, &c.dataset))); } }
    let rt = match b.build().await { Ok(r) => r, Err(e) => { eprintln!("osar: {e}"); std::process::exit(1) } };
    for line in osar_plugin::load_all(&dir.join("plugins"), &rt.tools, &rt.llm).await { eprintln!("plugin {line}"); }
    for (name, m) in fc.mcp_servers {
        let env: Vec<(String, String)> = m.env.into_iter().collect();
        match osar_tools::mcp::McpServer::connect(&name, &m.command, &m.args, &env).await {
            Ok(s) => match s.register_tools(&rt.tools).await { Ok(t) => eprintln!("mcp {name}: {} tools", t.len()), Err(e) => eprintln!("mcp {name}: {e}") },
            Err(e) => eprintln!("mcp {name}: {e}"),
        }
    }
    rt
}

fn token(dir: &std::path::Path) -> String {
    let p = dir.join("token");
    if let Ok(t) = std::fs::read_to_string(&p) { if !t.trim().is_empty() { return t.trim().to_string(); } }
    let t = osar_server::new_token(); let _ = std::fs::create_dir_all(dir); let _ = std::fs::write(&p, &t); t
}
fn table(rows: &[Vec<String>]) {
    if rows.is_empty() { return; }
    let n = rows[0].len(); let w: Vec<usize> = (0..n).map(|i| rows.iter().map(|r| r.get(i).map(|c| c.chars().count()).unwrap_or(0)).max().unwrap_or(0).min(60)).collect();
    for r in rows { println!("{}", r.iter().enumerate().map(|(i, c)| { let c: String = c.chars().take(60).collect(); format!("{c:<w$}", w = w[i]) }).collect::<Vec<_>>().join("  ").trim_end()); }
}
fn s(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => "".into(), x => x.to_string() } }

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let dir = home(&cli);
    let me = Principal { user_id: cli.user.clone(), surface: SurfaceKind::Api, ..Default::default() };
    match &cli.cmd {
        Cmd::Init => {
            std::fs::create_dir_all(dir.join("plugins")).ok();
            if !dir.join("config.json").exists() {
                let _ = std::fs::write(dir.join("config.json"), serde_json::to_string_pretty(&json!({"otlp_endpoint": null, "memory": "local",
                    "cognee": {"url": "http://127.0.0.1:8011", "api_key": "", "dataset": "osar"}, "mcp_servers": {}})).unwrap());
            }
            let t = token(&dir);
            let rt = boot(&dir, false).await;
            println!("OSAR ready in {}", dir.display());
            println!("API token: {} (file: {})", &t[..8], dir.join("token").display());
            let p = rt.llm.list();
            if p.is_empty() { println!("No AI provider yet. Add one: osar providers add openai --preset openai --key sk-…   (or install Claude Code / Ollama)"); }
            else { println!("Providers: {}", p.iter().map(|c| c.id.as_str()).collect::<Vec<_>>().join(", ")); }
            println!("Agents: {}", rt.store.all_agents().unwrap_or_default().iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(", "));
        }
        Cmd::Serve { port } => {
            let t = token(&dir);
            let rt = boot(&dir, true).await;
            println!("OSAR API on http://127.0.0.1:{port}  (token in {})", dir.join("token").display());
            if let Err(e) = osar_server::serve(rt, *port, t).await { eprintln!("osar: {e}"); std::process::exit(1); }
        }
        Cmd::Run { text, agent, dry_run, project } => {
            let rt = boot(&dir, true).await;
            let mut p = me.clone(); p.project_id = project.clone();
            let agent_id = match agent { Some(n) => match rt.store.all_agents().unwrap_or_default().into_iter().find(|a| a.name.eq_ignore_ascii_case(n) || &a.id == n) {
                Some(a) => Some(a.id), None => { eprintln!("no agent named {n}"); std::process::exit(2) } }, None => None };
            let mut ev = rt.subscribe();
            let job = match rt.submit(WorkRequest { text: text.clone(), principal: p, origin: Thread { kind: SurfaceKind::Api, id: "cli".into(), parent: None }, agent: agent_id, dry_run: *dry_run, ..Default::default() }).await {
                Ok(j) => j, Err(e) => { eprintln!("osar: {e}"); std::process::exit(1) } };
            eprintln!("job {}", job.id);
            loop {
                tokio::select! {
                    Ok(e) = ev.recv() => if e.job_id.as_deref() == Some(job.id.as_str()) {
                        match e.kind.as_str() {
                            "message" => println!("\n{}\n", e.data["text"].as_str().unwrap_or("")),
                            "agent.step" => eprintln!("  · {} {}", e.data["action"].as_str().unwrap_or(""), e.data["tool"].as_str().unwrap_or("")),
                            "phase.started" => eprintln!("▶ {}", e.data["name"].as_str().unwrap_or("")),
                            "qa.failed" => eprintln!("✗ QA failed: {}", e.data["issues"]),
                            k => eprintln!("[{k}]"),
                        }
                    },
                    _ = tokio::time::sleep(std::time::Duration::from_millis(300)) => {}
                }
                let j = rt.store.job(&job.id).unwrap();
                match j.status {
                    JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled | JobStatus::Review => { rt.tel.flush().await; eprintln!("status: {} · files: {}", j.status.as_str(), rt.workdir(&job.id).display()); break; }
                    JobStatus::WaitingUser => {
                        rt.tel.flush().await;
                        let w = j.waiting_for.unwrap_or_default();
                        if let Some(a) = w.strip_prefix("approval:") { eprintln!("waiting for approval: osar approvals --approve {a}  (then: osar jobs {})", job.id); }
                        else { eprintln!("waiting for your answer — reply over the API: POST /v1/jobs/{}/reply", job.id); }
                        break;
                    }
                    _ => {}
                }
            }
        }
        Cmd::Providers { cmd } => {
            let rt = boot(&dir, false).await;
            match cmd {
                ProvCmd::List => { let d = rt.llm.default_provider().unwrap_or_default();
                    let mut rows = vec![vec!["ID".into(), "KIND".into(), "MODEL".into(), "KEY".into(), "BUDGET AED/MO".into(), "".into()]];
                    for p in rt.llm.list() { rows.push(vec![p.id.clone(), p.kind, p.default_model, if p.has_key { "keychain".into() } else { "-".into() }, p.monthly_budget_aed.map(|b| format!("{b:.0}")).unwrap_or("-".into()), if p.id == d { "default".into() } else { "".into() }]); }
                    table(&rows); }
                ProvCmd::Presets => println!("{}", serde_json::to_string_pretty(&osar_llm::presets_json()).unwrap()),
                ProvCmd::Add { id, preset, kind, base_url, model, key, key_env, budget_aed, default } => {
                    let k = key.clone().or_else(|| key_env.as_ref().and_then(|n| std::env::var(n).ok()));
                    let cfg = osar_llm::ProviderConfig { id: id.clone(), preset: preset.clone().unwrap_or_else(|| id.clone()), kind: kind.clone().unwrap_or_default(),
                        base_url: base_url.clone().unwrap_or_default(), default_model: model.clone().unwrap_or_default(), monthly_budget_aed: *budget_aed, ..Default::default() };
                    match rt.llm.add_provider(cfg, k.as_deref()) { Ok(()) => { if *default { let _ = rt.store.set_setting("default_provider", id); } println!("added {id}"); } Err(e) => { eprintln!("osar: {e}"); std::process::exit(1) } }
                }
                ProvCmd::Test { id } => { let cx = osar_core::Ctx { principal: me.clone(), trace_id: "0".repeat(32), ..Default::default() };
                    match rt.llm.test(id, &cx).await { Ok((r, s)) => println!("ok in {s:.1}s: {r}"), Err(e) => { eprintln!("failed: {e}"); std::process::exit(1) } } rt.tel.flush().await; }
                ProvCmd::Remove { id } => { rt.llm.remove_provider(id).map_err(|e| eprintln!("{e}")).ok(); println!("removed {id}"); }
                ProvCmd::Default { id } => { rt.store.set_setting("default_provider", id).ok(); println!("default provider: {id}"); }
            }
        }
        Cmd::Agents { cmd } => {
            let rt = boot(&dir, false).await;
            match cmd {
                AgentCmd::List => { let mut rows = vec![vec!["ID".into(), "NAME".into(), "ROLE".into(), "SCOPE".into(), "PROVIDER".into(), "SKILLS".into()]];
                    for a in rt.store.all_agents().unwrap_or_default() { rows.push(vec![a.id, a.name, a.role, if a.scope == Scope::Project { format!("project {}", a.project_id.unwrap_or_default()) } else { "global".into() },
                        if a.provider.is_empty() { "(default)".into() } else { a.provider }, a.skills.join(",")]); }
                    table(&rows); }
                AgentCmd::Add { name, role, skills, provider, model, instructions, project, tools, budget_aed } => {
                    let split = |s: &str| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
                    let mut a = Agent { id: osar_core::new_id("agt"), name: name.clone(), role: role.clone(), skills: split(skills), provider: provider.clone(), model: model.clone(),
                        instructions: instructions.clone(), tools: split(tools), enabled: true, ..Default::default() };
                    if let Some(p) = project { a.scope = Scope::Project; a.project_id = Some(p.clone()); }
                    a.limits.daily_budget_aed = *budget_aed;
                    match rt.store.save_agent(&a) { Ok(()) => println!("added {} ({})", a.name, a.id), Err(e) => { eprintln!("osar: {e}"); std::process::exit(1) } }
                }
                AgentCmd::Remove { id } => { rt.store.delete_agent(id).ok(); println!("removed {id}"); }
            }
        }
        Cmd::Jobs { id, status } => {
            let rt = boot(&dir, false).await;
            if let Some(id) = id { println!("{}", serde_json::to_string_pretty(&rt.job_view(id).unwrap_or_else(|e| json!({"error": e.to_string()}))).unwrap()); return; }
            let mut rows = vec![vec!["ID".into(), "STATUS".into(), "PHASE".into(), "TITLE".into()]];
            for j in rt.store.jobs(status.as_deref(), 30).unwrap_or_default() { rows.push(vec![j.id.clone(), j.status.as_str().into(), format!("{}/{}", j.current_phase.min(j.plan.phases.len()), j.plan.phases.len()), j.title]); }
            table(&rows);
        }
        Cmd::Approvals { approve, deny } => {
            let rt = boot(&dir, true).await;
            if let Some(id) = approve.as_ref().or(deny.as_ref()) {
                match rt.decide(id, approve.is_some(), &me).await { Ok(a) => println!("{} {}", if approve.is_some() { "approved" } else { "denied" }, s(&a["tool"])), Err(e) => { eprintln!("osar: {e}"); std::process::exit(1) } }
                if let Ok(a) = rt.store.approval(id) { if let Some(j) = a["job_id"].as_str() {
                    for _ in 0..600 { let st = rt.store.job(j).map(|j| j.status).unwrap_or(JobStatus::Failed); if st != JobStatus::Running { eprintln!("job {j}: {}", st.as_str()); break; } tokio::time::sleep(std::time::Duration::from_millis(500)).await; }
                } }
                rt.tel.flush().await; return;
            }
            let mut rows = vec![vec!["ID".into(), "AGENT".into(), "TOOL".into(), "RISK".into(), "REASON".into()]];
            for a in rt.store.approvals("pending").unwrap_or_default() { rows.push(vec![s(&a["id"]), s(&a["agent_id"]), s(&a["tool"]), s(&a["risk"]), s(&a["reason"])]); }
            table(&rows);
        }
        Cmd::Traces { agent, job, kind, limit } => {
            let rt = boot(&dir, false).await;
            let mut rows = vec![vec!["TRACE".into(), "SPAN".into(), "AGENT".into(), "MS".into(), "STATUS".into()]];
            for t in rt.store.traces(agent.as_deref(), None, job.as_deref(), kind.as_deref(), *limit).unwrap_or_default() {
                let ms = (t["end_ns"].as_i64().unwrap_or(0) - t["start_ns"].as_i64().unwrap_or(0)) / 1_000_000;
                rows.push(vec![s(&t["trace_id"]).chars().take(12).collect(), s(&t["name"]), s(&t["agent_id"]), ms.to_string(), s(&t["status"])]);
            }
            table(&rows);
        }
        Cmd::Usage { group, days } => {
            let rt = boot(&dir, false).await;
            let mut rows = vec![vec![group.to_uppercase(), "GATEWAY".into(), "CALLS".into(), "IN TOK".into(), "OUT TOK".into(), "COST AED".into(), "AVG MS".into(), "ERRORS".into()]];
            for r in rt.store.usage_by(group, osar_core::now_ms() - days * 86_400_000, i64::MAX).unwrap_or_default() {
                rows.push(vec![s(&r["key"]), s(&r["gateway"]), s(&r["calls"]), s(&r["input_tokens"]), s(&r["output_tokens"]), format!("{:.4}", r["cost_aed"].as_f64().unwrap_or(0.0)), s(&r["avg_ms"]), s(&r["errors"])]);
            }
            table(&rows);
        }
        Cmd::Doctor => {
            let rt = boot(&dir, false).await;
            let ok = |b: bool| if b { "ok  " } else { "MISS" };
            println!("{} data folder {}", ok(dir.exists()), dir.display());
            let p = rt.llm.list();
            println!("{} providers: {}", ok(!p.is_empty()), if p.is_empty() { "none — osar providers add …".into() } else { p.iter().map(|c| c.id.clone()).collect::<Vec<_>>().join(", ") });
            println!("{} default provider: {}", ok(rt.llm.default_provider().is_some()), rt.llm.default_provider().unwrap_or_default());
            let (chain, n) = rt.store.verify_audit().unwrap_or((false, 0));
            println!("{} audit chain ({n} entries)", ok(chain));
            println!("{} tools: {}", ok(true), rt.tools.specs().len());
            let fc = read_cfg(&dir);
            if fc.memory.as_deref() == Some("cognee") { if let Some(c) = &fc.cognee { let on = osar_memory::Cognee::new(&c.url, &c.api_key, &c.dataset).online().await; println!("{} cognee at {}", ok(on), c.url); } }
            else { println!("ok   memory: local (SQLite full-text)"); }
            println!("{} telemetry export: {}", ok(true), rt.cfg.otlp_endpoint.clone().unwrap_or("local only (set otlp_endpoint in config.json)".into()));
        }
        Cmd::McpServe { agent } => {
            let rt = boot(&dir, false).await;
            let a = agent.as_ref().and_then(|n| rt.store.all_agents().ok()?.into_iter().find(|a| a.name.eq_ignore_ascii_case(n))).or_else(|| rt.orchestrator().ok()).unwrap_or_default();
            if let Err(e) = osar_tools::mcp::serve_stdio(rt.tools.clone(), a, &cli.user).await { eprintln!("osar: {e}"); }
            rt.tel.flush().await;
        }
    }
}
