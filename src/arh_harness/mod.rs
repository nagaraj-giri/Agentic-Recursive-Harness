//! # arh-harness — Agentic Recursive Harness (ARH)
//!
//! The autonomous agent harness layer built cleanly on top of **OSAR Runtime**, combining:
//! - **Microsoft FreeHand** ("From Crutch to Cage"): ~180-word adaptive environment prompt,
//!   dynamic model-chosen command timeouts (`shell.exec`), self-managed editable working memory
//!   (`scratchpad.edit` + `context.prune`), and rich per-turn resource metering (cache % + USD cost).
//! - **Microsoft SkillOpt + Google RRSI (arXiv:2609.24972)**: text-space skill optimization with
//!   temporally annealed edit budgets, overfit/specificity Critic, and held-out validation gates.
//! - **Google Harness² (arXiv:2610.14224)**: open-world local verification probe detection and
//!   dual-level skill distillation without ground-truth answer keys.
//! - **Claude Code / OpenCode / DeepSeek Harness Ergonomics**: surgical `code.edit` with instant
//!   diagnostics, line-numbered `code.read`, fast `code.search`/`code.glob`, parallel read-only
//!   tool batches, deterministic prompt caching, and pure-Rust Boa Code Mode (`code.exec`).
pub mod capability;
pub mod codemode;
pub mod context;
pub mod lessons;
pub mod diagnostics;
pub mod loop_engine;
pub mod memory_ctx;
pub mod optimizer;
pub mod permissions;
pub mod prompt_tools;
pub mod shell_session;
pub mod skill_opt;
pub mod snapshot;
pub mod tasks;
pub mod workspace_tools;
pub mod worktree;

pub use codemode::{register_codemode_tools, register_memory_tools, ArhMemoryAdapter};
pub use context::{
    classify_failure, context_prune_tool_spec, estimate_tokens, extract_work_text,
    format_resource_meter, format_rich_resource_meter, freehand_system_prompt, is_frontier_model,
    model_family_hint, prune_working_messages, recovery_hint, strip_work_text,
    structured_system_prompt, FailureClass, HarnessMode, PruneReport, ToolProfile, CORE_TOOLS,
    LEAN_TOOLS,
};
pub use diagnostics::{check_file_diagnostics, DiagnosticItem};
pub use loop_engine::{run_tool_loop, LoopConfig, LoopResult, NoopToolHook, ToolHook};
pub use memory_ctx::{ImpactReport, MemoryContext, MemoryOutcome};
pub use optimizer::{apply_validated_patch, run_optimization_cycle, OptimizationReport};
pub use prompt_tools::{parse_prompted_tool_calls, prompted_tools_block, strip_tool_call_blocks};
pub use shell_session::{ShellExecOutput, ShellSessionPool};
pub use skill_opt::{
    annealed_edit_budget, apply_patch, critique_patch, detect_open_world_probes,
    evaluate_skill_promotion, propose_patch_from_failures, skill_fits_tools, CriticReport,
    FailureTrace, RrsiConfig,
    Skill, SkillEdit, SkillPatch, SkillPromotionDecision, SkillStats, SkillStore,
    ValidationMetrics,
};
pub use snapshot::{find_git_bin, SnapshotKind, WorkspaceSnapshot};
pub use tasks::{register_task_tools, SubTask, TaskGraph, TaskItem, TaskStatus};
pub use workspace_tools::register_workspace_tools;
pub use worktree::{WorktreeHandle, WorktreeManager};

use crate::osar_core::{Agent, Ctx, LlmRequest, Message, Principal, Result};
use crate::osar_runtime::{Config, Runtime};
use std::path::PathBuf;
use std::sync::Arc;

/// High-level ARH Harness handle combining OSAR `Runtime`, `crate::arh_memory::MemoryEngine`,
/// and RRSI-governed `SkillStore`.
pub struct Harness {
    pub rt: Arc<Runtime>,
    pub mem: Arc<crate::arh_memory::MemoryEngine>,
    pub skills: Arc<SkillStore>,
    pub data_dir: PathBuf,
}

impl Harness {
    /// Boot a standalone ARH Harness backed by OSAR Runtime, `arh-memory`, `osar-sandbox`,
    /// workspace coding tools, and RRSI-governed `SkillStore`. State persists by default
    /// (embedded SQLite); use [`Harness::boot_with`] with `persist = false` for an
    /// in-memory session.
    pub async fn boot(data_dir: PathBuf, background: bool) -> Result<Arc<Self>> {
        Self::boot_with(data_dir, background, true).await
    }

    /// Boot with an explicit persistence choice. Without the `sqlite` cargo feature,
    /// `persist = true` gracefully falls back to in-memory state.
    pub async fn boot_with(data_dir: PathBuf, background: bool, persist: bool) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&data_dir)?;
        let embedder: Box<dyn crate::arh_memory::Embedder> =
            Box::new(crate::arh_memory::OllamaEmbedder::new("nomic-embed-text"));
        let engine = if persist {
            #[cfg(feature = "sqlite")]
            {
                crate::arh_memory::MemoryEngine::with_embedder(data_dir.join("memory.db"), embedder)
                    .map_err(|e| crate::osar_core::Error::Internal(format!("arh-memory init: {e}")))?
            }
            #[cfg(not(feature = "sqlite"))]
            {
                eprintln!("arh: built without the sqlite feature; memory stays in-memory for this session");
                crate::arh_memory::MemoryEngine::in_memory_with_embedder(embedder)
                    .map_err(|e| crate::osar_core::Error::Internal(format!("arh-memory init: {e}")))?
            }
        } else {
            crate::arh_memory::MemoryEngine::in_memory_with_embedder(embedder)
                .map_err(|e| crate::osar_core::Error::Internal(format!("arh-memory init: {e}")))?
        };
        let mem = Arc::new(engine);
        let skills = Arc::new(
            SkillStore::open(data_dir.join("skills"))
                .map_err(|e| crate::osar_core::Error::Internal(format!("skill store init: {e}")))?,
        );
        let cfg = Config {
            data_dir: data_dir.clone(),
            background,
            persist,
            ..Default::default()
        };
        let rt = Runtime::builder()
            .config(cfg)
            .memory(Arc::new(ArhMemoryAdapter(mem.clone())))
            .build()
            .await?;

        register_codemode_tools(&rt);
        register_memory_tools(&rt, mem.clone());
        register_workspace_tools(&rt);
        register_task_tools(&rt);

        Ok(Arc::new(Self {
            rt,
            mem,
            skills,
            data_dir,
        }))
    }

    /// Build the adaptive system prompt (FreeHand ~180w for frontier models, Structured for standard/local)
    /// incorporating Harness² open-world probes, relevant RRSI skills (token-capped), and local memory profile.
    pub fn build_system_prompt(
        &self,
        prompt: &str,
        agent: &Agent,
        workdir: Option<&std::path::Path>,
        mode: HarnessMode,
    ) -> String {
        if context::is_conversational(prompt) {
            let profile = self.mem.profile("local").unwrap_or_default();
            return context::conversational_system_prompt(workdir, &profile);
        }
        let resolved = mode.resolve(&agent.provider, &agent.model);
        let tools = self.tools_for(agent, mode);
        let probes = workdir.map(detect_open_world_probes).unwrap_or_default();
        let active_skills: Vec<Skill> = self
            .skills
            .retrieve(prompt, 2, 320)
            .into_iter()
            .filter(|s| skill_opt::skill_fits_tools(s, &tools))
            .collect();
        let skills_block: String = active_skills
            .iter()
            .map(Skill::render_compact)
            .collect::<Vec<_>>()
            .join("\n");
        let profile = self.mem.profile("local").unwrap_or_default();
        // Capability-adaptive scaffolds (spec v2 §2.2): observed outcomes, not model branding.
        let now = crate::osar_core::now_ms();
        let cap = self
            .rt
            .store
            .usage_by_model(now - capability::WINDOW_MS, now)
            .ok()
            .and_then(|rows| capability::CapabilityProfile::from_rows(&rows, &agent.provider, &agent.model));
        let scaffolds = context::ScaffoldConfig::select(matches!(resolved, HarnessMode::Structured), cap.as_ref());
        let prompt_text = match resolved {
            HarnessMode::FreeHand | HarnessMode::Auto => {
                // FreeHand: descriptive only; scaffolds appear only when capability evidence asks for them.
                let base = freehand_system_prompt(workdir, &probes, &skills_block, &profile, &tools);
                if scaffolds.any() {
                    let steps = context::scaffold_steps(&scaffolds, &tools);
                    let list: Vec<String> = steps.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect();
                    format!("{base}\n\nHow to work:\n{}", list.join("\n"))
                } else {
                    base
                }
            }
            HarnessMode::Structured => {
                context::structured_system_prompt_with(workdir, &probes, &skills_block, &profile, &tools, &scaffolds)
            }
        };
        prompt_text
    }

    /// The tools this agent gets, by profile (`ARH_TOOLS` env overrides). Every entry point
    /// (`arh run`, REPL, TUI, `arh serve`) must use this so the prompt and the tool list agree.
    pub fn tools_for(&self, agent: &Agent, mode: HarnessMode) -> Vec<crate::osar_core::ToolSpec> {
        let profile = ToolProfile::Auto.resolve(mode, &agent.provider, &agent.model);
        let mut tools = profile.filter(self.rt.tools.specs());
        if !tools.iter().any(|t| t.name == "context.prune") {
            tools.push(context_prune_tool_spec());
        }
        // `agent.task` is run by the loop itself (not the tool gateway), so it is added here.
        let sub = context::subagent_tool_spec();
        if profile.allows(&sub) && !tools.iter().any(|t| t.name == sub.name) {
            tools.push(sub);
        }
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools
    }

    /// The session task-board tools (`task.*`), for entry points that turn the board on.
    pub fn task_tools(&self) -> Vec<crate::osar_core::ToolSpec> {
        self.rt.tools.specs().into_iter().filter(|t| context::TASK_TOOLS.contains(&t.name.as_str())).collect()
    }

    /// Tools for this specific message: none for a conversational message ("hi", "thanks"), the
    /// profile's tools otherwise. If the history already holds tool calls, tools are kept, because
    /// providers reject tool-call history sent without tool definitions.
    pub fn tools_for_message(
        &self,
        agent: &Agent,
        mode: HarnessMode,
        message: &str,
        history: &[Message],
    ) -> Vec<crate::osar_core::ToolSpec> {
        let history_has_tools = history
            .iter()
            .any(|m| m.role == crate::osar_core::Role::Tool || !m.tool_calls.is_empty());
        if context::is_conversational(message) && !history_has_tools {
            return vec![];
        }
        self.tools_for(agent, mode)
    }

    /// Run a single interactive or one-shot prompt through the unified ARH loop.
    #[allow(clippy::too_many_arguments)]
    pub async fn run_prompt(
        &self,
        prompt: &str,
        agent: &Agent,
        user_id: &str,
        workdir: Option<PathBuf>,
        native_tools: bool,
        mode: HarnessMode,
        on_think: &(dyn Fn(String, &str) + Send + Sync),
        on_chunk: &(dyn Fn(String) + Send + Sync),
    ) -> Result<LoopResult> {
        let sys = self.build_system_prompt(prompt, agent, workdir.as_deref(), mode);
        let req = LlmRequest {
            messages: vec![Message::system(sys), Message::user(prompt)],
            cache_system: true,
            max_tokens: None,
            timeout_secs: Some(900),
            ..Default::default()
        };
        let cx = Ctx {
            principal: Principal::user(user_id),
            workdir,
            ..Default::default()
        };
        let cfg = LoopConfig {
            tools: self.tools_for_message(agent, mode, prompt, &[]),
            granted_patterns: if agent.tools.is_empty() {
                vec!["*".into()]
            } else {
                agent.tools.clone()
            },
            native_tools,
            ..Default::default()
        };
        self.run_with_memory(prompt, agent, &cx, req, cfg, &NoopToolHook, on_think, on_chunk).await
    }
}
