//! Built-in ARH harness tools wired onto OSAR Runtime:
//! - `code.exec`: Pure-Rust Boa JS/TS Code Mode sandbox (`osar-sandbox`) with gated tool bindings
//!   and two-phase staged approvals.
//! - `sandbox.run`: Tier 2 OpenSandbox remote container execution (`osar-sandbox::opensandbox`).
//! - `memory.*`: Local temporal knowledge graph tools (`arh-memory`) + `ArhMemoryAdapter` for OSAR.
use async_trait::async_trait;
use crate::osar_core::{Agent, Ctx, Risk, ToolResult};
use crate::osar_runtime::Runtime;
use serde_json::{json, Value};
use std::sync::Arc;

/// Adapter bridging `crate::arh_memory::MemoryEngine` into `crate::osar_memory::Memory` so both
/// autonomous OSAR jobs and interactive ARH sessions share ONE temporal knowledge graph.
pub struct ArhMemoryAdapter(pub Arc<crate::arh_memory::MemoryEngine>);

#[async_trait]
impl crate::osar_memory::Memory for ArhMemoryAdapter {
    fn name(&self) -> &str {
        "arh-memory"
    }

    async fn remember(&self, text: &str, _cx: &Ctx) -> crate::osar_core::Result<()> {
        self.0
            .add(
                "local",
                crate::arh_memory::Kind::Episode,
                text,
                crate::arh_memory::AddOpts {
                    importance: Some(0.6),
                    significance: Some(0.7),
                    ..Default::default()
                },
            )
            .await
            .map(|_| ())
            .map_err(|e| crate::osar_core::Error::Internal(e.to_string()))
    }

    async fn recall(&self, query: &str, _cx: &Ctx) -> crate::osar_core::Result<Vec<String>> {
        let hits = self
            .0
            .search("local", query, 6, false)
            .await
            .map_err(|e| crate::osar_core::Error::Internal(e.to_string()))?;
        Ok(hits
            .into_iter()
            .map(|h| format!("[{}] {}", h.node.kind.as_str(), h.node.text))
            .collect())
    }
}

/// Register `code.exec` (Boa JS/TS Code Mode VM) and `sandbox.run` (Tier 2 OpenSandbox) on `rt`.
pub fn register_codemode_tools(rt: &Arc<Runtime>) {
    let rt_exec = rt.clone();
    rt.tools.register(crate::osar_tools::fn_tool(
        "code.exec",
        "Run a sandboxed JS/TS Code Mode script with gated mcp.<server>.<tool>(args), space.*, memory.*, files.* bindings. Approval-gated calls stage cleanly into staged_actions[].",
        json!({
            "type": "object",
            "required": ["code"],
            "properties": {
                "code": {"type": "string"},
                "timeout_secs": {"type": "integer"}
            }
        }),
        Risk::Write,
        move |a: Value, cx: Ctx| {
            let rt_c = rt_exec.clone();
            async move {
                let code = a["code"].as_str().unwrap_or("");
                let timeout = a["timeout_secs"].as_u64();
                let ag = cx
                    .principal
                    .agent_id
                    .as_deref()
                    .and_then(|id| rt_c.store.agent(id).ok())
                    .unwrap_or_else(|| Agent {
                        id: "arh-code".into(),
                        name: "CodeMode".into(),
                        tools: vec!["*".into()],
                        ..Default::default()
                    });
                let res = crate::osar_sandbox::run_script(code, rt_c.tools.clone(), ag, cx, timeout).await;
                let summary = if res.ok {
                    format!(
                        "code.exec ok ({} tool calls, {} staged)",
                        res.tool_calls,
                        res.staged_actions.len()
                    )
                } else {
                    res.error.clone().unwrap_or_else(|| "code.exec failed".into())
                };
                Ok(ToolResult {
                    ok: res.ok,
                    output: json!({
                        "output": res.output,
                        "tainted": res.tainted,
                        "untrusted": res.tainted,
                        "tool_calls": res.tool_calls,
                        "staged_actions": res.staged_actions,
                        "error": res.error
                    }),
                    summary,
                })
            }
        },
    ));

    rt.tools.register(crate::osar_tools::fn_tool(
        "sandbox.run",
        "Run a shell or Python command inside an isolated OpenSandbox container (Tier 2 sandbox; requires local opensandbox-server or OPENSANDBOX_URL).",
        json!({
            "type": "object",
            "required": ["command"],
            "properties": {
                "command": {"type": "string"},
                "image": {"type": "string"},
                "timeout_secs": {"type": "integer"}
            }
        }),
        Risk::External,
        |a: Value, _cx: Ctx| async move {
            let cmd = a["command"].as_str().unwrap_or("");
            let img = a["image"].as_str();
            let t = a["timeout_secs"].as_u64().unwrap_or(60);
            let client = crate::osar_sandbox::opensandbox::OpenSandboxClient::new(
                crate::osar_sandbox::opensandbox::OpenSandboxConfig::default(),
            );
            let res = client.run_ephemeral(img, cmd, t).await;
            let summary = if res.ok {
                format!("sandbox exit 0 ({} bytes stdout)", res.stdout.len())
            } else {
                res.error
                    .clone()
                    .unwrap_or_else(|| format!("exit {}", res.exit_code))
            };
            Ok(ToolResult {
                ok: res.ok,
                output: json!(res),
                summary,
            })
        },
    ));
}

/// Register local temporal memory tools (`memory.remember`, `memory.recall`, `memory.profile`) on `rt`.
pub fn register_memory_tools(rt: &Arc<Runtime>, mem: Arc<crate::arh_memory::MemoryEngine>) {
    let m1 = mem.clone();
    rt.tools.register(crate::osar_tools::fn_tool(
        "memory.remember",
        "Store a durable fact, preference, or episode in ARH's local temporal knowledge graph.",
        json!({
            "type": "object",
            "required": ["text"],
            "properties": {
                "text": {"type": "string"},
                "kind": {"type": "string", "enum": ["fact", "preference", "episode", "profile", "shared"]},
                "namespace": {"type": "string"}
            }
        }),
        Risk::Write,
        move |a: Value, _cx: Ctx| {
            let mem = m1.clone();
            async move {
                let text = a["text"].as_str().unwrap_or("").trim();
                if text.is_empty() {
                    return Ok(ToolResult::fail("text is required"));
                }
                let ns = a["namespace"].as_str().unwrap_or("local");
                let kind = crate::arh_memory::Kind::parse(a["kind"].as_str().unwrap_or("fact"));
                match mem.add(ns, kind, text, crate::arh_memory::AddOpts { source: Some("agent:remember".into()), ..Default::default() }).await {
                    Ok(n) => Ok(ToolResult::ok(json!({"id": n.id, "kind": n.kind.as_str(), "ns": n.ns}), format!("remembered {}", n.id))),
                    Err(e) => Ok(ToolResult::fail(e.to_string())),
                }
            }
        },
    ));

    let m2 = mem.clone();
    rt.tools.register(crate::osar_tools::fn_tool(
        "memory.recall",
        "Hybrid search (FTS5 + embeddings + graph edges) over ARH's local temporal knowledge graph.",
        json!({
            "type": "object",
            "required": ["query"],
            "properties": {
                "query": {"type": "string"},
                "namespace": {"type": "string"},
                "limit": {"type": "integer"}
            }
        }),
        Risk::Read,
        move |a: Value, _cx: Ctx| {
            let mem = m2.clone();
            async move {
                let q = a["query"].as_str().unwrap_or("");
                let ns = a["namespace"].as_str().unwrap_or("local");
                let lim = a["limit"].as_u64().unwrap_or(6).min(20) as usize;
                match mem.search(ns, q, lim, false).await {
                    Ok(hits) => {
                        let items: Vec<Value> = hits.iter().map(|h| json!({
                            "id": h.node.id,
                            "kind": h.node.kind.as_str(),
                            "text": h.node.text,
                            "score": h.score,
                        })).collect();
                        Ok(ToolResult::ok(json!({"hits": items}), format!("{} memory hits", items.len())))
                    }
                    Err(e) => Ok(ToolResult::fail(e.to_string())),
                }
            }
        },
    ));
}
