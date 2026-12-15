//! `arh` — Agentic Recursive Harness terminal CLI.
//!
//! Run ARH directly in your terminal (Claude Code / OpenCode / FreeHand style) on OSAR Runtime:
//! - `arh` / `arh chat`  — interactive coding & knowledge-work REPL in your current directory
//! - `arh run "<task>"`  — one-shot autonomous execution with FreeHand mode, Code Mode & parallel reads
//! - `arh bench`         — run the 5-pillar reproducible ARH vs. Baseline ablation benchmark suite
//! - `arh skills`        — inspect RRSI-governed SkillOpt skills and Harness² workspace probes
//! - `arh eval`          — run deterministic / LLM-as-judge eval suites or capture production jobs
//! - `arh replay`        — DREAM-RSI zero-cost offline replay worlds & Pareto policy evaluation
//! - `arh memory`        — query or add to ARH's local temporal knowledge graph
//! - `arh providers`     — inspect configured BYOK / Ollama / CLI providers
//! - `arh approvals`     — review and approve/deny pending policy-gated actions
//! - `arh tasks`         — manage dependency-aware workspace tasks (`.arh/tasks.json`)
//! - `arh skin`          — list, switch, or pin ARH terminal color skins & Calm Mode
//! - `arh serve`         — run headless HTTP + SSE server (`arh attach <url>` to connect)
//! - `arh optimize`      — closed-loop RRSI + SkillOpt self-improvement over recent jobs
//! - `arh doctor`        — verify runtime, providers, tools, skills, probes, memory & sandbox
mod provider_wizard;
mod render;
mod serve;
mod theme;
mod tui;

use arh::arh_harness::{
    detect_open_world_probes, run_optimization_cycle, Harness, HarnessMode,
    LoopConfig, NoopToolHook, TaskGraph, TaskItem, TaskStatus,
};
use clap::{Parser, Subcommand, ValueEnum};
use arh::osar_core::{Agent, Ctx, LlmRequest, Message, Principal};
use serde_json::Value;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ModeArg {
    Auto,
    Freehand,
    Structured,
}

impl From<ModeArg> for HarnessMode {
    fn from(m: ModeArg) -> Self {
        match m {
            ModeArg::Auto => HarnessMode::Auto,
            ModeArg::Freehand => HarnessMode::FreeHand,
            ModeArg::Structured => HarnessMode::Structured,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "arh",
    version,
    about = "Agentic Recursive Harness (ARH) — FreeHand + RRSI + SkillOpt + Code Mode terminal CLI on OSAR Runtime"
)]
struct Cli {
    /// Data directory for durable state, memory graph, skills, and replay worlds (default: OS data dir/arh)
    #[arg(long, env = "ARH_HOME", global = true)]
    data_dir: Option<PathBuf>,

    /// Run with in-memory state only: nothing is kept after exit (default: state persists automatically)
    #[arg(long, global = true)]
    no_persist: bool,

    /// Deprecated no-op: persistence is on by default. Kept so older commands keep working.
    #[arg(long, global = true, hide = true)]
    persist: bool,

    /// Working directory for file, shell, and Code Mode operations (default: current directory)
    #[arg(long, short = 'C', global = true)]
    workdir: Option<PathBuf>,

    /// User id recorded in telemetry and audit logs
    #[arg(long, env = "ARH_USER", default_value = "local", global = true)]
    user: String,

    /// Override LLM provider id (e.g. openai, anthropic, gemini, deepseek, ollama, cli:claude-code)
    #[arg(long, global = true)]
    provider: Option<String>,

    /// Override model name
    #[arg(long, global = true)]
    model: Option<String>,

    /// Prompt scaffolding mode: auto (FreeHand for frontier, Structured for local/small), freehand, structured
    #[arg(long, value_enum, default_value_t = ModeArg::Auto, global = true)]
    mode: ModeArg,

    /// Use plain line-by-line REPL instead of the full-screen interactive terminal UI
    #[arg(long, global = true)]
    plain: bool,

    /// Workspace command execution backend: `host` (default), `docker`, or `opensandbox`
    #[arg(long, env = "ARH_SANDBOX", global = true)]
    sandbox: Option<String>,

    /// Container image when `--sandbox docker|opensandbox` is active (default: `python:3.12-slim`)
    #[arg(long, env = "ARH_SANDBOX_IMAGE", global = true)]
    sandbox_image: Option<String>,

    /// Docker container network mode (`bridge`, `none`, `host`)
    #[arg(long, env = "ARH_SANDBOX_NETWORK", global = true)]
    sandbox_network: Option<String>,

    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Interactive terminal session (default when running `arh` with no subcommand)
    Chat,
    /// Run a single prompt autonomously and exit
    Run {
        /// Task or question for ARH (optional when `--prompt-file` is given)
        text: Option<String>,
        /// Read prompt instruction from a file (safe for multi-line SWE-bench / Harbor tasks)
        #[arg(long, short = 'f')]
        prompt_file: Option<PathBuf>,
        /// Write structured `ArhRunReport` JSON telemetry (used by Harbor `populate_context_post_run` & CI)
        #[arg(long, env = "ARH_RUN_REPORT")]
        report: Option<PathBuf>,
        /// Auto-approve external/risky commands for unattended container/CI runs (`.arh/settings.json` `deny` rules still apply)
        #[arg(long, alias = "yes")]
        auto_approve: bool,
        /// Suppress SkillStore injection for baseline A/B benchmark runs
        #[arg(long)]
        no_skills: bool,
    },
    /// Run ARH's benchmark suites (`ablation`, `real` Terminal/SWE-bench runner, or `ab` paired A/B evaluator)
    Bench {
        /// Suite to run: `ablation` (default, 5-pillar offline suite), `real` (isolated coding tasks), or `ab` (paired A/B evaluation)
        #[arg(long, default_value = "ablation")]
        suite: String,
        /// Optional JSON/JSONL dataset file (ARH, Terminal-Bench, or SWE-bench format) for `--suite real|ab`
        #[arg(long)]
        file: Option<PathBuf>,
        /// Optional path to write full JSON benchmark report
        #[arg(long)]
        out: Option<PathBuf>,
        /// Paired A/B axis (`mode`, `memory`, `skills`, `tools`); implies A/B evaluation when set
        #[arg(long)]
        ab: Option<String>,
        /// Number of attempts per task (`pass@k`, default 1)
        #[arg(long, default_value_t = 1)]
        attempts: usize,
    },
    /// Inspect RRSI-governed skills and Harness² open-world verification probes
    Skills {
        #[command(subcommand)]
        cmd: SkillCmd,
    },
    /// Run deterministic / LLM-as-judge evaluation suites
    Eval {
        #[command(subcommand)]
        cmd: EvalCmd,
    },
    /// DREAM-RSI offline replay worlds & zero-cost policy evaluation
    Replay {
        #[command(subcommand)]
        cmd: ReplayCmd,
    },
    /// Inspect or update ARH's local temporal knowledge graph
    Memory {
        #[command(subcommand)]
        cmd: MemCmd,
    },
    /// Manage learned lessons: weighted signals, confidence lifecycle, promotion to memory
    Learn {
        #[command(subcommand)]
        cmd: LearnCmd,
    },
    /// Inspect configured providers, browse 75+ model catalog, or set up BYOK/local providers
    Providers {
        #[command(subcommand)]
        cmd: Option<ProviderCmd>,
    },
    /// Run headless ARH HTTP + SSE daemon (connect from any terminal via `arh attach <url>`)
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 4096)]
        port: u16,
        #[arg(long, env = "ARH_SERVER_TOKEN")]
        token: Option<String>,
    },
    /// Attach a lightweight terminal client to a running `arh serve` instance
    Attach {
        /// Base URL of `arh serve` (e.g. http://127.0.0.1:4096)
        url: String,
        #[arg(long, env = "ARH_SERVER_TOKEN")]
        token: Option<String>,
    },
    /// Run a closed-loop RRSI + SkillOpt self-improvement cycle over recent jobs (kept across runs by default)
    Optimize {
        /// Preview candidate patch & RRSI critic score without modifying SkillStore
        #[arg(long)]
        dry_run: bool,
    },
    /// List, approve, or deny pending policy-gated actions
    Approvals {
        #[arg(long)]
        approve: Option<String>,
        #[arg(long)]
        deny: Option<String>,
    },
    /// Manage dependency-aware workspace tasks in `.arh/tasks.json`
    Tasks {
        #[command(subcommand)]
        cmd: TaskCmd,
    },
    /// List, activate, or project-pin terminal skins & Calm Mode
    Skin {
        /// Optional skin name to activate (omit to list all available skins)
        name: Option<String>,
        /// Pin the selected skin to `<workdir>/.arh/theme.json`
        #[arg(long)]
        pin: bool,
        /// Enable or disable Calm Mode (`--calm true|false`)
        #[arg(long)]
        calm: Option<bool>,
    },
    /// Diagnose OSAR runtime, providers, tools, skills, probes, memory, and audit chain
    Doctor,
}

#[derive(Subcommand)]
enum ProviderCmd {
    /// List active/detected providers
    List,
    /// List the live models a connected provider offers (same list as `/models` in the TUI)
    Models {
        provider: String,
    },
    /// Select and persist the active provider (and optional model) used across ARH sessions
    Use {
        provider: String,
        model: Option<String>,
    },
    /// Browse all 27 cloud & local presets and 75+ curated models with context & pricing
    Catalog {
        /// Optional preset filter (e.g. ollama, ollama-cloud, anthropic, openai, deepseek)
        preset: Option<String>,
    },
    /// Register a cloud BYOK or local provider (`ollama`, `ollama-cloud`, `lmstudio`, `llamacpp`, `vllm`, `jan`, `anthropic`, ...)
    Setup {
        preset: String,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
    },
}

#[derive(Subcommand)]
enum TaskCmd {
    /// List all tasks in `.arh/tasks.json`
    List,
    /// Show the next unblocked highest-priority task
    Next,
    /// Add a new task to `.arh/tasks.json`
    Add {
        title: String,
        #[arg(long, default_value_t = 2)]
        priority: u8,
        #[arg(long, value_delimiter = ',')]
        depends_on: Vec<String>,
    },
    /// Mark a task ID as done
    Done { id: String },
    /// Clear all tasks in `.arh/tasks.json`
    Reset,
}

#[derive(Subcommand)]
enum SkillCmd {
    /// List all skills in the local RRSI SkillStore
    List,
    /// Show the full body and metadata of one skill
    Show { id: String },
    /// Show Harness² open-world verification probes detected in the workspace
    Probes,
}

#[derive(Subcommand)]
enum EvalCmd {
    /// Execute a JSON EvalSuite file against ARH
    Run {
        file: PathBuf,
        #[arg(long, default_value_t = 60)]
        timeout_secs: u64,
    },
    /// Capture a historical job from the runtime store as a reusable EvalCase JSON
    Capture {
        job_id: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ReplayCmd {
    /// Export a historical job from the runtime store into a frozen DREAM-RSI ReplayWorld JSON
    Export {
        job_id: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Evaluate the default HarnessPolicy across all saved ReplayWorlds (beta Pareto sweep)
    Eval {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum LearnCmd {
    /// Add a candidate lesson (must be an actionable reusable rule)
    Add {
        text: String,
        #[arg(long, default_value = "implicit")]
        source: String,
    },
    /// List lessons with status, confidence and evidence
    List,
    /// Explicitly confirm a lesson (strong positive signal)
    Confirm { id: String },
    /// Explicitly reject a lesson (strong negative signal)
    Reject { id: String },
    /// Apply a signal: confirm|reject|success|failure|reuse
    Signal { id: String, kind: String },
    /// Promote active lessons into long-term memory
    Promote,
}

#[derive(Subcommand)]
enum MemCmd {
    /// Add a fact, preference, or episode to local memory
    Add {
        text: String,
        #[arg(long, default_value = "fact")]
        kind: String,
        #[arg(long, default_value = "local")]
        ns: String,
    },
    /// Hybrid semantic + keyword search over local memory
    Search {
        query: String,
        #[arg(long, default_value = "local")]
        ns: String,
        #[arg(long, default_value_t = 8)]
        limit: usize,
    },
    /// Print the compiled always-on user profile
    Profile {
        #[arg(long, default_value = "local")]
        ns: String,
    },
    /// Inspect one memory: status, provenance, confidence, evidence, scope
    Show { id: String },
    /// Confirm a memory as correct (raises confidence, marks confirmed)
    Confirm { id: String },
    /// Dispute a memory (halves confidence, marks disputed, keeps evidence)
    Dispute { id: String },
    /// Replace a memory with corrected text; the old record is superseded, history kept
    Correct {
        id: String,
        text: String,
        #[arg(long, default_value = "local")]
        ns: String,
    },
    /// List memories with optional kind/status/scope filters
    List {
        #[arg(long, default_value = "local")]
        ns: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Review proposed duplicate merges and entity links (nothing changes until you accept)
    Links {
        #[arg(long, default_value = "local")]
        ns: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Accept proposals by number (e.g. --accept 1,3) or `all`
        #[arg(long)]
        accept: Option<String>,
        /// Reject proposals by number; rejected ones are not proposed again
        #[arg(long)]
        reject: Option<String>,
    },
    /// Does memory help? Success rate of task runs with vs without recalled memory
    Impact {
        #[arg(long)]
        json: bool,
    },
}

/// Parse `1,3` / `all` into 0-based indices below `n`.
fn pick_indices(spec: &str, n: usize) -> Vec<usize> {
    if spec.trim().eq_ignore_ascii_case("all") {
        return (0..n).collect();
    }
    let mut v: Vec<usize> = spec
        .split(',')
        .filter_map(|s| s.trim().parse::<usize>().ok())
        .filter(|i| *i >= 1 && *i <= n)
        .map(|i| i - 1)
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn rejected_links_path(h: &Harness) -> PathBuf {
    h.data_dir.join("memory_rejected_links.json")
}

fn load_rejected_links(h: &Harness) -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(rejected_links_path(h))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("arh")
}

fn resolve_agent(cli: &Cli, h: &Harness) -> (Agent, bool) {
    let provider = cli
        .provider
        .clone()
        .or_else(|| h.rt.store.setting("selected_provider").filter(|id| h.rt.llm.has(id)))
        .unwrap_or_default();
    let model = cli
        .model
        .clone()
        .or_else(|| {
            if cli.provider.is_none() {
                h.rt.store.setting("selected_model")
            } else {
                None
            }
        })
        .unwrap_or_default();
    let agent = Agent {
        id: "arh-cli".into(),
        name: "ARH".into(),
        provider,
        model,
        tools: vec!["*".into()],
        ..Default::default()
    };
    let native = h.rt.llm.agent_caps(&agent).native_tools;
    (agent, native)
}

fn print_think(msg: String, kind: &str) {
    match kind {
        "tool" => {
            if let Ok(v) = serde_json::from_str::<Value>(&msg) {
                let label = v["label"].as_str().unwrap_or(&msg);
                eprintln!("  ▸ {label}");
            }
        }
        "tool_done" => {
            if let Ok(v) = serde_json::from_str::<Value>(&msg) {
                let name = v["name"].as_str().unwrap_or("");
                let st = v["status"].as_str().unwrap_or("done");
                if st != "done" {
                    eprintln!("    ↳ {name}: {st}");
                }
            }
        }
        _ => {}
    }
}

async fn run_repl(cli: &Cli, h: &Harness, workdir: PathBuf) {
    let (agent, native) = resolve_agent(cli, h);
    let mut mode: HarnessMode = cli.mode.into();
    let resolved = mode.resolve(&agent.provider, &agent.model);
    println!(
        "ARH v{} (OSAR Runtime) · provider={} · mode={:?} · workdir={}",
        env!("CARGO_PKG_VERSION"),
        if agent.provider.is_empty() {
            "none (run `arh doctor`)"
        } else {
            &agent.provider
        },
        resolved,
        workdir.display()
    );
    println!("Commands: /mode auto|freehand|structured, /skills, /probes, /approvals, /clear, /exit\n");

    let mut sys = h.build_system_prompt("", &agent, Some(&workdir), mode);
    let mut history: Vec<Message> = vec![Message::system(sys.clone())];
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    loop {
        print!("arh> ");
        let _ = stdout.flush();
        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                eprintln!("read error: {e}");
                break;
            }
        }
        let input = line.trim();
        if input.is_empty() {
            continue;
        }
        if let Some(m) = input.strip_prefix("/mode ") {
            mode = match m.trim().to_lowercase().as_str() {
                "freehand" => HarnessMode::FreeHand,
                "structured" => HarnessMode::Structured,
                _ => HarnessMode::Auto,
            };
            sys = h.build_system_prompt("", &agent, Some(&workdir), mode);
            if let Some(first) = history.first_mut() {
                *first = Message::system(sys.clone());
            }
            println!("(mode set to {:?} -> resolved {:?})", mode, mode.resolve(&agent.provider, &agent.model));
            continue;
        }
        match input {
            "/exit" | "/quit" => break,
            "/clear" => {
                history = vec![Message::system(sys.clone())];
                println!("(conversation cleared)");
                continue;
            }
            "/skills" => {
                for sk in h.skills.list() {
                    println!("  {} (v{}, ~{} tok) — {}", sk.id, sk.version, sk.token_estimate(), sk.name);
                }
                continue;
            }
            "/probes" => {
                let probes = detect_open_world_probes(&workdir);
                if probes.is_empty() {
                    println!("No project probes detected in {}.", workdir.display());
                } else {
                    for (name, cmd) in probes {
                        println!("  {name}: `{cmd}`");
                    }
                }
                continue;
            }
            "/approvals" => {
                match h.rt.store.approvals("pending") {
                    Ok(list) if list.is_empty() => println!("No pending approvals."),
                    Ok(list) => {
                        for a in list {
                            println!(
                                "  {} · {} ({})",
                                a["id"].as_str().unwrap_or(""),
                                a["tool"].as_str().unwrap_or(""),
                                a["reason"].as_str().unwrap_or("")
                            );
                        }
                    }
                    Err(e) => eprintln!("error: {e}"),
                }
                continue;
            }
            _ => {}
        }

        // Refresh active system prompt with task-matched RRSI skills
        let task_sys = h.build_system_prompt(input, &agent, Some(&workdir), mode);
        if let Some(first) = history.first_mut() {
            *first = Message::system(task_sys);
        }
        history.push(Message::user(input));

        let req = LlmRequest {
            messages: history.clone(),
            cache_system: true,
            max_tokens: None,
            timeout_secs: Some(900),
            ..Default::default()
        };
        let cx = Ctx {
            principal: Principal::user(&cli.user),
            workdir: Some(workdir.clone()),
            ..Default::default()
        };
        let cfg = LoopConfig {
            tools: h.tools_for_message(&agent, mode, input, &history),
            granted_patterns: vec!["*".into()],
            native_tools: native,
            ..Default::default()
        };

        match h.run_with_memory(
            input,
            &agent,
            &cx,
            req,
            cfg,
            &NoopToolHook,
            &print_think,
            &|chunk| {
                print!("{chunk}");
                let _ = io::stdout().flush();
            },
        )
        .await
        {
            Ok(res) => {
                let cost = res
                    .cost_usd
                    .map(|c| format!(" · ${c:.4}"))
                    .unwrap_or_default();
                eprintln!(
                    "\n  [done: {} turns · {} tools ({} parallel) · {} pruned · cache {:.0}%{} · {}ms]",
                    res.turns_used,
                    res.tool_calls_made,
                    res.parallel_batches,
                    res.pruned_count,
                    res.cache_hit_ratio * 100.0,
                    cost,
                    res.elapsed_ms
                );
                println!();
                history.push(Message::assistant(res.response.text));
            }
            Err(e) => {
                eprintln!("\n[arh error] {e}\n");
            }
        }
    }
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let dir = cli.data_dir.clone().unwrap_or_else(default_data_dir);
    let workdir = cli
        .workdir
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    if let Some(Cmd::Bench { suite, file, out, ab, .. }) = &cli.cmd {
        if suite.eq_ignore_ascii_case("ablation") && ab.is_none() {
            match arh::arh_eval::bench::run_full_benchmark().await {
                Ok(rep) => {
                    println!("=== {} ===", rep.suite);
                    println!(
                        "Result: {}/{} pillars passed in {}ms\n",
                        rep.passed, rep.total, rep.total_elapsed_ms
                    );
                    for a in &rep.ablations {
                        let badge = if a.passed { "PASS" } else { "FAIL" };
                        println!(
                            "[{badge}] {}\n       Baseline ({}): {:.2} {}\n       ARH      ({}): {:.2} {}\n       Delta: {} ({}ms)\n",
                            a.name,
                            a.baseline_label,
                            a.baseline_value,
                            a.unit,
                            a.arh_label,
                            a.arh_value,
                            a.unit,
                            a.improvement_summary,
                            a.elapsed_ms
                        );
                    }
                    if let Some(path) = out {
                        let json = serde_json::to_string_pretty(&rep).unwrap();
                        let _ = std::fs::write(path, json);
                        println!("Saved JSON report to {}", path.display());
                    }
                    if rep.passed < rep.total {
                        std::process::exit(1);
                    }
                    return;
                }
                Err(e) => {
                    eprintln!("arh bench: {e}");
                    std::process::exit(1);
                }
            }
        }
        // `--suite real` falls through after Harness::boot so it can run live agent tasks!
        let _ = file;
    }

    if let Some(Cmd::Attach { url, token }) = &cli.cmd {
        if let Err(e) = serve::run_attach(url, token.clone()).await {
            eprintln!("arh attach: {e}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(Cmd::Providers { cmd: Some(ProviderCmd::Catalog { preset }) }) = &cli.cmd {
        println!(
            "OSAR/ARH Provider Catalog ({} presets · {} curated models)\n",
            arh::osar_llm::PRESETS.len(),
            arh::osar_llm::MODEL_CATALOG.len()
        );
        for (name, kind, url, needs_key, _, def_m) in arh::osar_llm::PRESETS {
            if let Some(f) = preset {
                if !name.eq_ignore_ascii_case(f) && !name.contains(&f.to_lowercase()) {
                    continue;
                }
            }
            let auth = if *needs_key { "BYOK" } else { "local" };
            println!("• {name:<16} [{kind:<13} | {auth:<5}]  default={def_m}  ({url})");
            for m in arh::osar_llm::catalog_for_preset(name) {
                let price = if m.input_per_m_usd > 0.0 {
                    format!("${:.2}/${:.2} per 1M", m.input_per_m_usd, m.output_per_m_usd)
                } else {
                    "local/free".into()
                };
                println!(
                    "    - {:<44} {:>4}K ctx  tools={}  {price}",
                    m.model,
                    m.context_k,
                    if m.native_tools { "native" } else { "prompt" }
                );
            }
        }
        println!("\nQuick setup: `arh providers setup <preset> [--key <api_key>] [--model <id>]`");
        return;
    }

    if let Some(Cmd::Tasks { cmd }) = &cli.cmd {
        let mut g = TaskGraph::load(&workdir);
        match cmd {
            TaskCmd::List => {
                if g.tasks.is_empty() {
                    println!("No tasks in {}. Add one with `arh tasks add \"<title>\"` or `/prd` in TUI.", TaskGraph::storage_path(&workdir).display());
                } else {
                    let (done, total) = g.progress();
                    println!("Tasks ({done}/{total} done) — {}\n", TaskGraph::storage_path(&workdir).display());
                    for t in &g.tasks {
                        let deps = if t.depends_on.is_empty() {
                            "—".into()
                        } else {
                            t.depends_on.join(",")
                        };
                        let ready = if t.status == TaskStatus::Done {
                            "done"
                        } else if g.is_unblocked(t) {
                            "ready"
                        } else {
                            "blocked-by-deps"
                        };
                        println!(
                            "{:<4}  [{:<11}]  P{}  {:<36}  deps={}  ({ready})",
                            t.id,
                            t.status.as_str(),
                            t.priority,
                            t.title,
                            deps
                        );
                    }
                }
                return;
            }
            TaskCmd::Next => {
                match g.next_unblocked() {
                    Some(t) => println!(
                        "Next task: {} [P{}] — {} ({})",
                        t.id,
                        t.priority,
                        t.title,
                        t.status.as_str()
                    ),
                    None => println!("No pending unblocked tasks."),
                }
                return;
            }
            TaskCmd::Add {
                title,
                priority,
                depends_on,
            } => {
                let item = TaskItem {
                    id: String::new(),
                    title: title.clone(),
                    description: String::new(),
                    status: TaskStatus::Pending,
                    priority: *priority,
                    depends_on: depends_on.clone(),
                    acceptance_criteria: vec![],
                    subtasks: vec![],
                    updated_at_ms: arh::osar_core::now_ms(),
                };
                match g.add_task(item) {
                    Ok(added) => {
                        if let Err(e) = g.save(&workdir) {
                            eprintln!("arh tasks add: {e}");
                            std::process::exit(1);
                        }
                        println!("Added {} [P{}] — {}", added.id, added.priority, added.title);
                    }
                    Err(e) => {
                        eprintln!("arh tasks add: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            TaskCmd::Done { id } => {
                match g.set_status(id, TaskStatus::Done) {
                    Ok(t) => {
                        let out = format!("Marked {} ({}) as done.", t.id, t.title);
                        if let Err(e) = g.save(&workdir) {
                            eprintln!("arh tasks done: {e}");
                            std::process::exit(1);
                        }
                        println!("{out}");
                    }
                    Err(e) => {
                        eprintln!("arh tasks done: {e}");
                        std::process::exit(1);
                    }
                }
                return;
            }
            TaskCmd::Reset => {
                g.tasks.clear();
                let _ = g.save(&workdir);
                println!("Cleared {}", TaskGraph::storage_path(&workdir).display());
                return;
            }
        }
    }

    if let Some(Cmd::Skin { name, pin, calm }) = &cli.cmd {
        let mut prefs = theme::load_prefs(&dir, &workdir);
        if let Some(c) = calm {
            prefs.calm_mode = *c;
        }
        if let Some(n) = name {
            let pal = theme::find_theme(&dir, n);
            prefs.skin = pal.name.clone();
            let saved = if *pin {
                theme::pin_project_prefs(&workdir, &prefs)
            } else {
                theme::save_global_prefs(&dir, &prefs)
            };
            match saved {
                Ok(p) => println!(
                    "Skin set to `{}` (calm={}) -> {}",
                    prefs.skin,
                    prefs.calm_mode,
                    p.display()
                ),
                Err(e) => {
                    eprintln!("arh skin: {e}");
                    std::process::exit(1);
                }
            }
        } else if calm.is_some() || *pin {
            let saved = if *pin {
                theme::pin_project_prefs(&workdir, &prefs)
            } else {
                theme::save_global_prefs(&dir, &prefs)
            };
            match saved {
                Ok(p) => println!(
                    "Saved skin `{}` (calm={}) -> {}",
                    prefs.skin,
                    prefs.calm_mode,
                    p.display()
                ),
                Err(e) => {
                    eprintln!("arh skin: {e}");
                    std::process::exit(1);
                }
            }
        } else {
            println!("Active skin: {} (calm={})\n", prefs.skin, prefs.calm_mode);
            for t in theme::all_themes(&dir) {
                let mark = if t.name.eq_ignore_ascii_case(&prefs.skin) { "*" } else { " " };
                println!(
                    " {mark} {:<16} accent=#{:02x}{:02x}{:02x}  bg=#{:02x}{:02x}{:02x}",
                    t.name, t.accent.0, t.accent.1, t.accent.2, t.bg.0, t.bg.1, t.bg.2
                );
            }
        }
        return;
    }

    let bg = matches!(cli.cmd, Some(Cmd::Eval { cmd: EvalCmd::Run { .. } }));
    let h = match Harness::boot_with(dir.clone(), bg, !cli.no_persist).await {
        Ok(h) => h,
        Err(e) => {
            eprintln!("arh: failed to boot harness: {e}");
            std::process::exit(1);
        }
    };
    if cli.sandbox.is_some() || cli.sandbox_image.is_some() || cli.sandbox_network.is_some() {
        let mut scfg = h.sandbox_config();
        if let Some(raw) = &cli.sandbox {
            match arh::arh_harness::WorkspaceBackend::parse(raw) {
                Some(b) => scfg.backend = b,
                None => {
                    eprintln!("arh: invalid `--sandbox {raw}` (expected `host`, `docker`, or `opensandbox`)");
                    std::process::exit(1);
                }
            }
        }
        if let Some(img) = &cli.sandbox_image {
            if !img.trim().is_empty() {
                scfg.image = img.trim().to_string();
            }
        }
        if let Some(net) = &cli.sandbox_network {
            if !net.trim().is_empty() {
                scfg.network = net.trim().to_string();
            }
        }
        h.set_sandbox(scfg);
    }

    match &cli.cmd {
        None | Some(Cmd::Chat) => {
            if !cli.plain && io::stdin().is_terminal() && io::stdout().is_terminal() {
                if let Err(e) = tui::run_tui(
                    h.clone(),
                    workdir,
                    cli.user.clone(),
                    cli.provider.clone(),
                    cli.model.clone(),
                    cli.mode.into(),
                )
                .await
                {
                    eprintln!("arh tui error: {e}");
                    std::process::exit(1);
                }
            } else {
                run_repl(&cli, &h, workdir).await;
            }
        }
        Some(Cmd::Tasks { .. }) | Some(Cmd::Skin { .. }) | Some(Cmd::Attach { .. }) => unreachable!(),
        Some(Cmd::Bench { suite, file, out, ab, attempts }) => {
            let tasks = match file {
                Some(p) => match arh::arh_eval::real_bench::load_tasks_file(p) {
                    Ok(t) => t,
                    Err(e) => {
                        eprintln!("arh bench --suite {suite}: failed to load {}: {e}", p.display());
                        std::process::exit(1);
                    }
                },
                None => arh::arh_eval::real_bench::builtin_mini_suite(),
            };
            let (agent, native) = resolve_agent(&cli, &h);
            let run_ab = suite.eq_ignore_ascii_case("ab") || ab.is_some();
            if run_ab {
                let axis = ab.as_deref().unwrap_or("mode");
                let (arm_a, arm_b) = match arh::arh_eval::harbor::ab_preset_arms(axis, cli.mode.into()) {
                    Ok(pair) => pair,
                    Err(e) => {
                        eprintln!("arh bench: {e}");
                        std::process::exit(1);
                    }
                };
                println!(
                    "Running Paired A/B Benchmark [axis={axis}: {} vs {}] ({} task(s), k={}, sandbox={}) with provider={} model={}…\n",
                    arm_a.name,
                    arm_b.name,
                    tasks.len(),
                    attempts.max(&1),
                    h.sandbox_config().backend,
                    agent.provider,
                    if agent.model.is_empty() { "default" } else { &agent.model }
                );
                match arh::arh_eval::harbor::run_ab_benchmark(
                    &h,
                    &agent,
                    &cli.user,
                    native,
                    axis,
                    &arm_a,
                    &arm_b,
                    &tasks,
                    *attempts,
                )
                .await
                {
                    Ok(rep) => {
                        println!(
                            "Arm A ({:<18}): {}/{} passed ({:.1}% pass@{}, {:.1}% pass@1) · avg {:.1} turns · {:.0} tok · ${:.4}",
                            rep.arm_a.name,
                            rep.arm_a.passed,
                            rep.arm_a.total,
                            rep.arm_a.pass_rate * 100.0,
                            rep.attempts_per_task,
                            rep.arm_a.pass_at_1 * 100.0,
                            rep.arm_a.avg_turns,
                            rep.arm_a.avg_tokens,
                            rep.arm_a.total_cost_usd
                        );
                        println!(
                            "Arm B ({:<18}): {}/{} passed ({:.1}% pass@{}, {:.1}% pass@1) · avg {:.1} turns · {:.0} tok · ${:.4}",
                            rep.arm_b.name,
                            rep.arm_b.passed,
                            rep.arm_b.total,
                            rep.arm_b.pass_rate * 100.0,
                            rep.attempts_per_task,
                            rep.arm_b.pass_at_1 * 100.0,
                            rep.arm_b.avg_turns,
                            rep.arm_b.avg_tokens,
                            rep.arm_b.total_cost_usd
                        );
                        println!(
                            "Lift ({} - {}): {:+.1} pts pass@{} ({:+.1} pts pass@1) · {:+.0} avg tok · ${:+.4} · B wins={} / A wins={} / ties={}\n",
                            rep.arm_b.name,
                            rep.arm_a.name,
                            rep.lift_pass_rate_pts,
                            rep.attempts_per_task,
                            rep.lift_pass_at_1_pts,
                            rep.delta_avg_tokens,
                            rep.delta_total_cost_usd,
                            rep.b_wins,
                            rep.a_wins,
                            rep.ties
                        );
                        for t in &rep.tasks {
                            println!(
                                "  {:<28} A={}  B={}  [{:<14}]  dtok={:+}  dms={:+}",
                                t.id,
                                if t.arm_a_passed { "PASS" } else { "FAIL" },
                                if t.arm_b_passed { "PASS" } else { "FAIL" },
                                t.outcome,
                                t.delta_tokens,
                                t.delta_elapsed_ms
                            );
                        }
                        if let Some(p) = out {
                            let _ = std::fs::write(p, serde_json::to_string_pretty(&rep).unwrap());
                            println!("\nSaved A/B JSON report to {}", p.display());
                        }
                    }
                    Err(e) => {
                        h.shutdown_containers().await;
                        eprintln!("arh bench --suite ab: {e}");
                        std::process::exit(1);
                    }
                }
            } else {
                println!(
                    "Running Real-World Coding Benchmark ({} task(s), k={}, sandbox={}) with provider={} model={}…\n",
                    tasks.len(),
                    attempts.max(&1),
                    h.sandbox_config().backend,
                    agent.provider,
                    if agent.model.is_empty() { "default" } else { &agent.model }
                );
                match arh::arh_eval::real_bench::run_real_benchmark_with_attempts(
                    &h,
                    &agent,
                    &cli.user,
                    native,
                    cli.mode.into(),
                    suite,
                    &tasks,
                    *attempts,
                )
                .await
                {
                    Ok(rep) => {
                        println!(
                            "Result: {}/{} passed ({:.1}% pass@{}, {:.1}% pass@1) in {}ms\n",
                            rep.passed,
                            rep.total,
                            rep.pass_rate * 100.0,
                            rep.attempts_per_task,
                            rep.pass_at_1 * 100.0,
                            rep.total_elapsed_ms
                        );
                        for r in &rep.results {
                            let badge = if r.passed { "PASS" } else { "FAIL" };
                            println!(
                                "[{badge}] {:<26} ({}/{}) turns={} tools={} tok={} cost=${:.4} ({}ms)",
                                r.id, r.successes, r.attempts, r.turns, r.tool_calls, r.tokens, r.cost_usd, r.elapsed_ms
                            );
                        }
                        if let Some(p) = out {
                            let _ = std::fs::write(p, serde_json::to_string_pretty(&rep).unwrap());
                            println!("Saved JSON report to {}", p.display());
                        }
                    }
                    Err(e) => {
                        h.shutdown_containers().await;
                        eprintln!("arh bench --suite real: {e}");
                        std::process::exit(1);
                    }
                }
            }
        }
        Some(Cmd::Run {
            text,
            prompt_file,
            report,
            auto_approve,
            no_skills,
        }) => {
            let prompt_text = match (text, prompt_file) {
                (_, Some(p)) => match std::fs::read_to_string(p) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("arh run: failed to read `--prompt-file {}`: {e}", p.display());
                        std::process::exit(1);
                    }
                },
                (Some(t), None) => t.clone(),
                (None, None) => {
                    eprintln!("arh run: provide a task string (`arh run \"<task>\"`) or `--prompt-file <path>`.");
                    std::process::exit(1);
                }
            };
            if *auto_approve {
                h.set_auto_approve(true);
            }
            if *no_skills {
                let mut ov = h.overrides();
                ov.skills_enabled = Some(false);
                h.set_overrides(ov);
            }
            let (agent, native) = resolve_agent(&cli, &h);
            if agent.provider.is_empty() {
                eprintln!("arh run: no provider selected yet. Select one with `arh providers use <provider> [model]`, pass `--provider <id> [--model <m>]`, or press Ctrl+P in `arh`.");
                std::process::exit(1);
            }
            if !h.rt.llm.has(&agent.provider) {
                let connected: Vec<String> = h.rt.llm.list().into_iter().map(|c| c.id).collect();
                eprintln!(
                    "arh run: provider `{}` is not connected. Connected: {}. Connect it with `/provider {}` in `arh`, or `arh providers setup {}`.",
                    agent.provider,
                    if connected.is_empty() { "none".to_string() } else { connected.join(", ") },
                    agent.provider,
                    agent.provider
                );
                std::process::exit(1);
            }
            let mode: HarnessMode = cli.mode.into();
            match h
                .run_prompt(
                    &prompt_text,
                    &agent,
                    &cli.user,
                    Some(workdir),
                    native,
                    mode,
                    &print_think,
                    &|chunk| {
                        print!("{chunk}");
                        let _ = io::stdout().flush();
                    },
                )
                .await
            {
                Ok(res) => {
                    println!();
                    if let Some(rp) = report {
                        let rep_obj = arh::arh_eval::harbor::ArhRunReport::from_loop_result(&h, &agent, mode, &res);
                        if let Some(parent) = rp.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Ok(js) = serde_json::to_string_pretty(&rep_obj) {
                            let _ = std::fs::write(rp, js);
                        }
                    }
                    if !res.approvals_pending.is_empty() {
                        eprintln!(
                            "Pending approvals: {} (run `arh approvals --approve <id>`)",
                            res.approvals_pending.join(", ")
                        );
                    }
                    // Spans are buffered and flushed by a 1s background loop; a one-shot run
                    // exits before that tick, so write them now or traces/`osar.db` lose the run.
                    h.rt.tel.flush().await;
                    h.shutdown_containers().await;
                }
                Err(e) => {
                    let msg = e.to_string();
                    if let Some(rp) = report {
                        let rep_obj = arh::arh_eval::harbor::ArhRunReport::from_error(&h, &agent, mode, &msg);
                        if let Some(parent) = rp.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if let Ok(js) = serde_json::to_string_pretty(&rep_obj) {
                            let _ = std::fs::write(rp, js);
                        }
                    }
                    eprintln!("arh run: {msg}");
                    h.rt.tel.flush().await; // process::exit skips destructors
                    h.shutdown_containers().await;
                    std::process::exit(1);
                }
            }
        }
        Some(Cmd::Skills { cmd }) => match cmd {
            SkillCmd::List => {
                for sk in h.skills.list() {
                    println!(
                        "{}  v{}  ~{} tok  triggers=[{}]  — {}",
                        sk.id,
                        sk.version,
                        sk.token_estimate(),
                        sk.triggers.join(","),
                        sk.name
                    );
                }
            }
            SkillCmd::Show { id } => match h.skills.load(id) {
                Some(sk) => println!("{}", sk.render_compact()),
                None => {
                    eprintln!("skill '{id}' not found");
                    std::process::exit(1);
                }
            },
            SkillCmd::Probes => {
                let probes = detect_open_world_probes(&workdir);
                if probes.is_empty() {
                    println!("No local verification probes detected in {}", workdir.display());
                } else {
                    for (name, cmd) in probes {
                        println!("{name}\t{cmd}");
                    }
                }
            }
        },
        Some(Cmd::Eval { cmd }) => match cmd {
            EvalCmd::Run { file, timeout_secs } => {
                let suite = match arh::arh_eval::load_suite_file(file) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("arh eval: {e}");
                        std::process::exit(1);
                    }
                };
                match arh::arh_eval::run_suite(&h.rt, &suite, &cli.user, *timeout_secs).await {
                    Ok(rep) => {
                        println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                        if rep.failed > 0 {
                            std::process::exit(1);
                        }
                    }
                    Err(e) => {
                        eprintln!("arh eval: {e}");
                        std::process::exit(1);
                    }
                }
            }
            EvalCmd::Capture { job_id, out } => match arh::arh_eval::capture_job(&h.rt.store, job_id) {
                Ok(case) => {
                    let text = serde_json::to_string_pretty(&case).unwrap();
                    if let Some(p) = out {
                        let _ = std::fs::write(p, &text);
                        println!("captured to {}", p.display());
                    } else {
                        println!("{text}");
                    }
                }
                Err(e) => {
                    eprintln!("arh eval capture: {e}");
                    std::process::exit(1);
                }
            },
        },
        Some(Cmd::Replay { cmd }) => match cmd {
            ReplayCmd::Export { job_id, dir: out_dir } => {
                let target = out_dir.clone().unwrap_or_else(|| dir.join("replay_worlds"));
                match arh::arh_eval::replay::export_replay_world(&h.rt.store, job_id) {
                    Ok(w) => match arh::arh_eval::replay::save_replay_world(&target, &w) {
                        Ok(path) => println!("exported replay world {} to {}", w.id, path.display()),
                        Err(e) => {
                            eprintln!("arh replay save: {e}");
                            std::process::exit(1);
                        }
                    },
                    Err(e) => {
                        eprintln!("arh replay export: {e}");
                        std::process::exit(1);
                    }
                }
            }
            ReplayCmd::Eval { dir: in_dir } => {
                let target = in_dir.clone().unwrap_or_else(|| dir.join("replay_worlds"));
                let worlds = arh::arh_eval::replay::load_replay_pool(&target);
                let policy = arh::arh_eval::replay::HarnessPolicy::default();
                let report = arh::arh_eval::replay::evaluate_policy_on_pool(
                    &policy,
                    &worlds,
                    arh::arh_eval::replay::DEFAULT_PARALLEL_LAMBDA,
                );
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            }
        },
        Some(Cmd::Memory { cmd }) => match cmd {
            MemCmd::Add { text, kind, ns } => {
                let k = arh::arh_memory::Kind::parse(kind);
                match h.mem.add(ns, k, text, arh::arh_memory::AddOpts { source: Some("user:explicit".into()), ..Default::default() }).await {
                    Ok(n) => println!("added {} [{}]: {}", n.id, n.kind.as_str(), n.text),
                    Err(e) => {
                        eprintln!("arh memory add: {e}");
                        std::process::exit(1);
                    }
                }
            }
            MemCmd::Search { query, ns, limit } => match h.mem.search(ns, query, *limit, false).await {
                Ok(hits) => {
                    for hit in hits {
                        println!(
                            "{:.2} [{}] {} ({})",
                            hit.score,
                            hit.node.kind.as_str(),
                            hit.node.text,
                            hit.node.id
                        );
                    }
                }
                Err(e) => {
                    eprintln!("arh memory search: {e}");
                    std::process::exit(1);
                }
            },
            MemCmd::Profile { ns } => match h.mem.profile(ns) {
                Ok(p) => println!("{}", if p.trim().is_empty() { "(empty profile)" } else { &p }),
                Err(e) => {
                    eprintln!("arh memory profile: {e}");
                    std::process::exit(1);
                }
            },
            MemCmd::Show { id } => match h.mem.get(id) {
                Some(n) => println!(
                    "{} [{}] {}\nstatus={} confidence={:.2} evidence={} scope={}{}\nsource={} created={} updated={}",
                    n.id, n.kind.as_str(), n.text, n.status.as_str(), n.confidence, n.evidence_count,
                    n.scope_type.as_str(), n.scope_id.as_deref().map(|s| format!("/{s}")).unwrap_or_default(),
                    n.source.as_deref().unwrap_or("(unknown)"), n.created_at, n.updated_at
                ),
                None => {
                    eprintln!("arh memory show: no memory `{id}`");
                    std::process::exit(1);
                }
            },
            MemCmd::Confirm { id } => {
                if h.mem.get(id).is_none() {
                    eprintln!("arh memory confirm: no memory `{id}`");
                    std::process::exit(1);
                }
                let _ = h.mem.confirm(id);
                println!("confirmed {id}");
            }
            MemCmd::Dispute { id } => {
                if h.mem.get(id).is_none() {
                    eprintln!("arh memory dispute: no memory `{id}`");
                    std::process::exit(1);
                }
                let _ = h.mem.dispute(id);
                println!("disputed {id}");
            }
            MemCmd::Correct { id, text, ns } => {
                if h.mem.get(id).is_none() {
                    eprintln!("arh memory correct: no memory `{id}`");
                    std::process::exit(1);
                }
                match h.mem.correct(ns, id, text, arh::arh_memory::AddOpts::default()).await {
                    Ok(n) => println!("corrected: {} superseded by {} [confirmed]: {}", id, n.id, n.text),
                    Err(e) => {
                        eprintln!("arh memory correct: {e}");
                        std::process::exit(1);
                    }
                }
            }
            MemCmd::List { ns, kind, status, scope, limit } => {
                let k = kind.as_ref().map(|s| arh::arh_memory::Kind::parse(s));
                let st = status.as_ref().map(|s| arh::arh_memory::MemStatus::parse(s));
                let sc = scope.as_ref().map(|s| arh::arh_memory::ScopeType::parse(s));
                match h.mem.query(ns, k, st, sc, *limit) {
                    Ok(nodes) => {
                        for n in nodes {
                            println!("{} [{}] ({}, {}) {}", n.id, n.kind.as_str(), n.status.as_str(), n.scope_type.as_str(), n.text);
                        }
                    }
                    Err(e) => {
                        eprintln!("arh memory list: {e}");
                        std::process::exit(1);
                    }
                }
            }
            MemCmd::Links { ns, limit, accept, reject } => {
                let mut rejected = load_rejected_links(&h);
                let props: Vec<_> = match h.mem.propose_links(ns, limit.saturating_mul(4)) {
                    Ok(p) => p.into_iter().filter(|p| !rejected.contains(&p.key())).take(*limit).collect(),
                    Err(e) => {
                        eprintln!("arh memory links: {e}");
                        std::process::exit(1);
                    }
                };
                if accept.is_none() && reject.is_none() {
                    if props.is_empty() {
                        println!("No link proposals. Memory looks consistent.");
                    }
                    for (i, p) in props.iter().enumerate() {
                        let kind = match p.kind {
                            arh::arh_memory::ProposalKind::Duplicate => "duplicate",
                            arh::arh_memory::ProposalKind::Related => "related",
                        };
                        println!("{:>2}. {kind} ({})", i + 1, p.reason);
                        if p.kind == arh::arh_memory::ProposalKind::Duplicate {
                            println!("    keep: {} {}\n    drop: {} {}", p.a, p.a_text, p.b, p.b_text);
                        } else {
                            println!("    {} {}\n    {} {}", p.a, p.a_text, p.b, p.b_text);
                        }
                    }
                    if !props.is_empty() {
                        println!("\nApply with `arh memory links --accept 1,2` (or `all`); skip with `--reject N`.");
                    }
                } else {
                    let acc = accept.as_deref().map(|s| pick_indices(s, props.len())).unwrap_or_default();
                    let rej = reject.as_deref().map(|s| pick_indices(s, props.len())).unwrap_or_default();
                    for i in &acc {
                        if rej.contains(i) {
                            continue;
                        }
                        let p = &props[*i];
                        match h.mem.apply_link(p) {
                            Ok(()) => println!("accepted {}: {}", i + 1, p.reason),
                            Err(e) => eprintln!("arh memory links: {e}"),
                        }
                    }
                    for i in &rej {
                        rejected.insert(props[*i].key());
                        println!("rejected {}: {}", i + 1, props[*i].reason);
                    }
                    if !rej.is_empty() {
                        if let Ok(body) = serde_json::to_string_pretty(&rejected) {
                            let _ = std::fs::write(rejected_links_path(&h), body);
                        }
                    }
                }
            }
            MemCmd::Impact { json } => {
                let r = h.memory_impact();
                if *json {
                    println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                } else {
                    let row = |name: &str, a: &arh::arh_harness::memory_ctx::ArmStats| {
                        let rate = a.success_rate().map(|r| format!("{:.0}%", r * 100.0)).unwrap_or_else(|| "-".into());
                        println!("{name:<22} {:>5} {:>8} {:>10.1} {:>10.0}", a.runs, rate, a.avg_turns, a.avg_elapsed_ms);
                    };
                    println!("{:<22} {:>5} {:>8} {:>10} {:>10}", "group", "runs", "success", "avg turns", "avg ms");
                    row("with memory", &r.with_memory);
                    row("held out (control)", &r.held_out);
                    row("nothing relevant", &r.no_memory);
                    println!("\n{}", r.verdict);
                    if !r.top_memories.is_empty() {
                        println!("\nMost-used memories:");
                        for m in &r.top_memories {
                            println!("  {}/{} ok  {}  {}", m.successes, m.uses, m.id, m.text);
                        }
                    }
                }
            }
        },
        Some(Cmd::Learn { cmd }) => {
            use arh::arh_harness::lessons::{LessonStore, Signal};
            let mut ls = LessonStore::open(h.data_dir.join("lessons.json"));
            match cmd {
                LearnCmd::Add { text, source } => match ls.add(text, source) {
                    Ok(l) => println!("candidate {} (confidence {:.2}): {}", l.id, l.confidence, l.text),
                    Err(e) => {
                        eprintln!("arh learn add: {e}");
                        std::process::exit(1);
                    }
                },
                LearnCmd::List => {
                    if ls.list().is_empty() {
                        println!("No lessons yet. Add one with `arh learn add \"Always ...\"`.");
                    }
                    for l in ls.list() {
                        println!("{} [{:?}] conf={:.2} ev={} ({}) {}", l.id, l.status, l.confidence, l.evidence_count, l.source, l.text);
                    }
                }
                LearnCmd::Confirm { id } => {
                    if ls.signal(id, Signal::ExplicitConfirm).is_none() {
                        eprintln!("arh learn confirm: no lesson `{id}`");
                        std::process::exit(1);
                    }
                    println!("confirmed {id}");
                }
                LearnCmd::Reject { id } => {
                    if ls.signal(id, Signal::ExplicitReject).is_none() {
                        eprintln!("arh learn reject: no lesson `{id}`");
                        std::process::exit(1);
                    }
                    println!("rejected {id}");
                }
                LearnCmd::Signal { id, kind } => match Signal::parse(kind) {
                    Some(sig) => {
                        if ls.signal(id, sig).is_none() {
                            eprintln!("arh learn signal: no lesson `{id}`");
                            std::process::exit(1);
                        }
                        println!("signaled {id} ({kind})");
                    }
                    None => {
                        eprintln!("unknown signal `{kind}` — use confirm|reject|success|failure|reuse");
                        std::process::exit(1);
                    }
                },
                LearnCmd::Promote => {
                    let n = ls.promote_to_memory(&h.mem, "local").await;
                    println!("promoted {n} active lesson(s) into long-term memory");
                }
            }
        }
        Some(Cmd::Providers { cmd }) => match cmd {
            None | Some(ProviderCmd::List) => {
                let sel_p = h.rt.store.setting("selected_provider");
                let sel_m = h.rt.store.setting("selected_model").unwrap_or_default();
                let list = h.rt.llm.list();
                if list.is_empty() {
                    println!("No providers detected. Run `arh providers catalog` or `arh providers setup <preset>`.");
                } else {
                    if let Some(sp) = &sel_p {
                        println!("Selected: {sp} ({})\n", if sel_m.is_empty() { "provider model" } else { &sel_m });
                    } else {
                        println!("Selected: (none yet — run `arh providers use <provider> [model]` or press Ctrl+P in `arh`)\n");
                    }
                    for p in list {
                        let is_sel = sel_p.as_deref() == Some(p.id.as_str());
                        println!(
                            "{}{}  kind={}  model={}",
                            p.id,
                            if is_sel { " *" } else { "" },
                            p.kind,
                            if is_sel && !sel_m.is_empty() { &sel_m } else { &p.default_model }
                        );
                    }
                    println!("\nSelect active provider/model: `arh providers use <provider> [model]`");
                    println!("Browse 27 presets & 80 models: `arh providers catalog`");
                }
            }
            Some(ProviderCmd::Use { provider, model }) => {
                if !h.rt.llm.has(provider) {
                    eprintln!("Provider `{provider}` is not configured or detected. Run `arh providers` or `arh providers setup {provider}` first.");
                    std::process::exit(1);
                }
                let chosen_model = model.clone().unwrap_or_else(|| {
                    h.rt.llm
                        .get(provider)
                        .map(|(_, c)| c.default_model)
                        .unwrap_or_default()
                });
                let _ = h.rt.store.set_setting("selected_provider", provider);
                let _ = h.rt.store.set_setting("default_provider", provider);
                let _ = h.rt.store.set_setting("selected_model", &chosen_model);
                println!("Selected `{provider}` ({chosen_model}). All ARH sessions will now use this provider and model.");
            }
            Some(ProviderCmd::Models { provider }) => {
                if !h.rt.llm.has(provider) {
                    eprintln!("Provider `{provider}` is not configured or detected. Run `arh providers` first.");
                    std::process::exit(1);
                }
                let t0 = std::time::Instant::now();
                match h.rt.llm.models(provider).await {
                    Ok(list) => {
                        for m in &list {
                            if m.name.is_empty() || m.name == m.id { println!("{}", m.id); } else { println!("{}\t{}", m.id, m.name); }
                        }
                        eprintln!("{} model(s) from `{provider}` in {:.1}s", list.len(), t0.elapsed().as_secs_f32());
                    }
                    Err(e) => {
                        eprintln!("Couldn't list models for `{provider}`: {e}");
                        std::process::exit(1);
                    }
                }
            }
            Some(ProviderCmd::Catalog { .. }) => unreachable!(),
            Some(ProviderCmd::Setup {
                preset,
                id,
                key,
                model,
                base_url,
            }) => {
                let prov_id = id.clone().unwrap_or_else(|| preset.clone());
                let cfg = arh::osar_llm::ProviderConfig {
                    id: prov_id.clone(),
                    preset: preset.clone(),
                    base_url: base_url.clone().unwrap_or_default(),
                    default_model: model.clone().unwrap_or_default(),
                    ..Default::default()
                };
                match h.rt.llm.add_provider(cfg, key.as_deref()) {
                    Ok(_) => println!(
                        "Configured provider `{prov_id}` (preset={preset}). Switch to it with `arh --provider {prov_id}` or Ctrl+P."
                    ),
                    Err(e) => {
                        eprintln!("arh providers setup failed: {e}");
                        std::process::exit(1);
                    }
                }
            }
        },
        Some(Cmd::Serve { host, port, token }) => {
            let (agent, _) = resolve_agent(&cli, &h);
            let state = serve::ServerState {
                harness: h.clone(),
                workdir,
                user: cli.user.clone(),
                provider: agent.provider,
                model: agent.model,
                mode: cli.mode.into(),
                token: token.clone(),
                sessions: std::sync::Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
            };
            if let Err(e) = serve::run_server(state, host, *port).await {
                eprintln!("arh serve: {e}");
                std::process::exit(1);
            }
        }
        Some(Cmd::Optimize { dry_run }) => {
            let rep = run_optimization_cycle(&h, *dry_run);
            println!("=== ARH Closed-Loop Optimizer (RRSI + SkillOpt) ===");
            println!("Jobs scanned:       {}", rep.jobs_scanned);
            println!("Failures analyzed:  {}", rep.failures_analyzed);
            println!("Proposed edits:     {}", rep.proposed_edits);
            println!("RRSI critic passed: {}", rep.critic_passed);
            println!("Promoted:           {}", rep.promoted);
            println!("Summary:            {}", rep.summary);
        }
        Some(Cmd::Approvals { approve, deny }) => {
            let by = Principal::user(&cli.user);
            if let Some(id) = approve {
                match h.rt.decide(id, true, &by).await {
                    Ok(_) => println!("approved {id}"),
                    Err(e) => eprintln!("approve failed: {e}"),
                }
            } else if let Some(id) = deny {
                match h.rt.decide(id, false, &by).await {
                    Ok(_) => println!("denied {id}"),
                    Err(e) => eprintln!("deny failed: {e}"),
                }
            } else {
                match h.rt.store.approvals("pending") {
                    Ok(list) if list.is_empty() => println!("No pending approvals."),
                    Ok(list) => {
                        for a in list {
                            println!(
                                "{}  tool={}  risk={}  reason={}",
                                a["id"].as_str().unwrap_or(""),
                                a["tool"].as_str().unwrap_or(""),
                                a["risk"].as_str().unwrap_or(""),
                                a["reason"].as_str().unwrap_or("")
                            );
                        }
                    }
                    Err(e) => eprintln!("approvals: {e}"),
                }
            }
        }
        Some(Cmd::Doctor) => {
            let ok = |b: bool| if b { "ok  " } else { "MISS" };
            println!("{} ARH data folder: {}", ok(dir.exists()), dir.display());
            let providers = h.rt.llm.list();
            println!(
                "{} providers: {}",
                ok(!providers.is_empty()),
                if providers.is_empty() {
                    "none detected".into()
                } else {
                    providers
                        .iter()
                        .map(|p| p.id.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
            // Report what ARH will actually use. There is no hidden default: `arh run` and the TUI
            // refuse to start until a provider is selected, so don't show the gateway's fallback guess.
            let sel_p = h.rt.store.setting("selected_provider").filter(|p| !p.is_empty());
            let sel_m = h.rt.store.setting("selected_model").unwrap_or_default();
            match sel_p {
                Some(p) if h.rt.llm.has(&p) => println!("ok   selected model: {} via {p}", if sel_m.is_empty() { "(provider default)" } else { &sel_m }),
                Some(p) => println!("FAIL selected provider `{p}` is no longer connected; pick another with /models"),
                None => println!("--   selected model: none yet (run `arh` and use /provider then /models, or `arh providers use <id> [model]`)"),
            }
            let (chain_ok, n) = h.rt.store.verify_audit().unwrap_or((false, 0));
            println!("{} OSAR audit chain ({n} entries)", ok(chain_ok));
            println!("{} registered tools: {}", ok(true), h.rt.tools.specs().len());
            println!("{} RRSI skill store: {} skills", ok(true), h.skills.list().len());
            let probes = detect_open_world_probes(&workdir);
            println!(
                "{} Harness² probes ({}): {}",
                ok(true),
                workdir.display(),
                if probes.is_empty() {
                    "none".into()
                } else {
                    probes.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
                }
            );
            let durable = h.rt.store.kind() == "sqlite";
            println!("ok   runtime state: {} ({})", h.rt.store.kind(), if durable { "durable — survives restarts" } else { "in-memory for this session" });
            println!("ok   memory engine: arh-memory ({} + temporal graph)", if durable { "SQLite FTS5" } else { "in-memory hybrid search" });
            println!("ok   code mode sandbox: osar-sandbox (Boa JS/TS VM)");
            let scfg = h.sandbox_config();
            let docker_ok = arh::arh_harness::docker_daemon_available();
            println!(
                "ok   workspace sandbox: {} (docker daemon: {})",
                scfg.summary(),
                if docker_ok { "reachable" } else { "not detected" }
            );
            let harbor_ok = workdir.join("harbor").join("arh_agent.py").exists();
            println!(
                "{} Harbor adapter: {}",
                if harbor_ok { "ok  " } else { "--  " },
                if harbor_ok { "harbor/arh_agent.py ready" } else { "not in current workdir" }
            );
        }
    }
    h.shutdown_containers().await;
}
