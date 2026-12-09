//! Declarative custom workflow graph engine (nodes, conditional edges, loops, and HITL interrupts).
//! Runs alongside OSAR's default project-delivery orchestrator while reusing the exact same
//! LLM gateway, tool policy, approvals, OTel telemetry, and audit trail.
use crate::osar_runtime::Runtime;
use crate::osar_core::{Ctx, Error, LlmRequest, Message, Principal, Result};
use crate::osar_tools::Outcome;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

fn default_max_steps() -> usize { 32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowGraph {
    pub name: String,
    pub entry: String,
    pub nodes: HashMap<String, GraphNode>,
    #[serde(default)]
    pub edges: HashMap<String, Vec<GraphEdge>>,
    #[serde(default = "default_max_steps")]
    pub max_steps: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GraphNode {
    /// Invoke an agent's LLM provider with a `{{key}}`-interpolated prompt and store reply in `state[output_key]`.
    Llm { agent: String, prompt: String, output_key: String, #[serde(default)] json_schema: Option<Value> },
    /// Invoke a policy-checked tool through `ToolGateway` and store output in `state[output_key]`.
    Tool { agent: String, tool: String, #[serde(default)] args: Value, output_key: String },
    /// Merge a JSON object into `state`.
    SetState { patch: Value },
    /// Pause graph execution for human-in-the-loop review/input (resume via `resume_graph`).
    Interrupt { prompt: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "when", rename_all = "snake_case")]
pub enum GraphEdge {
    Always { to: String },
    Equals { key: String, value: Value, to: String },
    Contains { key: String, needle: String, to: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum GraphStatus { Done, Interrupted, WaitingApproval, MaxSteps }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphRun {
    pub status: GraphStatus,
    pub current_node: Option<String>,
    #[serde(default)] pub message: Option<String>,
    pub state: Value,
    pub visited: Vec<String>,
}

fn render_str(tpl: &str, state: &Value) -> String {
    let Some(obj) = state.as_object() else { return tpl.to_string() };
    let mut out = tpl.to_string();
    for (k, v) in obj {
        let rep = match v { Value::String(s) => s.clone(), other => other.to_string() };
        out = out.replace(&format!("{{{{{k}}}}}"), &rep);
    }
    out
}

fn render_val(v: &Value, state: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(render_str(s, state)),
        Value::Array(a) => Value::Array(a.iter().map(|x| render_val(x, state)).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), render_val(x, state))).collect()),
        other => other.clone(),
    }
}

fn pick_next(edges: &[GraphEdge], state: &Value) -> Option<String> {
    for e in edges {
        match e {
            GraphEdge::Equals { key, value, to } if state.get(key) == Some(value) => return Some(to.clone()),
            GraphEdge::Contains { key, needle, to } if state.get(key).and_then(|v| v.as_str()).is_some_and(|s| s.contains(needle.as_str())) => return Some(to.clone()),
            _ => {}
        }
    }
    for e in edges {
        if let GraphEdge::Always { to } = e { return Some(to.clone()); }
    }
    None
}

pub async fn run(rt: &Runtime, graph: &WorkflowGraph, start_node: &str, mut state: Value, principal: Principal) -> Result<GraphRun> {
    if !state.is_object() { state = json!({}); }
    let mut cur = Some(start_node.to_string());
    let mut visited = vec![];
    let mut cx = Ctx { principal, trace_id: crate::osar_telemetry::new_trace_id(), ..Default::default() };
    let mut steps = 0usize;
    while let Some(node_id) = cur.clone() {
        if node_id == "END" { break; }
        if steps >= graph.max_steps.max(1) {
            return Ok(GraphRun { status: GraphStatus::MaxSteps, current_node: Some(node_id), message: Some("workflow reached max_steps".into()), state, visited });
        }
        let node = graph.nodes.get(&node_id).ok_or_else(|| Error::NotFound(format!("graph node {node_id}")))?;
        visited.push(node_id.clone());
        steps += 1;
        match node {
            GraphNode::SetState { patch } => {
                let rendered = render_val(patch, &state);
                if let (Some(dst), Some(src)) = (state.as_object_mut(), rendered.as_object()) {
                    for (k, v) in src { dst.insert(k.clone(), v.clone()); }
                }
            }
            GraphNode::Interrupt { prompt } => {
                let next = graph.edges.get(&node_id).and_then(|e| pick_next(e, &state));
                return Ok(GraphRun { status: GraphStatus::Interrupted, current_node: next, message: Some(render_str(prompt, &state)), state, visited });
            }
            GraphNode::Llm { agent, prompt, output_key, json_schema } => {
                let ag = rt.store.agent(agent)?;
                let mut req = LlmRequest {
                    messages: vec![Message::system(format!("You are {}, a {} agent.\n{}", ag.name, ag.role, ag.instructions)), Message::user(render_str(prompt, &state))],
                    json_schema: json_schema.clone(),
                    ..Default::default()
                };
                cx.principal = cx.principal.as_agent(&ag.id);
                let resp = rt.call_llm_with_middleware(&ag, &mut req, &cx).await?;
                let val = resp.json.unwrap_or_else(|| Value::String(resp.text));
                if let Some(m) = state.as_object_mut() { m.insert(output_key.clone(), val); }
            }
            GraphNode::Tool { agent, tool, args, output_key } => {
                let ag = rt.store.agent(agent)?;
                cx.principal = cx.principal.as_agent(&ag.id);
                let mut rendered_args = render_val(args, &state);
                match rt.call_tool_with_middleware(&ag, tool, &mut rendered_args, &cx).await? {
                    Outcome::Done { result } => {
                        if result.output.get("untrusted").and_then(|u| u.as_bool()).unwrap_or(false) { cx.tainted = true; }
                        if let Some(m) = state.as_object_mut() { m.insert(output_key.clone(), result.output); }
                    }
                    Outcome::Denied { reason } => return Err(Error::Forbidden(reason)),
                    Outcome::NeedsApproval { approval_id, reason } | Outcome::Staged { approval_id, reason, .. } => {
                        return Ok(GraphRun { status: GraphStatus::WaitingApproval, current_node: Some(node_id), message: Some(format!("{approval_id}: {reason}")), state, visited });
                    }
                }
            }
        }
        cur = graph.edges.get(&node_id).and_then(|e| pick_next(e, &state));
    }
    Ok(GraphRun { status: GraphStatus::Done, current_node: None, message: None, state, visited })
}
