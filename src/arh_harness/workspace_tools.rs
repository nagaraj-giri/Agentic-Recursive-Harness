//! First-class coding & terminal tools for ARH — combining the strongest ergonomic primitives
//! from **Microsoft FreeHand**, **Claude Code**, **OpenCode**, and **DeepSeek Harness**:
//!
//! - `shell.exec`      — FreeHand dynamic model-chosen timeout (1..=300s), workdir-confined,
//!                       with automatic overflow offloading to `<workdir>/.arh_outputs/`.
//! - `code.read`       — Line-numbered bounded file reader (`L1: ...`) so patches never drift.
//! - `code.edit`       — Surgical exact-match search/replace (`old_string` -> `new_string`)
//!                       with uniqueness check + OpenCode-style instant syntax diagnostics.
//! - `code.search`     — Fast recursive workspace grep skipping `.git`/`target`/`node_modules`.
//! - `code.glob`       — Fast workspace file listing with substring/extension filters.
//! - `scratchpad.edit` — FreeHand self-managed editable working memory (`<workdir>/.arh_scratchpad.md`)
//!                       so the model retains verified facts while pruning bulky tool output.
use crate::arh_harness::container_ws::{ContainerWorkspacePool, WorkspaceSandboxConfig};
use crate::arh_harness::diagnostics;
use crate::arh_harness::shell_session::ShellSessionPool;
use crate::osar_core::{Ctx, Error, Result, Risk, ToolResult};
use crate::osar_runtime::Runtime;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules", "dist", ".venv", "__pycache__", ".arh_outputs"];
const MAX_INLINE_OUTPUT: usize = 8_000;

fn resolve_in_workdir(workdir: &Path, raw: &str) -> Result<PathBuf> {
    let base = std::fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf());
    let cand = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        base.join(raw)
    };
    // Normalize parent for files that may not exist yet
    let norm = if cand.exists() {
        std::fs::canonicalize(&cand).unwrap_or(cand)
    } else {
        let parent = cand.parent().and_then(|p| std::fs::canonicalize(p).ok()).unwrap_or_else(|| base.clone());
        match cand.file_name() {
            Some(name) => parent.join(name),
            None => parent,
        }
    };
    if !norm.starts_with(&base) {
        return Err(Error::Forbidden(format!(
            "path '{}' escapes workdir '{}'",
            raw,
            base.display()
        )));
    }
    Ok(norm)
}

fn workdir_of(cx: &Ctx) -> Result<PathBuf> {
    cx.workdir
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| Error::Invalid("no workdir configured".into()))
}

fn offload_if_large(workdir: &Path, label: &str, text: &str) -> (String, Option<String>) {
    if text.chars().count() <= MAX_INLINE_OUTPUT {
        return (text.to_string(), None);
    }
    let dir = workdir.join(".arh_outputs");
    let _ = std::fs::create_dir_all(&dir);
    let fname = format!("{}_{}.txt", label, crate::osar_core::new_id("o"));
    let path = dir.join(&fname);
    let _ = std::fs::write(&path, text);
    let head: String = text.chars().take(3_200).collect();
    let tail: String = text
        .chars()
        .rev()
        .take(2_400)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let preview = format!(
        "{head}\n\n... [truncated {} total chars; full output saved to .arh_outputs/{fname}] ...\n\n{tail}",
        text.chars().count()
    );
    (preview, Some(format!(".arh_outputs/{fname}")))
}

/// OpenCode-style lightweight immediate diagnostic check after `code.edit` (fast, zero-latency).
fn quick_diagnostic(path: &Path, content: &str) -> Option<String> {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "json" => match serde_json::from_str::<Value>(content) {
            Ok(_) => None,
            Err(e) => Some(format!("JSON syntax diagnostic: {e}")),
        },
        "toml" => {
            // Basic unbalanced bracket/quote sanity check
            let open_sq = content.chars().filter(|&c| c == '[').count();
            let close_sq = content.chars().filter(|&c| c == ']').count();
            if open_sq != close_sq {
                Some(format!("TOML bracket mismatch: {open_sq} '[' vs {close_sq} ']'"))
            } else {
                None
            }
        }
        _ => None,
    }
}

pub const MAX_SHELL_TIMEOUT_SECS: u64 = 3600;

/// FreeHand detached job: start `cmd` without waiting, stdout+stderr to `.arh_outputs/bg_<id>.log`.
fn spawn_background(workdir: &Path, cmd: &str) -> ToolResult {
    let dir = workdir.join(".arh_outputs");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return ToolResult::fail(format!("cannot create .arh_outputs: {e}"));
    }
    let id = crate::osar_core::new_id("bg");
    let log_rel = format!(".arh_outputs/{id}.log");
    let log = match std::fs::File::create(workdir.join(&log_rel)) {
        Ok(f) => f,
        Err(e) => return ToolResult::fail(format!("cannot create log: {e}")),
    };
    let log_err = match log.try_clone() {
        Ok(f) => f,
        Err(e) => return ToolResult::fail(format!("cannot open log: {e}")),
    };
    let mut c = if cfg!(windows) {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", cmd]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        c
    } else {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    c.current_dir(workdir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log))
        .stderr(std::process::Stdio::from(log_err));
    match c.spawn() {
        Ok(child) => {
            let pid = child.id();
            // Detached: dropping the handle does not kill the process.
            ToolResult {
                ok: true,
                output: json!({
                    "ok": true,
                    "background": true,
                    "pid": pid,
                    "log": log_rel,
                    "hint": format!("Read progress with `{}`; stop it with `{}`.",
                        if cfg!(windows) { format!("Get-Content {log_rel} -Tail 40") } else { format!("tail -n 40 {log_rel}") },
                        if cfg!(windows) { format!("Stop-Process -Id {pid}") } else { format!("kill {pid}") })
                }),
                summary: format!("started in background (pid {pid}, log {log_rel})"),
            }
        }
        Err(e) => ToolResult::fail(format!("spawn failed: {e}")),
    }
}

/// Register the full ARH coding & FreeHand terminal toolset onto `rt` using host defaults.
pub fn register_workspace_tools(rt: &Arc<Runtime>) {
    register_workspace_tools_with(
        rt,
        Arc::new(RwLock::new(WorkspaceSandboxConfig::default())),
        Arc::new(ContainerWorkspacePool::new()),
    );
}

/// Register the full ARH coding & FreeHand terminal toolset onto `rt` with live container workspace routing.
pub fn register_workspace_tools_with(
    rt: &Arc<Runtime>,
    sandbox_cfg: Arc<RwLock<WorkspaceSandboxConfig>>,
    container_pool: Arc<ContainerWorkspacePool>,
) {
    let shell_pool = ShellSessionPool::new();
    // 1. FreeHand dynamic-timeout shell execution (stateful per session/tab when job_id/trace_id set)
    let pool_for_shell = shell_pool.clone();
    let sbx_for_shell = sandbox_cfg.clone();
    let cpool_for_shell = container_pool.clone();
    rt.tools.register(crate::osar_tools::fn_tool(
        "shell.exec",
        "Run a shell command in the workspace; you choose the timeout (1-3600s, default 60) or run it detached with `background: true`. Working directory and env vars persist across turns in the same session.",
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {"type": "string", "description": "Shell command to run"},
                "timeout_secs": {"type": "integer", "description": "Timeout in seconds you choose (1-3600, default 60)"},
                "background": {"type": "boolean", "description": "Start detached and return at once with a pid and a log file path (for servers, long builds, watchers)"}
            }
        }),
        Risk::External,
        move |a: Value, cx: Ctx| {
            let pool = pool_for_shell.clone();
            let sbx_cfg = sbx_for_shell.read().unwrap_or_else(|e| e.into_inner()).clone();
            let cpool = cpool_for_shell.clone();
            async move {
            let cmd_str = a["command"].as_str().unwrap_or("").trim();
            if cmd_str.is_empty() {
                return Ok(ToolResult::fail("command is required"));
            }
            let workdir = workdir_of(&cx)?;
            let session_key = cx
                .principal
                .job_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .or_else(|| (!cx.trace_id.is_empty()).then_some(cx.trace_id.as_str()));

            // First-class Container Workspace Mode (`docker` or `opensandbox`)
            if sbx_cfg.backend.is_container() {
                let sid = session_key.unwrap_or("default");
                if a["background"].as_bool().unwrap_or(false) {
                    return cpool.spawn_background(&sbx_cfg, sid, &workdir, cmd_str).await;
                }
                let timeout_secs = a["timeout_secs"].as_u64().unwrap_or(60).clamp(1, MAX_SHELL_TIMEOUT_SECS);
                return match cpool
                    .exec(&sbx_cfg, sid, &workdir, cmd_str, Duration::from_secs(timeout_secs))
                    .await
                {
                    Ok(res) if res.timed_out => Ok(ToolResult {
                        ok: false,
                        output: json!({
                            "ok": false,
                            "timed_out": true,
                            "sandbox": sbx_cfg.backend.as_str(),
                            "timeout_secs": timeout_secs,
                            "elapsed_ms": res.elapsed_ms,
                            "hint": "If it legitimately needs longer, raise `timeout_secs` (up to 3600) or rerun with `background: true` and read its log."
                        }),
                        summary: format!("shell.exec ({}) timed out after {timeout_secs}s", sbx_cfg.backend),
                    }),
                    Ok(res) => {
                        let (stdout, out_file) = offload_if_large(&workdir, "shell_stdout", &res.stdout);
                        let (stderr, err_file) = offload_if_large(&workdir, "shell_stderr", &res.stderr);
                        let ok = res.exit_code == 0;
                        Ok(ToolResult {
                            ok,
                            output: json!({
                                "ok": ok,
                                "exit_code": res.exit_code,
                                "cwd": res.cwd.display().to_string(),
                                "elapsed_ms": res.elapsed_ms,
                                "stdout": stdout,
                                "stderr": stderr,
                                "stdout_file": out_file,
                                "stderr_file": err_file,
                                "stateful": true,
                                "sandbox": sbx_cfg.backend.as_str(),
                                "image": sbx_cfg.image,
                            }),
                            summary: format!("exit {} in {}ms ({})", res.exit_code, res.elapsed_ms, sbx_cfg.backend),
                        })
                    }
                    Err(e) => Ok(ToolResult::fail(e.to_string())),
                };
            }

            if a["background"].as_bool().unwrap_or(false) {
                return Ok(spawn_background(&workdir, cmd_str));
            }
            // FreeHand: the model owns its timeouts. 3600s still bounds a runaway command.
            let timeout_secs = a["timeout_secs"].as_u64().unwrap_or(60).clamp(1, MAX_SHELL_TIMEOUT_SECS);

            if let Some(sid) = session_key {
                match pool
                    .exec(sid, &workdir, cmd_str, Duration::from_secs(timeout_secs))
                    .await
                {
                    Ok(res) if res.timed_out => {
                        return Ok(ToolResult {
                            ok: false,
                            output: json!({
                                "ok": false,
                                "timed_out": true,
                                "timeout_secs": timeout_secs,
                                "elapsed_ms": res.elapsed_ms,
                                "hint": "If it legitimately needs longer, raise `timeout_secs` (up to 3600) or rerun with `background: true` and read its log."
                            }),
                            summary: format!("shell.exec timed out after {timeout_secs}s"),
                        });
                    }
                    Ok(res) => {
                        let (stdout, out_file) = offload_if_large(&workdir, "shell_stdout", &res.stdout);
                        let (stderr, err_file) = offload_if_large(&workdir, "shell_stderr", &res.stderr);
                        let ok = res.exit_code == 0;
                        return Ok(ToolResult {
                            ok,
                            output: json!({
                                "ok": ok,
                                "exit_code": res.exit_code,
                                "cwd": res.cwd.display().to_string(),
                                "elapsed_ms": res.elapsed_ms,
                                "stdout": stdout,
                                "stderr": stderr,
                                "stdout_file": out_file,
                                "stderr_file": err_file,
                                "stateful": true,
                            }),
                            summary: format!("exit {} in {}ms", res.exit_code, res.elapsed_ms),
                        });
                    }
                    Err(_) => {
                        // Fall through cleanly to stateless command execution
                    }
                }
            }

            let t0 = Instant::now();
            let mut cmd = if cfg!(windows) {
                let mut c = tokio::process::Command::new("powershell");
                c.args(["-NoProfile", "-NonInteractive", "-Command", cmd_str]);
                #[cfg(windows)]
                {
                    c.creation_flags(0x08000000);
                }
                c
            } else {
                let mut c = tokio::process::Command::new("sh");
                c.args(["-c", cmd_str]);
                c
            };
            cmd.current_dir(&workdir)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true);

            let out = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output()).await;
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            match out {
                Err(_) => Ok(ToolResult {
                    ok: false,
                    output: json!({
                        "ok": false,
                        "timed_out": true,
                        "timeout_secs": timeout_secs,
                        "elapsed_ms": elapsed_ms,
                        "hint": "If it legitimately needs longer, raise `timeout_secs` (up to 3600) or rerun with `background: true` and read its log."
                    }),
                    summary: format!("shell.exec timed out after {timeout_secs}s"),
                }),
                Ok(Err(e)) => Ok(ToolResult::fail(format!("spawn failed: {e}"))),
                Ok(Ok(res)) => {
                    let code = res.status.code().unwrap_or(-1);
                    let stdout_raw = String::from_utf8_lossy(&res.stdout).into_owned();
                    let stderr_raw = String::from_utf8_lossy(&res.stderr).into_owned();
                    let (stdout, out_file) = offload_if_large(&workdir, "shell_stdout", &stdout_raw);
                    let (stderr, err_file) = offload_if_large(&workdir, "shell_stderr", &stderr_raw);
                    let ok = res.status.success();
                    Ok(ToolResult {
                        ok,
                        output: json!({
                            "ok": ok,
                            "exit_code": code,
                            "elapsed_ms": elapsed_ms,
                            "stdout": stdout,
                            "stderr": stderr,
                            "stdout_file": out_file,
                            "stderr_file": err_file,
                        }),
                        summary: format!("exit {code} in {elapsed_ms}ms"),
                    })
                }
            }
        }
        },
    ));

    // 2. Line-numbered bounded reader
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.read",
        "Read a workspace file with line numbers (L1: ...). Optionally bound by start_line and end_line (1-indexed inclusive).",
        json!({
            "type": "object",
            "required": ["path"],
            "properties": {
                "path": {"type": "string"},
                "start_line": {"type": "integer"},
                "end_line": {"type": "integer"}
            }
        }),
        Risk::Read,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let raw = a["path"].as_str().unwrap_or("");
            let path = resolve_in_workdir(&workdir, raw)?;
            let content = std::fs::read_to_string(&path).map_err(Error::from)?;
            let lines: Vec<&str> = content.lines().collect();
            let total = lines.len();
            let start = a["start_line"].as_u64().unwrap_or(1).max(1) as usize;
            let end = a["end_line"]
                .as_u64()
                .map(|n| n as usize)
                .unwrap_or_else(|| (start + 249).min(total))
                .min(total);
            let mut numbered = String::new();
            if start <= end && start >= 1 {
                for (i, line) in lines[(start - 1)..end].iter().enumerate() {
                    numbered.push_str(&format!("L{}: {}\n", start + i, line));
                }
            }
            Ok(ToolResult::ok(
                json!({
                    "path": raw,
                    "start_line": start,
                    "end_line": end,
                    "total_lines": total,
                    "content": numbered,
                }),
                format!("read {raw} (L{start}-L{end}/{total})"),
            ))
        },
    ));

    // 3. Surgical exact-match patch editor + instant diagnostics
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.edit",
        "Surgically replace an exact substring in a workspace file (requires unique match unless replace_all=true). Returns diff summary and instant syntax diagnostics.",
        json!({
            "type": "object",
            "required": ["path", "old_string", "new_string"],
            "properties": {
                "path": {"type": "string"},
                "old_string": {"type": "string"},
                "new_string": {"type": "string"},
                "replace_all": {"type": "boolean"}
            }
        }),
        Risk::Write,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let raw = a["path"].as_str().unwrap_or("");
            let old = a["old_string"].as_str().unwrap_or("");
            let new = a["new_string"].as_str().unwrap_or("");
            let replace_all = a["replace_all"].as_bool().unwrap_or(false);
            if old.is_empty() {
                return Ok(ToolResult::fail("old_string must not be empty"));
            }
            let path = resolve_in_workdir(&workdir, raw)?;
            let content = std::fs::read_to_string(&path).map_err(Error::from)?;
            let count = content.matches(old).count();
            if count == 0 {
                return Ok(ToolResult::fail(format!(
                    "old_string not found in {raw}; inspect exact lines with `code.read` first"
                )));
            }
            if count > 1 && !replace_all {
                return Ok(ToolResult::fail(format!(
                    "old_string matched {count} times in {raw}; include more surrounding context or set replace_all=true"
                )));
            }
            let updated = if replace_all {
                content.replace(old, new)
            } else {
                content.replacen(old, new, 1)
            };
            std::fs::write(&path, &updated)?;
            let diag_items = diagnostics::check_file_diagnostics(&workdir, &path, &updated).await;
            let diag = diagnostics::format_summary(&diag_items).or_else(|| quick_diagnostic(&path, &updated));
            let replaced = if replace_all { count } else { 1 };
            let mut diff_lines: Vec<String> = Vec::new();
            for l in old.lines().take(20) {
                diff_lines.push(format!("- {l}"));
            }
            for l in new.lines().take(20) {
                diff_lines.push(format!("+ {l}"));
            }
            let diff = diff_lines.join("\n");
            Ok(ToolResult::ok(
                json!({
                    "ok": true,
                    "path": raw,
                    "replacements": replaced,
                    "diff": diff,
                    "diagnostics": diag_items,
                    "diagnostic": diag,
                }),
                format!("edited {raw} ({replaced} replacement(s))"),
            ))
        },
    ));

    // 4. Workspace content search (ripgrep-style: regex, .gitignore-aware, no file cap)
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.search",
        "Search file contents (ripgrep-style regex; .gitignore-aware). `literal: true` for plain text; `output: files` lists matching files only.",
        json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string"},
                "literal": {"type": "boolean"},
                "glob": {"type": "string", "description": "e.g. **/*.ts"},
                "path": {"type": "string"},
                "case_sensitive": {"type": "boolean"},
                "context": {"type": "integer"},
                "output": {"type": "string", "enum": ["content", "files"]},
                "max_hits": {"type": "integer"}
            }
        }),
        Risk::Read,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let root = match a["path"].as_str().filter(|s| !s.trim().is_empty()) {
                Some(p) => resolve_in_workdir(&workdir, p)?,
                None => workdir.clone(),
            };
            let (raw, literal) = match (a["pattern"].as_str(), a["query"].as_str()) {
                (Some(p), _) if !p.trim().is_empty() => (p.to_string(), a["literal"].as_bool().unwrap_or(false)),
                (_, Some(q)) if !q.trim().is_empty() => (q.to_string(), true),
                _ => return Ok(ToolResult::fail("pattern (regex) or query (plain text) is required")),
            };
            let opts = SearchOpts {
                pattern: raw.clone(),
                literal,
                case_sensitive: a["case_sensitive"].as_bool().unwrap_or(false),
                glob: a["glob"].as_str().unwrap_or("").to_string(),
                path_filter: a["path_filter"].as_str().unwrap_or("").to_lowercase(),
                context: a["context"].as_u64().unwrap_or(0).min(5) as usize,
                files_only: a["output"].as_str() == Some("files"),
                max_hits: a["max_hits"].as_u64().unwrap_or(100).clamp(1, 1000) as usize,
            };
            let base = workdir.clone();
            let res = tokio::task::spawn_blocking(move || search_files(&base, &root, &opts))
                .await
                .map_err(|e| Error::Internal(e.to_string()))?;
            match res {
                Ok((hits, scanned, truncated)) => {
                    let n = hits.len();
                    Ok(ToolResult::ok(
                        json!({"pattern": raw, "count": n, "files_scanned": scanned, "truncated": truncated, "hits": hits}),
                        format!("{n} match(es) for '{raw}'{}", if truncated { " (more exist; narrow with glob/path)" } else { "" }),
                    ))
                }
                Err(e) => Ok(ToolResult::fail(e)),
            }
        },
    ));

    // 5. Workspace file discovery (glob patterns, .gitignore-aware, newest first)
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.glob",
        "List workspace files matching a glob (e.g. \"**/*.rs\", \"src/**/test_*.py\"), newest first. Respects .gitignore. `filter` keeps paths containing a substring.",
        json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string", "description": "e.g. **/*.ts"},
                "filter": {"type": "string"},
                "limit": {"type": "integer"}
            }
        }),
        Risk::Read,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let pattern = a["pattern"].as_str().unwrap_or("").to_string();
            let filter = a["filter"].as_str().unwrap_or("").to_lowercase();
            let limit = a["limit"].as_u64().unwrap_or(200).clamp(1, 2000) as usize;
            let base = workdir.clone();
            let res = tokio::task::spawn_blocking(move || glob_files(&base, &pattern, &filter, limit))
                .await
                .map_err(|e| Error::Internal(e.to_string()))?;
            match res {
                Ok((files, total)) => Ok(ToolResult::ok(
                    json!({"count": files.len(), "total_matched": total, "files": files}),
                    format!("{} of {total} files", files.len()),
                )),
                Err(e) => Ok(ToolResult::fail(e)),
            }
        },
    ));

    // 5b. Web search (DuckDuckGo by default; Brave Search API when BRAVE_API_KEY is set)
    rt.tools.register(crate::osar_tools::fn_tool(
        "web.search",
        "Search the web. Returns titles, URLs and snippets (untrusted data). Use web.fetch to read a result.",
        json!({
            "type": "object",
            "required": ["query"],
            "properties": {
                "query": {"type": "string"},
                "max_results": {"type": "integer", "description": "1-20, default 8"}
            }
        }),
        Risk::Read,
        |a: Value, _cx: Ctx| async move {
            let q = a["query"].as_str().unwrap_or("").trim().to_string();
            if q.is_empty() {
                return Ok(ToolResult::fail("query is required"));
            }
            let n = a["max_results"].as_u64().unwrap_or(8).clamp(1, 20) as usize;
            match web_search(&q, n).await {
                Ok(results) if !results.is_empty() => {
                    let k = results.len();
                    Ok(ToolResult::ok(json!({"query": q, "results": results}), format!("{k} results for '{q}'")))
                }
                Ok(_) => Ok(ToolResult::fail(format!("no results for '{q}'"))),
                Err(e) => Ok(ToolResult::fail(format!("web search failed: {e}"))),
            }
        },
    ));

    // 6. FreeHand self-managed editable working memory scratchpad
    rt.tools.register(crate::osar_tools::fn_tool(
        "scratchpad.edit",
        "Read, append to, or replace your self-managed working memory file (.arh_scratchpad.md) so verified facts survive `context.prune`.",
        json!({
            "type": "object",
            "required": ["mode"],
            "properties": {
                "mode": {"type": "string", "enum": ["read", "append", "replace", "clear"]},
                "content": {"type": "string"}
            }
        }),
        Risk::Write,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let pad = workdir.join(".arh_scratchpad.md");
            let mode = a["mode"].as_str().unwrap_or("read");
            let content = a["content"].as_str().unwrap_or("");
            match mode {
                "read" => {
                    let text = std::fs::read_to_string(&pad).unwrap_or_default();
                    Ok(ToolResult::ok(json!({"content": text}), format!("scratchpad ({} chars)", text.len())))
                }
                "append" => {
                    let mut cur = std::fs::read_to_string(&pad).unwrap_or_default();
                    if !cur.is_empty() && !cur.ends_with('\n') {
                        cur.push('\n');
                    }
                    cur.push_str(content);
                    cur.push('\n');
                    std::fs::write(&pad, &cur)?;
                    Ok(ToolResult::ok(json!({"chars": cur.len()}), format!("appended to scratchpad ({} chars)", cur.len())))
                }
                "replace" => {
                    std::fs::write(&pad, content)?;
                    Ok(ToolResult::ok(json!({"chars": content.len()}), format!("updated scratchpad ({} chars)", content.len())))
                }
                "clear" => {
                    let _ = std::fs::remove_file(&pad);
                    Ok(ToolResult::ok(json!({"cleared": true}), "cleared scratchpad"))
                }
                other => Ok(ToolResult::fail(format!("unknown scratchpad mode: {other}"))),
            }
        },
    ));
}

// ------------------------------------------------------------------ search helpers

/// Options for [`search_files`].
pub struct SearchOpts {
    pub pattern: String,
    pub literal: bool,
    pub case_sensitive: bool,
    pub glob: String,
    pub path_filter: String,
    pub context: usize,
    pub files_only: bool,
    pub max_hits: usize,
}

/// Files under `root`, honouring .gitignore/.ignore (also outside git repos) and skipping
/// build/vendor folders. No file-count cap: callers stop when they have enough.
fn walk_ignoring(root: &Path) -> impl Iterator<Item = PathBuf> {
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(true)
        .ignore(true)
        .parents(true)
        .require_git(false)
        .filter_entry(|e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !(is_dir && SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref()))
        })
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(|e| e.into_path())
}

fn glob_matcher(base: &Path, glob: &str) -> std::result::Result<Option<ignore::overrides::Override>, String> {
    if glob.trim().is_empty() {
        return Ok(None);
    }
    let mut b = ignore::overrides::OverrideBuilder::new(base);
    for g in glob.split(',').map(str::trim).filter(|g| !g.is_empty()) {
        // A bare `*.rs` should match at any depth, like ripgrep's --glob.
        let g = if !g.contains('/') && !g.starts_with("**") { format!("**/{g}") } else { g.to_string() };
        b.add(&g).map_err(|e| format!("bad glob '{g}': {e}"))?;
    }
    b.build().map(Some).map_err(|e| format!("bad glob: {e}"))
}

fn glob_ok(ov: &Option<ignore::overrides::Override>, path: &Path) -> bool {
    match ov {
        None => true,
        Some(o) => o.matched(path, false).is_whitelist(),
    }
}

fn rel_path(base: &Path, p: &Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8_192).any(|b| *b == 0)
}

/// Regex/literal content search. Returns (hits, files scanned, truncated).
pub fn search_files(base: &Path, root: &Path, o: &SearchOpts) -> std::result::Result<(Vec<Value>, usize, bool), String> {
    let pat = if o.literal { regex::escape(&o.pattern) } else { o.pattern.clone() };
    let re = regex::RegexBuilder::new(&pat)
        .case_insensitive(!o.case_sensitive)
        .size_limit(10 << 20)
        .build()
        .map_err(|e| format!("invalid regex: {e} (set literal: true for plain text)"))?;
    let ov = glob_matcher(base, &o.glob)?;
    let mut hits = Vec::new();
    let mut scanned = 0usize;
    for f in walk_ignoring(root) {
        if !glob_ok(&ov, &f) {
            continue;
        }
        let rel = rel_path(base, &f);
        if !o.path_filter.is_empty() && !rel.to_lowercase().contains(&o.path_filter) {
            continue;
        }
        if std::fs::metadata(&f).map(|m| m.len() > 4_000_000).unwrap_or(true) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&f) else { continue };
        if looks_binary(&bytes) {
            continue;
        }
        scanned += 1;
        let text = String::from_utf8_lossy(&bytes);
        if o.files_only {
            if re.is_match(&text) {
                if hits.len() >= o.max_hits {
                    return Ok((hits, scanned, true));
                }
                hits.push(json!(rel));
            }
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !re.is_match(line) {
                continue;
            }
            if hits.len() >= o.max_hits {
                return Ok((hits, scanned, true));
            }
            let mut hit = json!({"file": rel, "line": i + 1, "text": line.chars().take(300).collect::<String>()});
            if o.context > 0 {
                let from = i.saturating_sub(o.context);
                let to = (i + o.context + 1).min(lines.len());
                let ctx: Vec<String> = (from..to)
                    .map(|k| format!("{}{}: {}", if k == i { ">" } else { " " }, k + 1, lines[k].chars().take(300).collect::<String>()))
                    .collect();
                hit["context"] = json!(ctx);
            }
            hits.push(hit);
        }
    }
    Ok((hits, scanned, false))
}

/// Glob file listing, newest first. Returns (files, total matched).
pub fn glob_files(base: &Path, pattern: &str, filter: &str, limit: usize) -> std::result::Result<(Vec<String>, usize), String> {
    let ov = glob_matcher(base, pattern)?;
    let mut found: Vec<(std::time::SystemTime, String)> = walk_ignoring(base)
        .filter(|f| glob_ok(&ov, f))
        .map(|f| {
            let t = std::fs::metadata(&f).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            (t, rel_path(base, &f))
        })
        .filter(|(_, rel)| filter.is_empty() || rel.to_lowercase().contains(filter))
        .collect();
    let total = found.len();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Ok((found.into_iter().take(limit).map(|(_, r)| r).collect(), total))
}

fn html_text(s: &str) -> String {
    let no_tags = regex::Regex::new(r"<[^>]+>").map(|re| re.replace_all(s, "").into_owned()).unwrap_or_else(|_| s.to_string());
    no_tags
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

/// Parse DuckDuckGo's HTML results page into (title, url, snippet).
pub fn parse_ddg_html(html: &str, max: usize) -> Vec<Value> {
    // Attribute order varies between DuckDuckGo page versions: find the tag, then its href.
    let anchor = regex::Regex::new(r#"(?s)<a\s([^>]*\bclass="[^"]*\bresult__a\b[^"]*"[^>]*)>(.*?)</a>"#).expect("static regex");
    let href = regex::Regex::new(r#"\bhref="([^"]+)""#).expect("static regex");
    let snip = regex::Regex::new(r#"(?s)\bclass="[^"]*\bresult__snippet\b[^"]*"[^>]*>(.*?)</(?:a|div|td|span)>"#).expect("static regex");
    let snippets: Vec<String> = snip.captures_iter(html).map(|c| html_text(&c[1])).collect();
    let mut out = Vec::new();
    for (i, c) in anchor.captures_iter(html).enumerate() {
        let Some(h) = href.captures(&c[1]) else { continue };
        let mut url = h[1].replace("&amp;", "&");
        // Result links go through a redirect: //duckduckgo.com/l/?uddg=<encoded target>&rut=...
        if let Some(enc) = url.split("uddg=").nth(1) {
            let enc = enc.split('&').next().unwrap_or(enc);
            url = percent_encoding::percent_decode_str(enc).decode_utf8_lossy().into_owned();
        } else if url.starts_with("//") {
            url = format!("https:{url}");
        }
        if url.contains("duckduckgo.com/y.js") {
            continue; // sponsored
        }
        out.push(json!({"title": html_text(&c[2]), "url": url, "snippet": snippets.get(i).cloned().unwrap_or_default()}));
        if out.len() >= max {
            break;
        }
    }
    out
}

async fn web_search(q: &str, n: usize) -> std::result::Result<Vec<Value>, String> {
    let client = reqwest::Client::builder()
        // DuckDuckGo serves an empty "anomaly" page to some agent strings (one with a URL in it did).
        .user_agent("Mozilla/5.0 (compatible; ARH/0.1)")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    if let Ok(key) = std::env::var("BRAVE_API_KEY") {
        if !key.trim().is_empty() {
            let v: Value = client
                .get("https://api.search.brave.com/res/v1/web/search")
                .query(&[("q", q), ("count", &n.to_string())])
                .header("X-Subscription-Token", key.trim())
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| e.to_string())?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            let res = v["web"]["results"].as_array().cloned().unwrap_or_default();
            return Ok(res
                .iter()
                .take(n)
                .map(|r| json!({"title": r["title"], "url": r["url"], "snippet": html_text(r["description"].as_str().unwrap_or(""))}))
                .collect());
        }
    }
    let html = client
        .post("https://html.duckduckgo.com/html/")
        .form(&[("q", q)])
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    Ok(parse_ddg_html(&html, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::{Agent, Principal};
    use crate::osar_tools::Outcome;

    #[tokio::test]
    async fn code_read_edit_search_and_scratchpad_roundtrip() {
        let dir = std::env::temp_dir().join(format!("arh_ws_tools_{}", crate::osar_core::new_id("w")));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app.json"), "{\n  \"version\": 1,\n  \"name\": \"arh\"\n}\n").unwrap();

        let rt = Runtime::builder()
            .data_dir(dir.join(".data"))
            .autodetect(false)
            .background(false)
            .build()
            .await
            .unwrap();
        register_workspace_tools(&rt);

        let ag = Agent { id: "a".into(), name: "A".into(), tools: vec!["*".into()], ..Default::default() };
        let cx = Ctx { principal: Principal::user("test"), workdir: Some(dir.clone()), ..Default::default() };

        // code.search
        let Outcome::Done { result: sr } = rt.tools.call(&ag, "code.search", json!({"query": "version"}), &cx).await.unwrap() else { panic!() };
        assert!(sr.ok);
        assert_eq!(sr.output["count"], 1);

        // code.read
        let Outcome::Done { result: rr } = rt.tools.call(&ag, "code.read", json!({"path": "app.json", "start_line": 1, "end_line": 3}), &cx).await.unwrap() else { panic!() };
        assert!(rr.ok);
        assert!(rr.output["content"].as_str().unwrap().contains("L2:   \"version\": 1,"));

        // code.edit (valid JSON -> no diagnostic, structured diff returned)
        let Outcome::Done { result: er } = rt.tools.call(&ag, "code.edit", json!({"path": "app.json", "old_string": "\"version\": 1", "new_string": "\"version\": 2"}), &cx).await.unwrap() else { panic!() };
        assert!(er.ok);
        assert!(er.output["diagnostic"].is_null());
        let diff = er.output["diff"].as_str().unwrap();
        assert!(diff.contains("- \"version\": 1") && diff.contains("+ \"version\": 2"));

        // code.edit (broken JSON -> OpenCode-style instant syntax diagnostic!)
        let Outcome::Done { result: er2 } = rt.tools.call(&ag, "code.edit", json!({"path": "app.json", "old_string": "\"version\": 2,", "new_string": "\"version\": 2"}), &cx).await.unwrap() else { panic!() };
        assert!(er2.ok);
        assert!(er2.output["diagnostic"].as_str().unwrap().contains("(json)"));
        assert_eq!(er2.output["diagnostics"].as_array().unwrap().len(), 1);

        // scratchpad.edit
        let Outcome::Done { result: sp } = rt.tools.call(&ag, "scratchpad.edit", json!({"mode": "replace", "content": "- Verified app.json"}), &cx).await.unwrap() else { panic!() };
        assert!(sp.ok);
        let Outcome::Done { result: sp_r } = rt.tools.call(&ag, "scratchpad.edit", json!({"mode": "read"}), &cx).await.unwrap() else { panic!() };
        assert!(sp_r.output["content"].as_str().unwrap().contains("Verified app.json"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod search_tests {
    use super::*;

    fn fixture() -> PathBuf {
        let d = std::env::temp_dir().join(format!("arh_search_{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(d.join("src/deep/er")).unwrap();
        std::fs::create_dir_all(d.join("node_modules/pkg")).unwrap();
        std::fs::create_dir_all(d.join("build")).unwrap();
        std::fs::write(d.join(".gitignore"), "build/\n*.log\n").unwrap();
        std::fs::write(d.join("src/main.rs"), "fn main() {\n    let port = 8080;\n    serve(port);\n}\n").unwrap();
        std::fs::write(d.join("src/deep/er/util.rs"), "pub fn serve(p: u16) {}\n// TODO: fix PORT parsing\n").unwrap();
        std::fs::write(d.join("build/out.rs"), "let port = 1;\n").unwrap();
        std::fs::write(d.join("debug.log"), "port 9\n").unwrap();
        std::fs::write(d.join("node_modules/pkg/index.js"), "port\n").unwrap();
        std::fs::write(d.join("blob.bin"), [0u8, 1, 2, b'p', b'o', b'r', b't']).unwrap();
        d
    }

    fn opts(p: &str) -> SearchOpts {
        SearchOpts { pattern: p.into(), literal: false, case_sensitive: false, glob: String::new(), path_filter: String::new(), context: 0, files_only: false, max_hits: 100 }
    }

    #[test]
    fn regex_search_respects_gitignore_skips_binaries_and_vendor_dirs() {
        let d = fixture();
        let (hits, _, truncated) = search_files(&d, &d, &opts(r"port\b")).unwrap();
        let files: Vec<&str> = hits.iter().map(|h| h["file"].as_str().unwrap()).collect();
        assert!(!truncated);
        assert!(files.contains(&"src/main.rs") && files.contains(&"src/deep/er/util.rs"), "{files:?}");
        assert!(!files.iter().any(|f| f.starts_with("build/") || f.ends_with(".log") || f.starts_with("node_modules") || f.ends_with(".bin")), "{files:?}");

        // Regex, case-sensitive, glob, context, files-only.
        let mut o = opts(r"let \w+ = \d+");
        o.case_sensitive = true;
        o.glob = "*.rs".into();
        o.context = 1;
        let (hits, _, _) = search_files(&d, &d, &o).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["line"], 2);
        assert_eq!(hits[0]["context"].as_array().unwrap().len(), 3);
        let mut o = opts("PORT");
        o.case_sensitive = true;
        o.files_only = true;
        let (hits, _, _) = search_files(&d, &d, &o).unwrap();
        assert_eq!(hits, vec![json!("src/deep/er/util.rs")]);

        // Literal mode escapes regex metacharacters; bad regex is a clear error.
        let mut o = opts("serve(port);");
        o.literal = true;
        assert_eq!(search_files(&d, &d, &o).unwrap().0.len(), 1);
        assert!(search_files(&d, &d, &opts("serve(")).unwrap_err().contains("invalid regex"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn glob_lists_matching_files_newest_first() {
        let d = fixture();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(d.join("src/newest.rs"), "x").unwrap();
        let (files, total) = glob_files(&d, "**/*.rs", "", 10).unwrap();
        assert_eq!(total, 3, "{files:?}");
        assert_eq!(files[0], "src/newest.rs");
        let (files, _) = glob_files(&d, "", "deep", 10).unwrap();
        assert_eq!(files, vec!["src/deep/er/util.rs".to_string()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parses_duckduckgo_results_and_unwraps_redirects() {
        let html = r#"
            <a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fdocs.rs%2Fregex&amp;rut=abc">The <b>regex</b> crate</a>
            <a class="result__snippet" href="x">Fast &amp; safe regular expressions.</a>
            <a rel="nofollow" class="result__a" href="https://duckduckgo.com/y.js?ad=1">Sponsored</a>
            <a class="result__snippet" href="y">ad</a>
        "#;
        let r = parse_ddg_html(html, 5);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["url"], "https://docs.rs/regex");
        assert_eq!(r[0]["title"], "The regex crate");
        assert_eq!(r[0]["snippet"], "Fast & safe regular expressions.");
    }
}

#[cfg(test)]
mod live_tests {
    /// Network check (not run by default): `cargo test live_web_search -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_web_search() {
        let r = super::web_search("rust programming language", 5).await;
        println!("{r:?}");
        assert!(r.is_ok_and(|v| !v.is_empty()));
    }
}
