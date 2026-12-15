//! Per-task memory recall and outcome measurement (redesign spec v2, Phase 3).
//!
//! * Before a task turn, relevant memories are recalled under a token budget and attached to the
//!   user's message (never to the cached system prompt, and never saved into the session history).
//! * After the turn, one line is appended to `<data>/memory_outcomes.jsonl`: was memory used,
//!   did the run finish cleanly, how many turns/tools/ms. `arh memory impact` reads it back.
//! * `ARH_MEMORY_HOLDOUT=0.1` withholds available memories on ~10% of task runs, giving an
//!   unbiased control group (without it, "no memory" runs are simply the ones with nothing relevant).
//!
//! Env: `ARH_MEMORY_RECALL=off` disables recall; `ARH_MEMORY_BUDGET` (tokens, default 400).
use super::{context, Harness, LoopConfig, LoopResult, ToolHook};
use crate::osar_core::{Agent, Ctx, LlmRequest, Result, Role};
use serde::{Deserialize, Serialize};
use std::io::Write;

pub const DEFAULT_BUDGET_TOKENS: usize = 400;
/// Hybrid-search score floor for attaching a memory. Importance + recency alone give an
/// unrelated record ~0.18, so 0.3 requires a real keyword or semantic match.
pub const MIN_RECALL_SCORE: f64 = 0.3;
/// Runs needed in a group before the report draws a conclusion from it.
pub const MIN_RUNS_FOR_VERDICT: usize = 5;
const NS: &str = "local";
const LEDGER: &str = "memory_outcomes.jsonl";

/// What was recalled for one task message.
#[derive(Debug, Clone, Default)]
pub struct MemoryContext {
    /// Text appended to the user's message; empty when nothing is used.
    pub block: String,
    pub ids: Vec<String>,
    pub reasons: Vec<String>,
    /// Memories were relevant but deliberately withheld (control group).
    pub held_out: bool,
    /// A task message (not chit-chat) with recall enabled: its outcome is recorded.
    pub eligible: bool,
}

impl MemoryContext {
    pub fn used(&self) -> bool {
        !self.block.is_empty()
    }
}

/// One ledger line.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryOutcome {
    pub ts: i64,
    pub provider: String,
    pub model: String,
    pub memory_used: bool,
    pub held_out: bool,
    pub recalled: usize,
    #[serde(default)]
    pub ids: Vec<String>,
    pub success: bool,
    pub hit_turn_limit: bool,
    pub turns: usize,
    pub tool_calls: usize,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ArmStats {
    pub runs: usize,
    pub successes: usize,
    pub avg_turns: f64,
    pub avg_elapsed_ms: f64,
}

impl ArmStats {
    pub fn success_rate(&self) -> Option<f64> {
        (self.runs > 0).then(|| self.successes as f64 / self.runs as f64)
    }
    fn from(rows: &[&MemoryOutcome]) -> Self {
        let n = rows.len();
        if n == 0 {
            return Self::default();
        }
        Self {
            runs: n,
            successes: rows.iter().filter(|r| r.success).count(),
            avg_turns: rows.iter().map(|r| r.turns as f64).sum::<f64>() / n as f64,
            avg_elapsed_ms: rows.iter().map(|r| r.elapsed_ms as f64).sum::<f64>() / n as f64,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryUse {
    pub id: String,
    pub text: String,
    pub uses: usize,
    pub successes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpactReport {
    /// Memory attached to the message.
    pub with_memory: ArmStats,
    /// Nothing relevant was found (natural baseline, biased toward unfamiliar tasks).
    pub no_memory: ArmStats,
    /// Relevant memory existed but was withheld (`ARH_MEMORY_HOLDOUT`): the fair control.
    pub held_out: ArmStats,
    /// Which control the verdict uses: "held_out" or "no_memory".
    pub control: String,
    /// Success-rate difference in percentage points (with − control).
    pub lift_pts: Option<f64>,
    pub verdict: String,
    pub top_memories: Vec<MemoryUse>,
}

fn env_flag_off(key: &str) -> bool {
    std::env::var(key).map(|v| matches!(v.to_lowercase().as_str(), "off" | "0" | "false" | "no")).unwrap_or(false)
}

fn holdout_fraction() -> f64 {
    std::env::var("ARH_MEMORY_HOLDOUT").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).clamp(0.0, 0.5)
}

/// Render recalled memories as a compact, clearly-labelled block.
pub fn render_block(lines: &[(String, String)]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "Relevant memory from earlier sessions (may be outdated; verify before relying on it):",
    );
    for (meta, text) in lines {
        s.push_str(&format!("\n- [{meta}] {text}"));
    }
    s
}

/// Attach the memory block to the last user message of the request (not the system prompt,
/// so prefix caching keeps working and the session history stays clean).
pub fn inject(req: &mut LlmRequest, mc: &MemoryContext) {
    if !mc.used() {
        return;
    }
    if let Some(m) = req.messages.iter_mut().rev().find(|m| m.role == Role::User) {
        m.content.push_str("\n\n");
        m.content.push_str(&mc.block);
    }
}

/// Decide the verdict from the arms. Pure so it is unit-testable.
pub fn verdict(with: &ArmStats, held: &ArmStats, none: &ArmStats) -> (String, Option<f64>, String) {
    let (control, ctl) = if held.runs >= MIN_RUNS_FOR_VERDICT { ("held_out", held) } else { ("no_memory", none) };
    let lift = match (with.success_rate(), ctl.success_rate()) {
        (Some(a), Some(b)) => Some((a - b) * 100.0),
        _ => None,
    };
    let text = if with.runs < MIN_RUNS_FOR_VERDICT || ctl.runs < MIN_RUNS_FOR_VERDICT {
        format!(
            "Not enough data yet: need {MIN_RUNS_FOR_VERDICT}+ runs in each group (with memory: {}, {control}: {}).",
            with.runs, ctl.runs
        )
    } else {
        let l = lift.unwrap_or(0.0);
        let caveat = if control == "no_memory" {
            " Control is runs with nothing relevant recalled; set ARH_MEMORY_HOLDOUT=0.1 for a fair comparison."
        } else {
            ""
        };
        if l >= 5.0 {
            format!("Memory helps: +{l:.0} pts success rate.{caveat}")
        } else if l <= -5.0 {
            format!("Memory hurts: {l:.0} pts success rate. Review `arh memory links` and dispute bad records.{caveat}")
        } else {
            format!("No clear effect ({l:+.0} pts).{caveat}")
        }
    };
    (control.to_string(), lift, text)
}

impl Harness {
    /// Recall memories relevant to a task message (spec v2 Phase 3 "retrieve relevant memories
    /// into task context"). Chit-chat gets nothing and is not measured.
    pub async fn memory_context(&self, prompt: &str) -> MemoryContext {
        let ov = self.overrides();
        let recall_off = match ov.memory_recall {
            Some(enabled) => !enabled,
            None => env_flag_off("ARH_MEMORY_RECALL"),
        };
        if recall_off || context::is_conversational(prompt) || prompt.trim().is_empty() {
            return MemoryContext::default();
        }
        let budget = std::env::var("ARH_MEMORY_BUDGET")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(DEFAULT_BUDGET_TOKENS);
        let mut hits = self.mem.recall(NS, prompt, budget, None).await.unwrap_or_default();
        // Only clearly relevant records: an absolute floor plus "close to the best hit", so a
        // weak match never rides along with a strong one.
        let top = hits.iter().map(|h| h.score).fold(0.0_f64, f64::max);
        hits.retain(|h| h.score >= MIN_RECALL_SCORE && h.score >= top * 0.5);
        let mut mc = MemoryContext { eligible: true, ..Default::default() };
        if hits.is_empty() {
            return mc;
        }
        mc.ids = hits.iter().map(|h| h.node.id.clone()).collect();
        mc.reasons = hits.iter().map(|h| h.reason.clone()).collect();
        let p = ov.memory_holdout.map(|v| v.clamp(0.0, 1.0)).unwrap_or_else(holdout_fraction);
        if p > 0.0 && rand::random::<f64>() < p {
            mc.held_out = true;
            return mc;
        }
        let lines: Vec<(String, String)> = hits
            .iter()
            .map(|h| (format!("{} · {}", h.node.kind.as_str(), h.reason), h.node.text.clone()))
            .collect();
        mc.block = render_block(&lines);
        mc
    }

    fn ledger_path(&self) -> std::path::PathBuf {
        self.data_dir.join(LEDGER)
    }

    /// Record one task outcome. Success = finished without error and without hitting the turn
    /// guard. On success, used memories get a small reinforcement (conservative implicit signal).
    pub fn record_memory_outcome(&self, mc: &MemoryContext, agent: &Agent, res: Option<&LoopResult>) {
        if !mc.eligible {
            return;
        }
        let success = res.is_some_and(|r| !r.hit_turn_limit);
        let row = MemoryOutcome {
            ts: crate::osar_core::now_ms(),
            provider: agent.provider.clone(),
            model: agent.model.clone(),
            memory_used: mc.used(),
            held_out: mc.held_out,
            recalled: mc.ids.len(),
            ids: mc.ids.clone(),
            success,
            hit_turn_limit: res.is_some_and(|r| r.hit_turn_limit),
            turns: res.map(|r| r.turns_used).unwrap_or(0),
            tool_calls: res.map(|r| r.tool_calls_made).unwrap_or(0),
            elapsed_ms: res.map(|r| r.elapsed_ms).unwrap_or(0),
        };
        if success && mc.used() {
            for id in &mc.ids {
                let _ = self.mem.reinforce(id, 0.01);
            }
        }
        if let Ok(line) = serde_json::to_string(&row) {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.ledger_path()) {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    /// Read the ledger and compare outcomes with and without memory (spec v2 Phase 3
    /// "measure whether memory use improves outcomes").
    pub fn memory_impact(&self) -> ImpactReport {
        let rows: Vec<MemoryOutcome> = std::fs::read_to_string(self.ledger_path())
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        impact_from_rows(&rows, |id| self.mem.get(id).map(|n| n.text))
    }

    /// Recall → attach → run → record, for every entry point (TUI, REPL, `arh run`, `arh serve`).
    #[allow(clippy::too_many_arguments)]
    pub async fn run_with_memory(
        &self,
        prompt: &str,
        agent: &Agent,
        cx: &Ctx,
        mut req: LlmRequest,
        cfg: LoopConfig,
        hook: &dyn ToolHook,
        on_think: &(dyn Fn(String, &str) + Send + Sync),
        on_chunk: &(dyn Fn(String) + Send + Sync),
    ) -> Result<LoopResult> {
        let mc = self.memory_context(prompt).await;
        if mc.used() {
            on_think(format!("Using {} memor{} from earlier sessions", mc.ids.len(), if mc.ids.len() == 1 { "y" } else { "ies" }), "phase");
        }
        inject(&mut req, &mc);
        let res = super::run_tool_loop(&self.rt, agent, cx, req, cfg, hook, on_think, on_chunk).await;
        self.record_memory_outcome(&mc, agent, res.as_ref().ok());
        res
    }
}

/// Aggregate ledger rows into a report. `text_of` resolves memory ids to their text.
pub fn impact_from_rows(rows: &[MemoryOutcome], text_of: impl Fn(&str) -> Option<String>) -> ImpactReport {
    let with: Vec<&MemoryOutcome> = rows.iter().filter(|r| r.memory_used).collect();
    let held: Vec<&MemoryOutcome> = rows.iter().filter(|r| r.held_out).collect();
    let none: Vec<&MemoryOutcome> = rows.iter().filter(|r| !r.memory_used && !r.held_out).collect();
    let (w, h, n) = (ArmStats::from(&with), ArmStats::from(&held), ArmStats::from(&none));
    let (control, lift_pts, verdict_text) = verdict(&w, &h, &n);

    let mut per: std::collections::HashMap<&str, (usize, usize)> = std::collections::HashMap::new();
    for r in &with {
        for id in &r.ids {
            let e = per.entry(id.as_str()).or_default();
            e.0 += 1;
            e.1 += usize::from(r.success);
        }
    }
    let mut top: Vec<MemoryUse> = per
        .into_iter()
        .map(|(id, (uses, successes))| MemoryUse {
            id: id.to_string(),
            text: text_of(id).unwrap_or_else(|| "(deleted)".into()),
            uses,
            successes,
        })
        .collect();
    top.sort_by(|a, b| b.uses.cmp(&a.uses).then(a.id.cmp(&b.id)));
    top.truncate(10);
    ImpactReport { with_memory: w, no_memory: n, held_out: h, control, lift_pts, verdict: verdict_text, top_memories: top }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::Message;

    fn row(used: bool, held: bool, ok: bool) -> MemoryOutcome {
        MemoryOutcome {
            ts: 0,
            provider: "p".into(),
            model: "m".into(),
            memory_used: used,
            held_out: held,
            recalled: usize::from(used || held),
            ids: if used { vec!["mem_a".into()] } else { vec![] },
            success: ok,
            hit_turn_limit: false,
            turns: 3,
            tool_calls: 2,
            elapsed_ms: 1000,
        }
    }

    #[test]
    fn inject_targets_last_user_message_only() {
        let mut req = LlmRequest {
            messages: vec![Message::system("sys"), Message::user("first"), Message::assistant("a"), Message::user("fix the build")],
            ..Default::default()
        };
        let mc = MemoryContext { block: render_block(&[("fact".into(), "CI is disabled".into())]), ids: vec!["x".into()], eligible: true, ..Default::default() };
        inject(&mut req, &mc);
        assert_eq!(req.messages[0].content, "sys");
        assert_eq!(req.messages[1].content, "first");
        assert!(req.messages[3].content.starts_with("fix the build\n\nRelevant memory"));
        assert!(req.messages[3].content.contains("- [fact] CI is disabled"));
    }

    #[test]
    fn report_prefers_holdout_control_and_needs_enough_runs() {
        let mut rows: Vec<MemoryOutcome> = (0..6).map(|i| row(true, false, i < 5)).collect();
        rows.extend((0..6).map(|i| row(false, true, i < 2)));
        rows.extend((0..6).map(|_| row(false, false, true)));
        let r = impact_from_rows(&rows, |_| Some("CI is disabled".into()));
        assert_eq!(r.control, "held_out");
        assert_eq!(r.with_memory.runs, 6);
        assert_eq!(r.held_out.runs, 6);
        let lift = r.lift_pts.unwrap();
        assert!((lift - 50.0).abs() < 1e-6, "{lift}");
        assert!(r.verdict.starts_with("Memory helps"), "{}", r.verdict);
        assert_eq!(r.top_memories[0].uses, 6);

        let r = impact_from_rows(&rows[..3], |_| None);
        assert!(r.verdict.starts_with("Not enough data"), "{}", r.verdict);
    }

    #[tokio::test]
    async fn chat_is_not_recalled_and_tasks_record_outcomes() {
        let dir = std::env::temp_dir().join(format!("arh_memctx_{}", crate::osar_core::now_ms()));
        let h = Harness::boot_with(dir.clone(), false, false).await.unwrap();
        h.mem
            .add(NS, crate::arh_memory::Kind::Fact, "The deploy script lives in scripts/deploy.ps1", Default::default())
            .await
            .unwrap();
        let chat = h.memory_context("thanks").await;
        assert!(!chat.eligible && !chat.used());
        let task = h.memory_context("run the deploy script for staging").await;
        assert!(task.eligible);
        assert!(task.used(), "relevant fact should be recalled");
        assert!(task.block.contains("scripts/deploy.ps1"));
        let unrelated = h.memory_context("fix the login bug on the payment page").await;
        assert!(unrelated.eligible && !unrelated.used(), "unrelated task must not get memories: {}", unrelated.block);
        let agent = Agent { provider: "p".into(), model: "m".into(), ..Default::default() };
        h.record_memory_outcome(&task, &agent, None);
        h.record_memory_outcome(&chat, &agent, None);
        let rep = h.memory_impact();
        assert_eq!(rep.with_memory.runs, 1);
        assert_eq!(rep.with_memory.successes, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
