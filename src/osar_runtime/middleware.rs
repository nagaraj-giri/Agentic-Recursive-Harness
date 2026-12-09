//! Composable lifecycle middleware hooks & host-overridable prompt registry.
use async_trait::async_trait;
use crate::osar_core::{Agent, Ctx, Job, LlmRequest, LlmResponse, Result, ToolResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Intercept LLM calls, tool executions, and phase completions without forking `osar-runtime`.
/// Useful for PII masking, domain guardrails, custom auditing, or telemetry enrichment.
#[async_trait]
pub trait Middleware: Send + Sync {
    fn name(&self) -> &str;
    async fn before_llm(&self, _agent: &Agent, _req: &mut LlmRequest, _cx: &Ctx) -> Result<()> { Ok(()) }
    async fn after_llm(&self, _agent: &Agent, _resp: &mut LlmResponse, _cx: &Ctx) -> Result<()> { Ok(()) }
    async fn before_tool(&self, _agent: &Agent, _tool: &str, _args: &mut Value, _cx: &Ctx) -> Result<()> { Ok(()) }
    async fn after_tool(&self, _agent: &Agent, _tool: &str, _res: &mut ToolResult, _cx: &Ctx) -> Result<()> { Ok(()) }
    async fn on_phase_end(&self, _job: &Job, _phase_idx: usize, _out: &Value) -> Result<()> { Ok(()) }
}

/// Host-configurable overrides for built-in planner, actor, and phase prompts.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromptOverrides {
    #[serde(default)] pub planner: Option<String>,
    #[serde(default)] pub act_rules: Option<String>,
    /// Map of phase kind (`"requirements"`, `"qa"`, `"deliver"`, `"work"`) → custom instructions.
    #[serde(default)] pub phase_extras: HashMap<String, String>,
    /// Disable automatic research fact-check phase insertion on direct agent requests.
    #[serde(default)] pub disable_research_heuristic: bool,
}

impl PromptOverrides {
    pub fn planner<'a>(&'a self) -> &'a str {
        self.planner.as_deref().unwrap_or(crate::osar_runtime::prompts::PLANNER)
    }
    pub fn act_rules<'a>(&'a self) -> &'a str {
        self.act_rules.as_deref().unwrap_or(crate::osar_runtime::prompts::ACT_RULES)
    }
    pub fn phase_extra<'a>(&'a self, kind: &str) -> &'a str {
        self.phase_extras.get(kind).map(String::as_str).unwrap_or_else(|| crate::osar_runtime::prompts::phase_extra(kind))
    }
}
