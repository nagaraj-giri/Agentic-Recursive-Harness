//! DREAM-RSI inspired Offline Replay Worlds & Closed-Loop Policy Verification.
//!
//! Turns completed OSAR jobs from `osar.db` into frozen, zero-cost replay worlds (`ReplayWorld`)
//! so candidate harness policies (`HarnessPolicy`) and learned lessons can be evaluated across all
//! historical worlds over a budget-preference `beta` sweep before promotion—with zero LLM rollout cost.
use crate::osar_core::{new_id, now_ms, JobStatus, Result};
use crate::osar_runtime::compact::{classify_failure, FailureClass};
use crate::osar_store::Store;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_BETA_GRID: &[f64] = &[0.0, 0.25, 0.5, 0.75, 1.0];
pub const DEFAULT_PARALLEL_LAMBDA: f64 = 0.05;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayStep {
    pub phase: Option<usize>,
    pub kind: String,
    pub status: String,
    pub summary: String,
    #[serde(default)] pub failure_class: Option<FailureClass>,
    pub output_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayWorld {
    pub id: String,
    pub job_id: String,
    pub request: String,
    pub status: String,
    pub succeeded: bool,
    pub total_steps: usize,
    pub repairable_errors: usize,
    pub hard_errors: usize,
    pub env_errors: usize,
    pub est_tokens: u64,
    pub steps: Vec<ReplayStep>,
    pub created_at: i64,
}

/// Tunable programmable harness policy (evolvable offline across replay worlds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessPolicy {
    pub version: u32,
    /// Budget / patience scalar in `[0.0, 1.0]` (low = fast/frugal, high = deeper/more patient).
    pub beta: f64,
    pub max_turns_frontier: u32,
    pub max_turns_standard: u32,
    pub compaction_threshold_tokens: u64,
    pub max_repairable_retries: u32,
    pub frontier_lean_mode: bool,
    pub parallel_workers: u32,
}

impl Default for HarnessPolicy {
    fn default() -> Self {
        Self {
            version: 1,
            beta: 0.6,
            max_turns_frontier: 24,
            max_turns_standard: 12,
            compaction_threshold_tokens: 48_000,
            max_repairable_retries: 3,
            frontier_lean_mode: true,
            parallel_workers: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldReplayOutcome {
    pub world_id: String,
    pub attainment: f64,
    pub steps_spent: usize,
    pub sequential_rounds: usize,
    pub avoided_hard_waste: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BetaPoint {
    pub beta: f64,
    pub mean_attainment: f64,
    pub mean_work_ratio: f64,
    pub parallel_penalty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyEvalReport {
    pub policy_version: u32,
    pub worlds_evaluated: usize,
    pub pass_rate: f64,
    pub pareto_auc: f64,
    pub parallel_penalty: f64,
    pub pareto_reward: f64,
    pub sweep: Vec<BetaPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromotionDecision {
    pub promoted: bool,
    pub reason: String,
    pub incumbent: PolicyEvalReport,
    pub candidate: PolicyEvalReport,
}

/// Export a completed job from `osar.db` into a frozen, zero-cost [`ReplayWorld`].
pub fn export_replay_world(store: &Store, job_id: &str) -> Result<ReplayWorld> {
    let job = store.job(job_id)?;
    let rows = store.steps(job_id)?;
    let mut steps = Vec::with_capacity(rows.len());
    let mut repairable_errors = 0usize;
    let mut hard_errors = 0usize;
    let mut env_errors = 0usize;
    let mut total_chars = 0usize;

    for r in &rows {
        let kind = r["kind"].as_str().unwrap_or("llm").to_string();
        let status = r["status"].as_str().unwrap_or("done").to_string();
        let summary = r["summary"].as_str().unwrap_or("").to_string();
        let out_str = r["output"].as_str().unwrap_or("");
        let out_chars = out_str.chars().count();
        total_chars += out_chars + summary.len();

        let is_err = status == "error"
            || out_str.starts_with("ERROR:")
            || out_str.starts_with("DENIED by policy:")
            || out_str.contains("\"ok\":false");
        let failure_class = if is_err {
            let cls = classify_failure(if out_str.is_empty() { &summary } else { out_str });
            match cls {
                FailureClass::RepairableToolError | FailureClass::TransientNetwork => repairable_errors += 1,
                FailureClass::HardUnrecoverable => hard_errors += 1,
                FailureClass::EnvOrAuthError => env_errors += 1,
            }
            Some(cls)
        } else {
            None
        };
        steps.push(ReplayStep {
            phase: r["phase"].as_u64().map(|p| p as usize),
            kind,
            status,
            summary,
            failure_class,
            output_chars: out_chars,
        });
    }

    Ok(ReplayWorld {
        id: new_id("wld"),
        job_id: job.id,
        request: job.request,
        status: job.status.as_str().to_string(),
        succeeded: matches!(job.status, JobStatus::Done),
        total_steps: steps.len(),
        repairable_errors,
        hard_errors,
        env_errors,
        est_tokens: (total_chars / 4) as u64,
        steps,
        created_at: now_ms(),
    })
}

/// Persist a frozen replay world into `<dir>/<job_id>.json`.
pub fn save_replay_world(dir: &Path, world: &ReplayWorld) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let safe_id: String = world
        .job_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let path = dir.join(format!("{safe_id}.json"));
    let body = serde_json::to_string_pretty(world)?;
    std::fs::write(&path, body)?;
    Ok(path)
}

/// Load all frozen replay worlds from `<dir>/*.json`.
pub fn load_replay_pool(dir: &Path) -> Vec<ReplayWorld> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = vec![];
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(raw) = std::fs::read_to_string(&p) {
                if let Ok(w) = serde_json::from_str::<ReplayWorld>(&raw) {
                    out.push(w);
                }
            }
        }
    }
    out.sort_by_key(|w| w.created_at);
    out
}

/// Deterministic zero-cost replay of `policy` at budget preference `beta` on one frozen [`ReplayWorld`].
pub fn simulate_policy_on_world(policy: &HarnessPolicy, world: &ReplayWorld, beta: f64) -> WorldReplayOutcome {
    let b = beta.clamp(0.0, 1.0);
    let base_budget = if policy.frontier_lean_mode {
        policy.max_turns_frontier
    } else {
        policy.max_turns_standard
    }.max(1) as f64;
    // Schedule budget from beta: low beta = tight/frugal, high beta = patient/full budget
    let effective_budget = ((0.35 + 0.65 * b) * base_budget).round().max(1.0) as usize;
    let repair_allowance = (((0.4 + 0.6 * b) * (policy.max_repairable_retries as f64)).round() as usize).max(1);

    let mut steps_spent = 0usize;
    let mut repairable_seen = 0usize;
    let mut avoided_hard_waste = 0usize;
    let mut stopped_early_on_hard = false;

    for s in &world.steps {
        if steps_spent >= effective_budget {
            break;
        }
        steps_spent += 1;
        if let Some(cls) = s.failure_class {
            match cls {
                FailureClass::HardUnrecoverable | FailureClass::EnvOrAuthError => {
                    // Stop wasting retries after a hard policy/auth block.
                    let remaining = world.total_steps.saturating_sub(steps_spent);
                    avoided_hard_waste = remaining;
                    stopped_early_on_hard = true;
                    break;
                }
                FailureClass::RepairableToolError | FailureClass::TransientNetwork => {
                    repairable_seen += 1;
                    if repairable_seen > repair_allowance {
                        break;
                    }
                }
            }
        }
    }

    let reached_end = steps_spent >= world.total_steps || world.total_steps == 0;
    let attainment = if world.succeeded {
        if reached_end { 1.0 } else { (steps_spent as f64 / world.total_steps.max(1) as f64) * 0.6 }
    } else if stopped_early_on_hard && avoided_hard_waste > 0 {
        // Properly recognizing an unrecoverable block early is rewarded vs. burning turns.
        0.5
    } else {
        0.0
    };

    let workers = policy.parallel_workers.max(1) as usize;
    let sequential_rounds = if steps_spent == 0 {
        0
    } else {
        (steps_spent + workers - 1) / workers
    };

    WorldReplayOutcome {
        world_id: world.id.clone(),
        attainment,
        steps_spent,
        sequential_rounds,
        avoided_hard_waste,
    }
}

/// Evaluate `policy` across all accumulated replay worlds over a `beta` sweep using DREAM-RSI's
/// Pareto objective: `pareto_reward = pareto_auc - lambda * parallel_penalty`.
pub fn evaluate_policy_on_pool(
    policy: &HarnessPolicy,
    worlds: &[ReplayWorld],
    lambda: f64,
) -> PolicyEvalReport {
    if worlds.is_empty() {
        return PolicyEvalReport {
            policy_version: policy.version,
            worlds_evaluated: 0,
            pass_rate: 0.0,
            pareto_auc: 0.0,
            parallel_penalty: 0.0,
            pareto_reward: 0.0,
            sweep: vec![],
        };
    }

    let mut sweep = Vec::with_capacity(DEFAULT_BETA_GRID.len());
    for &beta in DEFAULT_BETA_GRID {
        let mut att_sum = 0.0;
        let mut work_sum = 0.0;
        let mut par_sum = 0.0;
        for w in worlds {
            let out = simulate_policy_on_world(policy, w, beta);
            att_sum += out.attainment;
            work_sum += (out.steps_spent as f64) / (w.total_steps.max(1) as f64);
            par_sum += if out.steps_spent > 0 {
                (out.sequential_rounds as f64) / (out.steps_spent as f64)
            } else {
                0.0
            };
        }
        let n = worlds.len() as f64;
        sweep.push(BetaPoint {
            beta,
            mean_attainment: att_sum / n,
            mean_work_ratio: work_sum / n,
            parallel_penalty: par_sum / n,
        });
    }

    // Quality-efficiency score across the beta sweep: reward high attainment with lower work ratio.
    let pareto_auc = sweep
        .iter()
        .map(|p| (p.mean_attainment * (1.0 - 0.25 * p.mean_work_ratio.min(1.0))).max(0.0))
        .sum::<f64>()
        / (sweep.len() as f64);
    let parallel_penalty = sweep.iter().map(|p| p.parallel_penalty).sum::<f64>() / (sweep.len() as f64);
    let pareto_reward = pareto_auc - lambda.max(0.0) * parallel_penalty;

    // Pass rate at the policy's own baked-in default beta
    let default_passes = worlds
        .iter()
        .filter(|w| simulate_policy_on_world(policy, w, policy.beta).attainment >= 0.99)
        .count();
    let pass_rate = (default_passes as f64) / (worlds.len() as f64);

    PolicyEvalReport {
        policy_version: policy.version,
        worlds_evaluated: worlds.len(),
        pass_rate,
        pareto_auc,
        parallel_penalty,
        pareto_reward,
        sweep,
    }
}

/// Promote `candidate` only if it beats `incumbent` on the frozen replay pool without regressing pass rate.
pub fn promote_if_better(
    incumbent: &HarnessPolicy,
    candidate: &HarnessPolicy,
    worlds: &[ReplayWorld],
    lambda: f64,
) -> PromotionDecision {
    let inc = evaluate_policy_on_pool(incumbent, worlds, lambda);
    let cand = evaluate_policy_on_pool(candidate, worlds, lambda);
    if worlds.is_empty() {
        return PromotionDecision {
            promoted: false,
            reason: "no replay worlds available yet; keeping incumbent".into(),
            incumbent: inc,
            candidate: cand,
        };
    }
    if cand.pass_rate + 1e-9 < inc.pass_rate {
        return PromotionDecision {
            promoted: false,
            reason: format!(
                "rejected: pass rate regressed ({:.1}% -> {:.1}%)",
                inc.pass_rate * 100.0,
                cand.pass_rate * 100.0
            ),
            incumbent: inc,
            candidate: cand,
        };
    }
    if cand.pareto_reward > inc.pareto_reward + 1e-6 {
        PromotionDecision {
            promoted: true,
            reason: format!(
                "promoted v{}: pareto_reward improved {:.4} -> {:.4}",
                candidate.version, inc.pareto_reward, cand.pareto_reward
            ),
            incumbent: inc,
            candidate: cand,
        }
    } else {
        PromotionDecision {
            promoted: false,
            reason: format!(
                "kept incumbent v{}: candidate reward {:.4} did not beat {:.4}",
                incumbent.version, cand.pareto_reward, inc.pareto_reward
            ),
            incumbent: inc,
            candidate: cand,
        }
    }
}

/// Deterministic quality gate for post-job `reflect()` lessons before persisting to long-term memory.
/// Rejects task-specific noise, demo/test artifacts, vague praise, and non-actionable statements.
pub fn verify_lesson_candidate(lesson: &str) -> std::result::Result<(), &'static str> {
    let t = lesson.trim();
    if t.len() < 16 || t.len() > 360 {
        return Err("lesson length out of bounds (16..360 chars)");
    }
    let low = t.to_lowercase();
    const NOISE: &[&str] = &[
        "tool test", "smoke test", "[test]", "uat digest", "great job", "well done",
        "successfully completed", "user asked", "the user wanted", "team has 10",
    ];
    if NOISE.iter().any(|n| low.contains(n)) {
        return Err("contains test/demo or task-specific noise");
    }
    // Must contain an actionable verb/directive so it generalizes as a reusable rule
    const ACTIONABLE: &[&str] = &[
        "always", "never", "avoid", "check", "verify", "use ", "prefer", "validate",
        "before", "when ", "if ", "ensure", "retry", "prune", "inspect", "include", "set ",
    ];
    if !ACTIONABLE.iter().any(|a| low.contains(a)) {
        return Err("not an actionable reusable rule");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_world(id: &str, ok: bool, n_steps: usize, hard_at: Option<usize>) -> ReplayWorld {
        let mut steps = vec![];
        for i in 0..n_steps {
            let fc = if hard_at == Some(i) {
                Some(FailureClass::HardUnrecoverable)
            } else {
                None
            };
            steps.push(ReplayStep {
                phase: Some(0),
                kind: "tool".into(),
                status: if fc.is_some() { "error".into() } else { "done".into() },
                summary: format!("step {i}"),
                failure_class: fc,
                output_chars: 400,
            });
        }
        ReplayWorld {
            id: id.into(),
            job_id: format!("job_{id}"),
            request: "test".into(),
            status: if ok { "done".into() } else { "failed".into() },
            succeeded: ok,
            total_steps: n_steps,
            repairable_errors: 0,
            hard_errors: usize::from(hard_at.is_some()),
            env_errors: 0,
            est_tokens: (n_steps * 100) as u64,
            steps,
            created_at: 1,
        }
    }

    #[test]
    fn promotes_higher_parallelism_policy_and_rejects_regression() {
        let worlds = vec![
            mk_world("w1", true, 8, None),
            mk_world("w2", true, 6, None),
            mk_world("w3", false, 5, Some(1)),
        ];
        let serial = HarnessPolicy { version: 1, parallel_workers: 1, ..Default::default() };
        let parallel = HarnessPolicy { version: 2, parallel_workers: 4, ..Default::default() };
        let dec = promote_if_better(&serial, &parallel, &worlds, DEFAULT_PARALLEL_LAMBDA);
        assert!(dec.promoted, "expected promotion: {}", dec.reason);

        // Starved policy that cannot finish w1/w2 must be rejected
        let starved = HarnessPolicy { version: 3, max_turns_frontier: 2, ..parallel.clone() };
        let dec2 = promote_if_better(&parallel, &starved, &worlds, DEFAULT_PARALLEL_LAMBDA);
        assert!(!dec2.promoted, "expected rejection: {}", dec2.reason);
    }

    #[test]
    fn lesson_gate_filters_noise_and_accepts_actionable_rules() {
        assert!(verify_lesson_candidate("Always validate JSON schema before calling workflow.create.").is_ok());
        assert!(verify_lesson_candidate("Great job! The user asked for a tool test.").is_err());
        assert!(verify_lesson_candidate("too short").is_err());
    }
}
