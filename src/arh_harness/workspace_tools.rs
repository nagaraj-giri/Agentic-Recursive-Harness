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
use crate::arh_harness::diagnostics;
use crate::arh_harness::shell_session::ShellSessionPool;
use crate::osar_core::{Ctx, Error, Result, Risk, ToolResult};
use crate::osar_runtime::Runtime;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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

fn walk_files(root: &Path, out: &mut Vec<PathBuf>, max_files: usize) {
    if out.len() >= max_files {
        return;
    }
    let Ok(rd) = std::fs::read_dir(root) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if out.len() >= max_files {
            break;
        }
        if p.is_dir() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if SKIP_DIRS.contains(&name) {
                continue;
            }
            walk_files(&p, out, max_files);
        } else if p.is_file() {
            out.push(p);
        }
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

/// Register the full ARH coding & FreeHand terminal toolset onto `rt`.
pub fn register_workspace_tools(rt: &Arc<Runtime>) {
    let shell_pool = ShellSessionPool::new();
    // 1. FreeHand dynamic-timeout shell execution (stateful per session/tab when job_id/trace_id set)
    let pool_for_shell = shell_pool.clone();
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
            async move {
            let cmd_str = a["command"].as_str().unwrap_or("").trim();
            if cmd_str.is_empty() {
                return Ok(ToolResult::fail("command is required"));
            }
            let workdir = workdir_of(&cx)?;
            if a["background"].as_bool().unwrap_or(false) {
                return Ok(spawn_background(&workdir, cmd_str));
            }
            // FreeHand: the model owns its timeouts. 3600s still bounds a runaway command.
            let timeout_secs = a["timeout_secs"].as_u64().unwrap_or(60).clamp(1, MAX_SHELL_TIMEOUT_SECS);

            // Use stateful persistent shell when a session/job id is attached to Ctx
            let session_key = cx
                .principal
                .job_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .or_else(|| (!cx.trace_id.is_empty()).then_some(cx.trace_id.as_str()));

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

    // 4. Fast recursive workspace search
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.search",
        "Search workspace files for a case-insensitive substring (skips .git, target, node_modules). Returns file:line: snippet matches.",
        json!({
            "type": "object",
            "required": ["query"],
            "properties": {
                "query": {"type": "string"},
                "path_filter": {"type": "string", "description": "Optional substring filter on relative path (e.g. '.rs' or 'src/')"},
                "max_hits": {"type": "integer"}
            }
        }),
        Risk::Read,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let q = a["query"].as_str().unwrap_or("").trim();
            if q.is_empty() {
                return Ok(ToolResult::fail("query is required"));
            }
            let q_lower = q.to_lowercase();
            let filter = a["path_filter"].as_str().unwrap_or("").to_lowercase();
            let max_hits = a["max_hits"].as_u64().unwrap_or(50).min(200) as usize;

            let mut files = Vec::new();
            walk_files(&workdir, &mut files, 4000);
            let mut hits = Vec::new();
            for f in files {
                if hits.len() >= max_hits {
                    break;
                }
                let rel = f
                    .strip_prefix(&workdir)
                    .unwrap_or(&f)
                    .to_string_lossy()
                    .replace('\\', "/");
                if !filter.is_empty() && !rel.to_lowercase().contains(&filter) {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(&f) else { continue };
                if meta.len() > 1_000_000 {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&f) else { continue };
                for (idx, line) in text.lines().enumerate() {
                    if line.to_lowercase().contains(&q_lower) {
                        hits.push(json!({
                            "file": rel,
                            "line": idx + 1,
                            "text": line.chars().take(200).collect::<String>(),
                        }));
                        if hits.len() >= max_hits {
                            break;
                        }
                    }
                }
            }
            Ok(ToolResult::ok(
                json!({"query": q, "count": hits.len(), "hits": hits}),
                format!("{} matches for '{q}'", hits.len()),
            ))
        },
    ));

    // 5. Fast workspace file discovery
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.glob",
        "List files in the workspace (skips .git, target, node_modules), optionally filtered by substring or extension.",
        json!({
            "type": "object",
            "properties": {
                "filter": {"type": "string", "description": "Optional path/extension substring (e.g. '.rs', 'src/')"},
                "limit": {"type": "integer"}
            }
        }),
        Risk::Read,
        |a: Value, cx: Ctx| async move {
            let workdir = workdir_of(&cx)?;
            let filter = a["filter"].as_str().unwrap_or("").to_lowercase();
            let limit = a["limit"].as_u64().unwrap_or(150).min(500) as usize;
            let mut files = Vec::new();
            walk_files(&workdir, &mut files, 4000);
            let matched: Vec<String> = files
                .into_iter()
                .map(|f| f.strip_prefix(&workdir).unwrap_or(&f).to_string_lossy().replace('\\', "/"))
                .filter(|rel| filter.is_empty() || rel.to_lowercase().contains(&filter))
                .take(limit)
                .collect();
            Ok(ToolResult::ok(
                json!({"count": matched.len(), "files": matched}),
                format!("{} files", matched.len()),
            ))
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
