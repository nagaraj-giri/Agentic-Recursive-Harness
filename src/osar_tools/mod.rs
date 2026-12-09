//! # osar-tools — the tool / MCP gateway
//! Every action an agent takes goes through [`ToolGateway::call`]: grant check, argument validation,
//! approval when needed, an `execute_tool {name}` span, a usage row and an audit entry.
//! Sources: host actions (your app), built-ins (files in the job folder, web fetch, memory),
//! outside MCP servers ([`mcp::McpServer`]) and plugins.
pub mod builtin;
pub mod mcp;
pub mod mcp_http;
pub mod sandbox;

use crate::osar_core::{json as js, Agent, Ctx, Error, Result, Tool, ToolResult, ToolSpec};
use crate::osar_policy::{decide, Decision, PolicyConfig};
use crate::osar_store::{Store, UsageRow};
use crate::osar_telemetry::Telemetry;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    Done { result: ToolResult },
    NeedsApproval { approval_id: String, reason: String },
    Staged { approval_id: String, tool: String, args: Value, risk: String, reason: String },
    Denied { reason: String },
}

pub struct ToolGateway {
    tools: RwLock<BTreeMap<String, Arc<dyn Tool>>>,
    store: Arc<Store>,
    tel: Telemetry,
    pub policy: RwLock<PolicyConfig>,
}

impl ToolGateway {
    pub fn new(store: Arc<Store>, tel: Telemetry) -> Self { Self { tools: RwLock::new(BTreeMap::new()), store, tel, policy: RwLock::new(PolicyConfig::default()) } }
    pub fn register(&self, t: Arc<dyn Tool>) { let n = t.spec().name; self.tools.write().unwrap_or_else(|e| e.into_inner()).insert(n, t); }
    pub fn unregister_prefix(&self, prefix: &str) { self.tools.write().unwrap_or_else(|e| e.into_inner()).retain(|k, _| !k.starts_with(prefix)); }
    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> { self.tools.read().unwrap_or_else(|e| e.into_inner()).get(name).cloned() }
    pub fn specs(&self) -> Vec<ToolSpec> { self.tools.read().unwrap_or_else(|e| e.into_inner()).values().map(|t| t.spec()).collect() }
    /// Tools this agent may see (granted ones only).
    pub fn specs_for(&self, agent: &Agent) -> Vec<ToolSpec> { self.specs().into_iter().filter(|s| crate::osar_policy::granted(agent, s)).collect() }

    /// Policy-checked call. Destructive / external / tainted writes return `NeedsApproval`.
    pub async fn call(&self, agent: &Agent, name: &str, args: Value, cx: &Ctx) -> Result<Outcome> {
        let tool = self.get(name).ok_or_else(|| Error::NotFound(format!("tool {name}")))?;
        let spec = tool.spec();
        let problems = js::validate(&args, &spec.params);
        if !problems.is_empty() { return Ok(Outcome::Done { result: ToolResult::fail(format!("bad arguments for {name}: {}", problems.join("; "))) }); }
        let d = { let p = self.policy.read().unwrap_or_else(|e| e.into_inner()); decide(&p, agent, &spec, &args, cx) };
        match d {
            Decision::Deny(r) => {
                let _ = self.store.audit(&cx.principal.actor(), "tool.denied", name, &json!({"reason": r}));
                let mut sp = self.tel.start(format!("execute_tool {name}"), kind_of(&spec), cx);
                sp.attr("gen_ai.tool.name", name.to_string()).attr("osar.policy", "denied").error(&r);
                Ok(Outcome::Denied { reason: r })
            }
            Decision::NeedsApproval(r) => {
                let risk = format!("{:?}", spec.risk).to_lowercase();
                let id = self.store.create_approval(cx.principal.job_id.as_deref(), &agent.id, name, &args, &risk, &r)?;
                let _ = self.store.audit(&cx.principal.actor(), "approval.request", name, &json!({"approval": id, "reason": r, "code_mode": cx.code_mode}));
                if cx.code_mode {
                    Ok(Outcome::Staged { approval_id: id, tool: name.into(), args, risk, reason: r })
                } else {
                    Ok(Outcome::NeedsApproval { approval_id: id, reason: r })
                }
            }
            Decision::Allow => Ok(Outcome::Done { result: self.exec(agent, &tool, &spec, args, cx).await }),
        }
    }

    /// Run an approved call (no policy check — the human said yes).
    pub async fn run_approved(&self, agent: &Agent, approval_id: &str, cx: &Ctx) -> Result<ToolResult> {
        let a = self.store.approval(approval_id)?;
        if a["status"] != "approved" { return Err(Error::Forbidden("not approved".into())); }
        let name = a["tool"].as_str().unwrap_or_default();
        let tool = self.get(name).ok_or_else(|| Error::NotFound(format!("tool {name}")))?;
        let spec = tool.spec();
        Ok(self.exec(agent, &tool, &spec, a["args"].clone(), cx).await)
    }

    async fn exec(&self, agent: &Agent, tool: &Arc<dyn Tool>, spec: &ToolSpec, args: Value, cx: &Ctx) -> ToolResult {
        let mut sp = self.tel.start(format!("execute_tool {}", spec.name), kind_of(spec), cx);
        sp.attr("gen_ai.operation.name", "execute_tool").attr("gen_ai.tool.name", spec.name.clone()).attr("osar.tool.risk", format!("{:?}", spec.risk).to_lowercase())
            .attr("osar.tool.source", spec.source.clone());
        if let Some(srv) = spec.source.strip_prefix("mcp:") { sp.attr("osar.mcp.server", srv.to_string()); }
        if cx.dry_run { sp.attr("osar.dry_run", true); }
        let t0 = std::time::Instant::now();
        let r = if cx.dry_run && spec.risk != crate::osar_core::Risk::Read {
            ToolResult::ok(json!({"dry_run": true}), format!("(dry run) would call {} with {}", spec.name, args))
        } else {
            match tool.call(args.clone(), &sp.child(cx)).await { Ok(r) => r, Err(e) => ToolResult::fail(e.to_string()) }
        };
        if !r.ok { sp.error(&r.summary); }
        let _ = self.store.record_usage(&UsageRow { gateway: if spec.source.starts_with("mcp:") { "mcp".into() } else { "tool".into() }, user_id: cx.principal.user_id.clone(),
            agent_id: Some(agent.id.clone()), job_id: cx.principal.job_id.clone(), project_id: cx.principal.project_id.clone(), tool: spec.name.clone(),
            provider: spec.source.clone(), ms: t0.elapsed().as_millis() as u64, ok: r.ok, ..Default::default() });
        if spec.risk != crate::osar_core::Risk::Read {
            let _ = self.store.audit(&cx.principal.actor(), "tool.call", &spec.name, &json!({"args": args, "ok": r.ok, "summary": r.summary, "job": cx.principal.job_id}));
        }
        r
    }
}

fn kind_of(s: &ToolSpec) -> &'static str { if s.source.starts_with("mcp:") { "mcp" } else if s.source.starts_with("plugin:") { "plugin" } else { "tool" } }

/// Build a tool from a closure — handy for host apps.
pub struct FnTool<F> { pub spec: ToolSpec, pub f: F }
#[async_trait::async_trait]
impl<F, Fut> Tool for FnTool<F> where F: Fn(Value, Ctx) -> Fut + Send + Sync, Fut: std::future::Future<Output = Result<ToolResult>> + Send {
    fn spec(&self) -> ToolSpec { self.spec.clone() }
    async fn call(&self, args: Value, cx: &Ctx) -> Result<ToolResult> { (self.f)(args, cx.clone()).await }
}
pub fn fn_tool<F, Fut>(name: &str, description: &str, params: Value, risk: crate::osar_core::Risk, f: F) -> Arc<dyn Tool>
where F: Fn(Value, Ctx) -> Fut + Send + Sync + 'static, Fut: std::future::Future<Output = Result<ToolResult>> + Send + 'static {
    Arc::new(FnTool { spec: ToolSpec { name: name.into(), description: description.into(), params, risk, source: "host".into(), path_args: vec![] }, f })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::Risk;
    #[tokio::test]
    async fn gateway_policy_approval_and_usage() {
        let store = Arc::new(Store::memory().unwrap());
        let g = ToolGateway::new(store.clone(), Telemetry::disabled());
        g.register(fn_tool("tasks.create", "Create a task", json!({"type":"object","required":["title"],"properties":{"title":{"type":"string"}}}), Risk::Write,
            |a, _| async move { Ok(ToolResult::ok(json!({"id": 1}), format!("created {}", a["title"]))) }));
        g.register(fn_tool("tasks.delete", "Delete", json!({"type":"object"}), Risk::Destructive, |_, _| async { Ok(ToolResult::ok(json!({}), "deleted")) }));
        let a = Agent { id: "ag".into(), name: "Ag".into(), ..Default::default() };
        let cx = Ctx::default();
        match g.call(&a, "tasks.create", json!({"title": "x"}), &cx).await.unwrap() { Outcome::Done { result } => assert!(result.ok), o => panic!("{o:?}") }
        match g.call(&a, "tasks.create", json!({}), &cx).await.unwrap() { Outcome::Done { result } => assert!(!result.ok), o => panic!("{o:?}") }
        let id = match g.call(&a, "tasks.delete", json!({}), &cx).await.unwrap() { Outcome::NeedsApproval { approval_id, .. } => approval_id, o => panic!("{o:?}") };
        assert!(g.run_approved(&a, &id, &cx).await.is_err());
        store.decide_approval(&id, true, "raj").unwrap();
        assert!(g.run_approved(&a, &id, &cx).await.unwrap().ok);
        assert_eq!(store.usage_by("tool", 0, i64::MAX).unwrap().len(), 2);
        assert!(store.verify_audit().unwrap().0);
    }
}
