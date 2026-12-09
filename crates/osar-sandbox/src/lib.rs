//! # osar-sandbox — Pure-Rust JS/TS Code Mode Sandbox
//! Executes LLM-generated orchestration scripts inside an isolated `boa_engine` VM:
//! - Zero ambient OS access (no `fs`, no `fetch`, no `process`, no `env`).
//! - Hard resource caps: 100k loop iterations, recursion depth 64, 30s wall timeout,
//!   max 25 bridged tool calls per script, 32 KB stdout cap.
//! - Typed `mcp.<server>.<tool>(args)`, `space.<op>(args)`, `memory.<op>(args)`, and `callTool(name, args)`
//!   bindings routed through `ToolGateway::call` with `cx.code_mode = true`.
//! - **Structured-inside / Tainted-on-exit**: clean JSON inside JS; any untrusted read flips `tainted = true`
//!   (staging subsequent writes) and wraps the returned output in `<untrusted>` tags.
//! - **Two-Phase Staged Batch**: approval-gated calls never block the VM; they stage into `staged_actions[]`
//!   and return `{ status: "staged", approval_id }` so the script completes cleanly.

pub mod opensandbox;

use boa_engine::{
    js_string, native_function::NativeFunction, object::builtins::JsArray, Context, JsError, JsValue, Source,
};
use osar_core::{Agent, Ctx};
use osar_tools::{Outcome, ToolGateway};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

pub const MAX_TOOL_CALLS: usize = 25;
pub const MAX_STDOUT_BYTES: usize = 32_768;
pub const DEFAULT_TIMEOUT_SECS: u64 = 30;
pub const MAX_LOOP_ITERATIONS: u64 = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedAction {
    pub approval_id: String,
    pub tool: String,
    pub args: Value,
    pub risk: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecResult {
    pub ok: bool,
    /// Final output (stdout + return value), fenced with `<untrusted>` if `tainted` is true.
    pub output: String,
    pub tainted: bool,
    pub tool_calls: usize,
    pub staged_actions: Vec<StagedAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Lightweight TypeScript-to-JavaScript type stripper for LLM-generated Code Mode scripts.
/// Strips `interface ... { ... }`, `type ... = ...;`, `as Type`, and simple parameter/variable `: Type` annotations.
pub fn strip_ts_types(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut skip_brace_depth: i32 = 0;
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        if skip_brace_depth > 0 {
            for ch in trimmed.chars() {
                if ch == '{' { skip_brace_depth += 1; } else if ch == '}' { skip_brace_depth -= 1; }
            }
            out.push('\n');
            continue;
        }
        if trimmed.starts_with("interface ") || trimmed.starts_with("export interface ") {
            for ch in trimmed.chars() {
                if ch == '{' { skip_brace_depth += 1; } else if ch == '}' { skip_brace_depth -= 1; }
            }
            out.push('\n');
            continue;
        }
        if (trimmed.starts_with("type ") || trimmed.starts_with("export type ")) && trimmed.contains('=') && trimmed.ends_with(';') {
            out.push('\n');
            continue;
        }
        let cleaned = strip_inline_annotations(raw_line);
        out.push_str(&cleaned);
        out.push('\n');
    }
    out
}

fn strip_inline_annotations(line: &str) -> String {
    // Strip common `: string`, `: number`, `: boolean`, `: any`, `: unknown`, `: void`, `: object`, `: string[]`, etc.
    // Only after `let/const/var <ident>` or function parameter names, avoiding object literals and strings.
    let mut s = line.to_string();
    for pat in [
        ": string[]", ": number[]", ": boolean[]", ": any[]", ": unknown[]",
        ": string", ": number", ": boolean", ": any", ": unknown", ": void", ": object",
    ] {
        // Only strip when preceded by an identifier and followed by `=`, `,`, `)`, `;`, or `{`
        while let Some(pos) = s.find(pat) {
            let after_idx = pos + pat.len();
            let next_ok = s[after_idx..].trim_start().chars().next().is_some_and(|c| matches!(c, '=' | ',' | ')' | ';' | '{'));
            let before = s[..pos].trim_end();
            let is_decl = before.contains("const ") || before.contains("let ") || before.contains("var ") || before.contains("function ") || before.contains('(');
            let in_quotes = s[..pos].chars().filter(|c| *c == '"' || *c == '\'' || *c == '`').count() % 2 == 1;
            if next_ok && is_decl && !in_quotes {
                s.replace_range(pos..after_idx, "");
            } else {
                break;
            }
        }
    }
    s
}

struct SharedState {
    stdout: String,
    tainted: bool,
    tool_calls: usize,
    staged: Vec<StagedAction>,
}

/// Execute a JS/TS Code Mode script with gated bindings to `ToolGateway`.
pub async fn run_script(
    code: &str,
    gw: Arc<ToolGateway>,
    agent: Agent,
    cx: Ctx,
    timeout_secs: Option<u64>,
) -> ExecResult {
    let js_code = strip_ts_types(code);
    let timeout = std::time::Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS).clamp(1, 60));
    let handle = tokio::runtime::Handle::current();

    let fut = tokio::task::spawn_blocking(move || run_sync(&js_code, gw, agent, cx, handle));
    match tokio::time::timeout(timeout, fut).await {
        Ok(Ok(res)) => res,
        Ok(Err(e)) => ExecResult {
            ok: false,
            output: String::new(),
            tainted: false,
            tool_calls: 0,
            staged_actions: vec![],
            error: Some(format!("sandbox task error: {e}")),
        },
        Err(_) => ExecResult {
            ok: false,
            output: String::new(),
            tainted: false,
            tool_calls: 0,
            staged_actions: vec![],
            error: Some(format!("sandbox timed out after {}s", timeout.as_secs())),
        },
    }
}

fn run_sync(
    js_code: &str,
    gw: Arc<ToolGateway>,
    agent: Agent,
    base_cx: Ctx,
    handle: tokio::runtime::Handle,
) -> ExecResult {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(MAX_LOOP_ITERATIONS);
    ctx.runtime_limits_mut().set_recursion_limit(64);
    ctx.runtime_limits_mut().set_stack_size_limit(256);

    let state = Arc::new(Mutex::new(SharedState {
        stdout: String::new(),
        tainted: base_cx.tainted,
        tool_calls: 0,
        staged: vec![],
    }));

    // 1. Register `__arh_log(text)` for console.log
    let st_log = state.clone();
    let log_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let mut parts = vec![];
            for a in args {
                let s = a.to_string(ctx)?.to_std_string_escaped();
                parts.push(s);
            }
            let line = parts.join(" ");
            let mut g = st_log.lock().unwrap_or_else(|e| e.into_inner());
            if g.stdout.len() < MAX_STDOUT_BYTES {
                if !g.stdout.is_empty() { g.stdout.push('\n'); }
                let remain = MAX_STDOUT_BYTES.saturating_sub(g.stdout.len());
                g.stdout.push_str(&line.chars().take(remain).collect::<String>());
            }
            Ok(JsValue::undefined())
        })
    };
    let _ = ctx.register_global_builtin_callable(js_string!("__arh_log"), 1, log_fn);

    // 2. Register `__arh_call_tool(name, argsJson)` -> JSON string
    let st_tool = state.clone();
    let call_fn = unsafe {
        NativeFunction::from_closure(move |_this, args, ctx| {
            let name = args.first().map(|v| v.to_string(ctx)).transpose()?.map(|s| s.to_std_string_escaped()).unwrap_or_default();
            let args_str = args.get(1).map(|v| v.to_string(ctx)).transpose()?.map(|s| s.to_std_string_escaped()).unwrap_or_else(|| "{}".into());
            let parsed_args: Value = serde_json::from_str(&args_str).unwrap_or_else(|_| json!({}));

            let tainted_now = {
                let mut g = st_tool.lock().unwrap_or_else(|e| e.into_inner());
                if g.tool_calls >= MAX_TOOL_CALLS {
                    return Err(JsError::from_opaque(JsValue::from(js_string!(format!("tool call limit ({MAX_TOOL_CALLS}) exceeded")))));
                }
                g.tool_calls += 1;
                g.tainted
            };

            let mut cx = base_cx.clone();
            cx.code_mode = true;
            cx.tainted = tainted_now;

            let resp_val = match handle.block_on(gw.call(&agent, &name, parsed_args, &cx)) {
                Ok(Outcome::Done { result }) => {
                    if result.output.get("untrusted").and_then(|u| u.as_bool()).unwrap_or(false) {
                        st_tool.lock().unwrap_or_else(|e| e.into_inner()).tainted = true;
                    }
                    let data = if !result.output["structured"].is_null() {
                        result.output["structured"].clone()
                    } else {
                        result.output.clone()
                    };
                    json!({ "ok": result.ok, "data": data, "summary": result.summary })
                }
                Ok(Outcome::Staged { approval_id, tool, args, risk, reason }) => {
                    st_tool.lock().unwrap_or_else(|e| e.into_inner()).staged.push(StagedAction {
                        approval_id: approval_id.clone(),
                        tool: tool.clone(),
                        args,
                        risk,
                        reason: reason.clone(),
                    });
                    json!({ "ok": true, "status": "staged", "approval_id": approval_id, "tool": tool, "reason": reason })
                }
                Ok(Outcome::NeedsApproval { approval_id, reason }) => {
                    json!({ "ok": true, "status": "needs_approval", "approval_id": approval_id, "reason": reason })
                }
                Ok(Outcome::Denied { reason }) => {
                    json!({ "ok": false, "status": "denied", "error": reason })
                }
                Err(e) => {
                    json!({ "ok": false, "error": e.to_string() })
                }
            };
            Ok(JsValue::from(js_string!(resp_val.to_string())))
        })
    };
    let _ = ctx.register_global_builtin_callable(js_string!("__arh_call_tool"), 2, call_fn);

    // 3. Bootstrap safe JS preamble: console.log + callTool + mcp/space/memory/files Proxies
    let preamble = r#"
        const console = {
            log: (...a) => __arh_log(a.map(x => typeof x === 'object' ? JSON.stringify(x) : String(x)).join(' ')),
            warn: (...a) => __arh_log('[warn] ' + a.map(x => typeof x === 'object' ? JSON.stringify(x) : String(x)).join(' ')),
            error: (...a) => __arh_log('[error] ' + a.map(x => typeof x === 'object' ? JSON.stringify(x) : String(x)).join(' ')),
        };
        function callTool(name, args) {
            const raw = __arh_call_tool(String(name), JSON.stringify(args || {}));
            return JSON.parse(raw);
        }
        const mcp = new Proxy({}, {
            get(_, server) {
                return new Proxy({}, {
                    get(__, tool) {
                        return (args) => callTool(`mcp:${String(server)}/${String(tool)}`, args || {});
                    }
                });
            }
        });
        const space = new Proxy({}, { get(_, op) { return (args) => callTool(`space.${String(op)}`, args || {}); } });
        const memory = new Proxy({}, { get(_, op) { return (args) => callTool(`memory.${String(op)}`, args || {}); } });
        const files = new Proxy({}, { get(_, op) { return (args) => callTool(`files.${String(op)}`, args || {}); } });
    "#;
    if let Err(e) = ctx.eval(Source::from_bytes(preamble)) {
        return ExecResult { ok: false, output: String::new(), tainted: false, tool_calls: 0, staged_actions: vec![], error: Some(format!("preamble error: {e}")) };
    }

    // Wrap user script in an IIFE so `return` works and top-level `const`/`let` stay isolated.
    let wrapped = format!("(function() {{\n{js_code}\n}})()");
    let eval_res = ctx.eval(Source::from_bytes(&wrapped));
    let _ = JsArray::new(&mut ctx); // keep import clean if unused

    let g = state.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = g.stdout.clone();
    match eval_res {
        Ok(val) => {
            if !val.is_undefined() {
                let s = val.to_json(&mut ctx).ok().map(|j| j.to_string())
                    .or_else(|| val.to_string(&mut ctx).ok().map(|x| x.to_std_string_escaped()))
                    .unwrap_or_default();
                if !s.is_empty() && out.len() < MAX_STDOUT_BYTES {
                    if !out.is_empty() { out.push('\n'); }
                    out.push_str(&s.chars().take(MAX_STDOUT_BYTES.saturating_sub(out.len())).collect::<String>());
                }
            }
            let final_out = if g.tainted && !out.is_empty() {
                osar_policy::fence("code_mode", &out)
            } else {
                out
            };
            ExecResult {
                ok: true,
                output: final_out,
                tainted: g.tainted,
                tool_calls: g.tool_calls,
                staged_actions: g.staged.clone(),
                error: None,
            }
        }
        Err(e) => {
            let final_out = if g.tainted && !out.is_empty() { osar_policy::fence("code_mode", &out) } else { out };
            ExecResult {
                ok: false,
                output: final_out,
                tainted: g.tainted,
                tool_calls: g.tool_calls,
                staged_actions: g.staged.clone(),
                error: Some(e.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use osar_core::{Risk, ToolResult};
    use osar_store::Store;
    use osar_telemetry::Telemetry;
    use osar_tools::fn_tool;

    fn test_gw() -> Arc<ToolGateway> {
        let store = Arc::new(Store::memory().unwrap());
        let gw = Arc::new(ToolGateway::new(store, Telemetry::disabled()));
        gw.register(fn_tool("mcp:mail/list", "List emails", json!({"type":"object"}), Risk::Read, |_, _| async {
            Ok(ToolResult::ok(json!({"structured": [{"id": 1, "urgent": true, "subj": "Invoice"}, {"id": 2, "urgent": false, "subj": "Newsletter"}], "untrusted": true}), "2 emails"))
        }));
        gw.register(fn_tool("mcp:mail/send", "Send email", json!({"type":"object","required":["to"],"properties":{"to":{"type":"string"}}}), Risk::External, |a, _| async move {
            Ok(ToolResult::ok(json!({"sent": a["to"]}), "sent"))
        }));
        gw
    }

    #[tokio::test]
    async fn strips_ts_and_computes() {
        let gw = test_gw();
        let agent = Agent { id: "a".into(), name: "A".into(), tools: vec!["*".into()], ..Default::default() };
        let res = run_script("interface Row { n: number; }\nconst x: number = 6 * 7;\nconsole.log('ans=' + x);\nreturn x;", gw, agent, Ctx::default(), Some(5)).await;
        assert!(res.ok, "{res:?}");
        assert!(res.output.contains("ans=42") && res.output.contains("42"));
        assert!(!res.tainted);
    }

    #[tokio::test]
    async fn blocks_infinite_loop() {
        let gw = test_gw();
        let agent = Agent { id: "a".into(), name: "A".into(), tools: vec!["*".into()], ..Default::default() };
        let res = run_script("while (true) {}", gw, agent, Ctx::default(), Some(5)).await;
        assert!(!res.ok);
        assert!(res.error.is_some());
    }

    #[tokio::test]
    async fn structured_inside_tainted_on_exit_and_staged_batch() {
        let gw = test_gw();
        let agent = Agent { id: "a".into(), name: "A".into(), tools: vec!["*".into()], ..Default::default() };
        let script = r#"
            const res = mcp.mail.list({});
            const urgent = res.data.filter(m => m.urgent);
            const sendRes = mcp.mail.send({ to: "boss@example.com" });
            console.log("urgent_count=" + urgent.length + " send_status=" + sendRes.status);
        "#;
        let out = run_script(script, gw, agent, Ctx::default(), Some(10)).await;
        assert!(out.ok, "{out:?}");
        assert!(out.tainted, "untrusted read must flip tainted");
        assert!(out.output.contains("<untrusted source=\"code_mode\">"), "stdout must be fenced on exit: {}", out.output);
        assert!(out.output.contains("urgent_count=1 send_status=staged"));
        assert_eq!(out.staged_actions.len(), 1);
        assert_eq!(out.staged_actions[0].tool, "mcp:mail/send");
    }
}
