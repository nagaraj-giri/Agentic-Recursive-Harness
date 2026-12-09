//! # optimizer — Closed-Loop Self-Improvement (`arh optimize` / `/optimize`)
//!
//! Connects ARH's production execution ledger (`osar.db`) to **Microsoft SkillOpt** and
//! **Google RRSI (arXiv:2609.24972)** in one deterministic, safe offline optimization cycle:
//! 1. Scans `osar.db` for recent failed jobs & step failures and extracts `FailureTrace`s.
//! 2. Proposes a compact candidate `SkillPatch` via `propose_patch_from_failures` under RRSI's
//!    temporally annealed edit budget.
//! 3. Screens it with the RRSI critic (leakage, bloat, edit budget) and filters edits the gate
//!    already rejected (SkillOpt rejected-edit memory).
//! 4. Promotion happens only in `apply_validated_patch`, from real held-out pass rates of the
//!    frozen target model (SkillOpt validation gate + RRSI noise band and cost rule). Promotions
//!    are logged as immutable audit events in `osar.db`.
use crate::arh_harness::context::classify_failure;
use crate::arh_harness::skill_opt::{
    apply_patch, critique_patch, evaluate_skill_promotion, propose_patch_from_failures,
    CriticReport, FailureTrace, RrsiConfig, Skill, SkillPatch, SkillPromotionDecision,
    ValidationMetrics,
};
use crate::arh_harness::Harness;
use crate::osar_core::JobStatus;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationReport {
    pub dry_run: bool,
    pub jobs_scanned: usize,
    pub failures_analyzed: usize,
    pub candidate_skill_id: Option<String>,
    pub proposed_edits: usize,
    pub critic_passed: bool,
    pub critic_issues: Vec<String>,
    pub promoted: bool,
    pub summary: String,
}

/// Run one closed-loop RRSI + SkillOpt optimization pass over recent jobs in `osar.db`.
pub fn run_optimization_cycle(harness: &Harness, dry_run: bool) -> OptimizationReport {
    let jobs = harness.rt.store.jobs(None, 50).unwrap_or_default();
    let jobs_scanned = jobs.len();

    let mut traces: Vec<FailureTrace> = Vec::new();
    for j in &jobs {
        if matches!(j.status, JobStatus::Failed | JobStatus::Cancelled) {
            let steps = harness.rt.store.steps(&j.id).unwrap_or_default();
            let err_step = steps.iter().rev().find(|s| {
                let st = s["status"].as_str().unwrap_or("");
                st == "error" || st == "failed" || st == "denied"
            });
            let tool_name = err_step
                .and_then(|s| s["kind"].as_str())
                .unwrap_or("runtime")
                .to_string();
            let err_msg = err_step
                .and_then(|s| s["summary"].as_str())
                .or(j.result.as_deref())
                .unwrap_or("job failed without diagnostic")
                .to_string();
            traces.push(FailureTrace {
                task_summary: j.title.clone(),
                tool_name,
                failure_class: classify_failure(&err_msg),
                error_message: err_msg,
                turns_spent: steps.len().max(1),
                tokens_spent: 0,
            });
        }
    }

    let failures_analyzed = traces.len();
    if traces.is_empty() {
        return OptimizationReport {
            dry_run,
            jobs_scanned,
            failures_analyzed: 0,
            candidate_skill_id: None,
            proposed_edits: 0,
            critic_passed: true,
            critic_issues: vec![],
            promoted: false,
            summary: format!(
                "Scanned {jobs_scanned} job(s): 0 failure traces found — current skills are healthy (no patch needed)."
            ),
        };
    }

    let target_skill: Skill = harness
        .skills
        .list()
        .into_iter()
        .find(|s| s.id == "coding-verify")
        .or_else(|| harness.skills.list().into_iter().next())
        .unwrap_or_else(|| Skill {
            id: "coding-verify".into(),
            name: "Verify Before Finishing".into(),
            version: 1,
            triggers: vec!["code".into(), "edit".into(), "fix".into(), "test".into()],
            body: "Inspect relevant files before editing and run local build/test probes before claiming completion.".into(),
            stats: Default::default(),
        });

    let round = target_skill.version.saturating_sub(1);
    // SkillOpt rejected-edit memory: never re-propose an edit the gate already turned down.
    let rejected = harness.skills.rejected_edits(&target_skill.id);
    let patch = propose_patch_from_failures(&target_skill, &traces, round).and_then(|mut p| {
        p.edits.retain(|e| !rejected.contains(&serde_json::to_value(e).map(|v| v.to_string()).unwrap_or_default()));
        (!p.edits.is_empty()).then_some(p)
    });
    let Some(patch) = patch else {
        return OptimizationReport {
            dry_run,
            jobs_scanned,
            failures_analyzed,
            candidate_skill_id: Some(target_skill.id),
            proposed_edits: 0,
            critic_passed: true,
            critic_issues: vec![],
            promoted: false,
            summary: format!(
                "Analyzed {failures_analyzed} failure trace(s): all actionable patterns are already covered by existing skills."
            ),
        };
    };
    let proposed_edits = patch.edits.len();

    // Screen with the RRSI critic before any validation compute is spent (leakage / bloat / budget).
    let cfg = RrsiConfig::default();
    let critic = match apply_patch(&target_skill, &patch) {
        Ok(cand) => critique_patch(&target_skill, &cand, &patch, &cfg),
        Err(e) => CriticReport { accepted: false, specificity_penalty: 1.0, delta_tokens: 0, edit_budget_allowed: 0, reasons: vec![e] },
    };
    if !critic.accepted && !dry_run {
        let _ = harness.skills.record_rejection(&patch, &format!("critic: {}", critic.reasons.join("; ")));
    }

    // SkillOpt: promotion needs the frozen target model to run baseline and candidate on held-out
    // tasks. This cycle only has failure traces, so it proposes; `apply_validated_patch` decides once
    // an eval run (e.g. `arh eval`) supplies real pass rates. It never promotes on invented numbers.
    let summary = if critic.accepted {
        format!(
            "Proposed {proposed_edits} edit(s) for `{}` from {failures_analyzed} failure trace(s) ({}). Not promoted: needs validation on held-out tasks (min {} cases each for baseline and candidate).",
            target_skill.id, patch.rationale, cfg.min_validation_cases
        )
    } else {
        format!(
            "Candidate patch for `{}` rejected by RRSI critic: {}",
            target_skill.id,
            critic.reasons.join("; ")
        )
    };

    OptimizationReport {
        dry_run,
        jobs_scanned,
        failures_analyzed,
        candidate_skill_id: Some(target_skill.id),
        proposed_edits,
        critic_passed: critic.accepted,
        critic_issues: critic.reasons,
        promoted: false,
        summary,
    }
}

/// SkillOpt validation gate with real evidence: `base_val`/`cand_val` must come from running the
/// frozen target model on the same held-out tasks with the current and the candidate skill.
/// Promotes on strict improvement beyond the RRSI noise band (or a within-band cost cut);
/// otherwise records the rejected edits so they are never proposed again.
pub fn apply_validated_patch(
    harness: &Harness,
    patch: &SkillPatch,
    base_val: ValidationMetrics,
    cand_val: ValidationMetrics,
    dry_run: bool,
) -> SkillPromotionDecision {
    let cfg = RrsiConfig::default();
    let Some(base) = harness.skills.load(&patch.skill_id) else {
        return SkillPromotionDecision {
            promoted: false,
            baseline_score: 0.0,
            candidate_score: 0.0,
            critic: CriticReport { accepted: false, specificity_penalty: 0.0, delta_tokens: 0, edit_budget_allowed: 0, reasons: vec!["unknown skill".into()] },
            reason: format!("skill `{}` not found", patch.skill_id),
            resulting_skill: None,
        };
    };
    let decision = evaluate_skill_promotion(&base, patch, base_val, cand_val, &cfg);
    if dry_run {
        return decision;
    }
    if decision.promoted {
        if let Some(updated) = &decision.resulting_skill {
            if harness.skills.save(updated).is_ok() {
                let _ = harness.rt.store.audit(
                    "arh-optimizer",
                    "skill.promote",
                    &updated.id,
                    &json!({"version": updated.version, "edits": patch.edits.len(), "reason": decision.reason}),
                );
            }
        }
    } else if !decision.reason.starts_with("not enough validation evidence") {
        // Only evidence-based rejections are remembered; missing evidence is not a verdict.
        let _ = harness.skills.record_rejection(patch, &decision.reason);
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn optimization_cycle_handles_clean_store_and_dry_run_safely() {
        let dir = std::env::temp_dir().join(format!("arh_opt_{}", crate::osar_core::new_id("t")));
        let h = Harness::boot(dir.clone(), false).await.unwrap();
        let rep = run_optimization_cycle(&h, true);
        assert!(rep.dry_run);
        assert!(rep.critic_passed);
        assert!(!rep.promoted);
        assert!(rep.summary.contains("healthy"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
