//! # skill_opt — Self-Evolving Skill Optimization & Regularized Recursive Self-Improvement
//!
//! Synthesizes three research paradigms into one deterministic, OOD-safe engine for ARH:
//! 1. **Microsoft SkillOpt / AGL-SKILL**: treats reusable agent skill documents as trainable
//!    text-space parameters updated via Forward → Backward (failure attribution) → Patch → Validation Gate.
//! 2. **Google RRSI (arXiv:2609.24972)**: prevents OOD overfitting during recursive self-improvement
//!    via a temporally annealed edit budget, a specificity/overfit Critic, and a token-parsimony
//!    Pareto objective (`val_pass - lambda_tok * delta_tokens - lambda_overfit * specificity`).
//! 3. **Google Harness² (arXiv:2610.14224)**: dual-level open-world recursion — task-level
//!    *Propose–Probe–Compose* verification probes (no answer keys needed) + harnessing-level
//!    distillation of verified patterns into versioned `Skill` files.
use crate::arh_harness::context::FailureClass;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// A trainable skill document stored as versioned Markdown/JSON under `<data_dir>/skills/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    /// Trigger keywords / task domains (e.g. `["rust", "cargo", "edit", "refactor"]`).
    pub triggers: Vec<String>,
    pub version: u32,
    /// Concise, actionable strategy rules (kept lean per FreeHand & RRSI parsimony).
    pub body: String,
    #[serde(default)]
    pub stats: SkillStats,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillStats {
    pub uses: u64,
    pub passes: u64,
    pub avg_tokens: u64,
}

impl Skill {
    /// Approximate token budget consumed when injected into a prompt (~4 chars/token).
    pub fn token_estimate(&self) -> usize {
        (self.name.len() + self.body.len()) / 4 + 16
    }

    /// Render a compact, FreeHand-friendly block for system prompt injection.
    pub fn render_compact(&self) -> String {
        format!("### Skill: {} (v{})\n{}\n", self.name, self.version, self.body.trim())
    }
}

/// Atomic text-space edit proposed by SkillOpt's Backward/Update pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SkillEdit {
    AddRule { rule: String },
    ReplaceRule { old_substring: String, new_text: String },
    DeleteRule { target_substring: String },
}

/// Candidate patch proposing one or more atomic edits to a `Skill`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPatch {
    pub skill_id: String,
    pub round: u32,
    pub rationale: String,
    pub edits: Vec<SkillEdit>,
}

/// Structured trajectory failure trace fed into the Backward pass (textual gradient).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailureTrace {
    pub task_summary: String,
    pub tool_name: String,
    pub error_message: String,
    pub failure_class: FailureClass,
    pub turns_spent: usize,
    pub tokens_spent: u64,
}

/// Held-out validation metrics before/after applying a candidate `SkillPatch`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ValidationMetrics {
    pub pass_rate: f64,
    pub avg_tokens: f64,
    pub avg_cost_usd: f64,
    pub cases_evaluated: usize,
}

/// Google RRSI (arXiv:2609.24972) regularization hyperparameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RrsiConfig {
    /// Maximum atomic edits allowed at round 0.
    pub initial_edit_budget: usize,
    /// Minimum atomic edits allowed in late rounds.
    pub min_edit_budget: usize,
    /// Geometric annealing decay per self-improvement round (e.g. 0.72).
    pub budget_decay: f64,
    /// Penalty weight per 100 added skill tokens (enforces ~30% leaner policies).
    pub lambda_token_bloat: f64,
    /// Penalty weight for benchmark-specific / overfit phrasing.
    pub lambda_overfit: f64,
    /// Hard ceiling on specificity penalty (above this, Critic rejects outright).
    pub max_specificity: f64,
    /// Hard cap on any single skill body in estimated tokens (FreeHand anti-cage bound).
    pub max_skill_tokens: usize,
    /// RRSI noise band δ: pass-rate changes this small are indistinguishable from rerun noise.
    /// The effective band is `max(noise_band, 1/cases)`: one flipped case is never "improvement".
    pub noise_band: f64,
    /// SkillOpt/RRSI: no promotion without at least this many validation cases on each side.
    pub min_validation_cases: usize,
    /// RRSI gain-dependent cost rule: extra cost allowed = `cost_allowance + cost_per_gain * gain`.
    pub cost_allowance: f64,
    pub cost_per_gain: f64,
}

impl Default for RrsiConfig {
    fn default() -> Self {
        Self {
            initial_edit_budget: 3,
            min_edit_budget: 1,
            budget_decay: 0.72,
            lambda_token_bloat: 0.08,
            lambda_overfit: 0.25,
            max_specificity: 0.35,
            max_skill_tokens: 350,
            noise_band: 0.05,
            min_validation_cases: 5,
            cost_allowance: 0.10,
            cost_per_gain: 1.0,
        }
    }
}

/// Output of the RRSI Critic screening a candidate `SkillPatch` for OOD generalization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticReport {
    pub accepted: bool,
    pub specificity_penalty: f64,
    pub delta_tokens: i64,
    pub edit_budget_allowed: usize,
    pub reasons: Vec<String>,
}

/// Decision produced by the RRSI + SkillOpt Validation Gate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPromotionDecision {
    pub promoted: bool,
    pub baseline_score: f64,
    pub candidate_score: f64,
    pub critic: CriticReport,
    pub reason: String,
    pub resulting_skill: Option<Skill>,
}

/// Temporally annealed edit budget (Google RRSI): shrinks from `initial_edit_budget` down to
/// `min_edit_budget` across recursive rounds so updates stay small, atomic, and attributable.
pub fn annealed_edit_budget(cfg: &RrsiConfig, round: u32) -> usize {
    let decayed = (cfg.initial_edit_budget as f64) * cfg.budget_decay.powi(round as i32);
    (decayed.round() as usize).clamp(cfg.min_edit_budget.max(1), cfg.initial_edit_budget.max(1))
}

/// Apply atomic `SkillEdit`s to a skill, returning a new candidate `Skill` with incremented version.
pub fn apply_patch(base: &Skill, patch: &SkillPatch) -> Result<Skill, String> {
    let mut body = base.body.clone();
    for edit in &patch.edits {
        match edit {
            SkillEdit::AddRule { rule } => {
                let r = rule.trim();
                if r.is_empty() {
                    return Err("empty rule in AddRule".into());
                }
                if body.to_lowercase().contains(&r.to_lowercase()) {
                    return Err("duplicate rule already present in skill".into());
                }
                if !body.ends_with('\n') && !body.is_empty() {
                    body.push('\n');
                }
                if r.starts_with("- ") || r.starts_with("* ") {
                    body.push_str(r);
                } else {
                    body.push_str("- ");
                    body.push_str(r);
                }
                body.push('\n');
            }
            SkillEdit::ReplaceRule { old_substring, new_text } => {
                if !body.contains(old_substring.as_str()) {
                    return Err(format!("ReplaceRule target not found: {old_substring}"));
                }
                body = body.replacen(old_substring.as_str(), new_text.trim(), 1);
            }
            SkillEdit::DeleteRule { target_substring } => {
                if !body.contains(target_substring.as_str()) {
                    return Err(format!("DeleteRule target not found: {target_substring}"));
                }
                let kept: Vec<&str> = body
                    .lines()
                    .filter(|l| !l.contains(target_substring.as_str()))
                    .collect();
                body = kept.join("\n");
                if !body.is_empty() {
                    body.push('\n');
                }
            }
        }
    }
    Ok(Skill {
        id: base.id.clone(),
        name: base.name.clone(),
        triggers: base.triggers.clone(),
        version: base.version + 1,
        body,
        stats: base.stats.clone(),
    })
}

/// Google RRSI Critic & Pruner: detects benchmark-specific overfit patterns, hardcoded paths,
/// task-ID memorization, trivial fluff, and token bloat before spending validation compute.
pub fn critique_patch(base: &Skill, candidate: &Skill, patch: &SkillPatch, cfg: &RrsiConfig) -> CriticReport {
    let budget = annealed_edit_budget(cfg, patch.round);
    let mut reasons = Vec::new();
    let mut specificity = 0.0f64;

    if patch.edits.is_empty() {
        reasons.push("patch contains zero edits".into());
    }
    if patch.edits.len() > budget {
        reasons.push(format!(
            "edit count {} exceeds RRSI annealed budget {} for round {}",
            patch.edits.len(),
            budget,
            patch.round
        ));
    }

    let cand_tokens = candidate.token_estimate();
    let base_tokens = base.token_estimate();
    let delta_tokens = cand_tokens as i64 - base_tokens as i64;
    if cand_tokens > cfg.max_skill_tokens {
        reasons.push(format!(
            "candidate skill ({cand_tokens} tok) exceeds FreeHand anti-cage cap ({} tok); prune stale rules first",
            cfg.max_skill_tokens
        ));
    }

    // Inspect newly added/replaced text for OOD overfit signals
    for edit in &patch.edits {
        let added = match edit {
            SkillEdit::AddRule { rule } => rule.as_str(),
            SkillEdit::ReplaceRule { new_text, .. } => new_text.as_str(),
            SkillEdit::DeleteRule { .. } => continue,
        };
        let lower = added.to_lowercase();
        // 1. Hardcoded absolute paths or user directories (classic benchmark memorization)
        if added.contains("C:\\") || added.contains("/Users/") || added.contains("/home/") {
            specificity += 0.45;
            reasons.push("contains hardcoded machine/user path (OOD overfit risk)".into());
        }
        // 2. Benchmark / fixture IDs or one-off task references
        for marker in ["task_id", "swe-bench", "fixture_", "test_case_", "case #", "answer is", "expected output is"] {
            if lower.contains(marker) {
                specificity += 0.40;
                reasons.push(format!("references benchmark-specific marker '{marker}'"));
            }
        }
        // 3. Generic praise / non-actionable fluff
        for fluff in ["good job", "great work", "try your best", "be careful and thorough", "always succeed"] {
            if lower.contains(fluff) {
                specificity += 0.30;
                reasons.push(format!("non-actionable generic phrasing '{fluff}'"));
            }
        }
        // 4. Too short to be actionable
        if added.trim().len() < 18 {
            specificity += 0.25;
            reasons.push("rule too short (<18 chars) to be actionable".into());
        }
    }

    let specificity = specificity.min(1.0);
    if specificity > cfg.max_specificity {
        reasons.push(format!(
            "RRSI specificity penalty {specificity:.2} exceeds ceiling {:.2}",
            cfg.max_specificity
        ));
    }

    let accepted = reasons.is_empty();
    CriticReport {
        accepted,
        specificity_penalty: specificity,
        delta_tokens,
        edit_budget_allowed: budget,
        reasons,
    }
}

/// Evaluate a candidate skill patch on held-out validation metrics using the RRSI regularized
/// Pareto objective + SkillOpt strict promotion gate.
pub fn evaluate_skill_promotion(
    base: &Skill,
    patch: &SkillPatch,
    base_val: ValidationMetrics,
    cand_val: ValidationMetrics,
    cfg: &RrsiConfig,
) -> SkillPromotionDecision {
    let candidate = match apply_patch(base, patch) {
        Ok(c) => c,
        Err(e) => {
            return SkillPromotionDecision {
                promoted: false,
                baseline_score: base_val.pass_rate,
                candidate_score: 0.0,
                critic: CriticReport {
                    accepted: false,
                    specificity_penalty: 1.0,
                    delta_tokens: 0,
                    edit_budget_allowed: annealed_edit_budget(cfg, patch.round),
                    reasons: vec![e.clone()],
                },
                reason: format!("patch application failed: {e}"),
                resulting_skill: None,
            };
        }
    };

    let critic = critique_patch(base, &candidate, patch, cfg);
    let token_bloat_penalty = if critic.delta_tokens > 0 {
        cfg.lambda_token_bloat * (critic.delta_tokens as f64 / 100.0)
    } else {
        // Reward pruning rules that maintain accuracy!
        -0.02 * ((-critic.delta_tokens) as f64 / 100.0)
    };
    let baseline_score = base_val.pass_rate;
    let candidate_score =
        cand_val.pass_rate - token_bloat_penalty - cfg.lambda_overfit * critic.specificity_penalty;

    if !critic.accepted {
        return SkillPromotionDecision {
            promoted: false,
            baseline_score,
            candidate_score,
            reason: format!("rejected by RRSI critic: {}", critic.reasons.join("; ")),
            critic,
            resulting_skill: None,
        };
    }

    let reject = |reason: String, critic: CriticReport| SkillPromotionDecision {
        promoted: false,
        baseline_score,
        candidate_score,
        reason,
        critic,
        resulting_skill: None,
    };

    // SkillOpt: an edit is accepted only on measured validation evidence.
    let n = base_val.cases_evaluated.min(cand_val.cases_evaluated);
    if n < cfg.min_validation_cases {
        return reject(
            format!("not enough validation evidence ({n} case(s), need {}); run the candidate on held-out tasks first", cfg.min_validation_cases),
            critic,
        );
    }
    // RRSI noise band: gains inside δ are rerun noise, not improvement.
    let delta = cfg.noise_band.max(1.0 / n as f64);
    let gain = cand_val.pass_rate - base_val.pass_rate;
    if gain < -delta {
        return reject(
            format!("held-out pass rate regressed ({:.3} -> {:.3})", base_val.pass_rate, cand_val.pass_rate),
            critic,
        );
    }

    let token_saved_ratio = if base_val.avg_tokens > 0.0 {
        (base_val.avg_tokens - cand_val.avg_tokens) / base_val.avg_tokens
    } else {
        0.0
    };
    // SkillOpt strict improvement, beyond the noise band.
    let improved_score = gain > delta && candidate_score > baseline_score;
    // RRSI gain-dependent cost rule: a real gain may cost a little more, bounded by the gain.
    if improved_score && base_val.avg_cost_usd > 0.0 {
        let allowed = base_val.avg_cost_usd * (1.0 + cfg.cost_allowance + cfg.cost_per_gain * gain);
        if cand_val.avg_cost_usd > allowed {
            return reject(
                format!("gain {:+.3} does not justify cost ${:.4} -> ${:.4} (allowed ${allowed:.4})", gain, base_val.avg_cost_usd, cand_val.avg_cost_usd),
                critic,
            );
        }
    }
    // RRSI within-band rule: no score credit, but a candidate may win by clearly cutting cost.
    let efficiency_win = !improved_score
        && gain.abs() <= delta
        && gain >= 0.0
        && token_saved_ratio >= 0.08
        && cand_val.avg_cost_usd <= base_val.avg_cost_usd;

    if improved_score || efficiency_win {
        SkillPromotionDecision {
            promoted: true,
            baseline_score,
            candidate_score,
            reason: format!(
                "promoted v{} -> v{} (val pass {:.1}% -> {:.1}%, avg tok {:.0} -> {:.0}, RRSI score {:.3} -> {:.3})",
                base.version,
                candidate.version,
                base_val.pass_rate * 100.0,
                cand_val.pass_rate * 100.0,
                base_val.avg_tokens,
                cand_val.avg_tokens,
                baseline_score,
                candidate_score
            ),
            critic,
            resulting_skill: Some(candidate),
        }
    } else {
        reject(
            format!(
                "insufficient gain: pass {:+.3} within noise band ±{delta:.3} (RRSI score {:.3} vs {:.3}, token savings {:.1}%)",
                gain,
                candidate_score,
                baseline_score,
                token_saved_ratio * 100.0
            ),
            critic,
        )
    }
}

/// Backward pass (textual gradient): distills recurring trajectory failure traces into a minimal,
/// domain-general candidate `SkillPatch` (deterministic offline proposer when no optimizer LLM is needed).
pub fn propose_patch_from_failures(
    skill: &Skill,
    traces: &[FailureTrace],
    round: u32,
) -> Option<SkillPatch> {
    if traces.is_empty() {
        return None;
    }
    let mut repairable_edit_errs = 0usize;
    let mut large_ctx_runs = 0usize;
    let mut hard_retry_waste = 0usize;
    for t in traces {
        let lower = t.error_message.to_lowercase();
        if t.failure_class == FailureClass::RepairableToolError
            && (t.tool_name.contains("edit") || lower.contains("not found") || lower.contains("unique"))
        {
            repairable_edit_errs += 1;
        }
        if t.tokens_spent > 24_000 {
            large_ctx_runs += 1;
        }
        if matches!(t.failure_class, FailureClass::HardUnrecoverable | FailureClass::EnvOrAuthError)
            && t.turns_spent >= 4
        {
            hard_retry_waste += 1;
        }
    }

    let mut edits = Vec::new();
    let mut rationales = Vec::new();
    if repairable_edit_errs > 0 {
        edits.push(SkillEdit::AddRule {
            rule: "Read exact line ranges with `code.read` before calling `code.edit` so target blocks match uniquely.".into(),
        });
        rationales.push(format!("{repairable_edit_errs} repairable edit mismatch failure(s)"));
    }
    if large_ctx_runs > 0 {
        edits.push(SkillEdit::AddRule {
            rule: "Call `context.prune` with a concise checkpoint summary once working context exceeds 16K tokens.".into(),
        });
        rationales.push(format!("{large_ctx_runs} high-token trajectory run(s)"));
    }
    if hard_retry_waste > 0 {
        edits.push(SkillEdit::AddRule {
            rule: "Stop retrying immediately on policy denial or missing auth/env errors; surface the exact precondition to the user.".into(),
        });
        rationales.push(format!("{hard_retry_waste} wasted retry run(s) on hard blockers"));
    }

    if edits.is_empty() {
        return None;
    }
    let budget = annealed_edit_budget(&RrsiConfig::default(), round);
    edits.truncate(budget);
    Some(SkillPatch {
        skill_id: skill.id.clone(),
        round,
        rationale: rationales.join("; "),
        edits,
    })
}

/// Google Harness² (arXiv:2610.14224) Task-Level Probe: detects cheap, zero-answer-key executable
/// verification commands available in `workdir` (Cargo, Node/TS, Python/pytest, Go) so the harness
/// can probe real behavioral contrasts on open-world tasks without ground-truth test keys.
pub fn detect_open_world_probes(workdir: &Path) -> Vec<(&'static str, &'static str)> {
    let mut probes = Vec::new();
    if workdir.join("Cargo.toml").is_file() {
        probes.push(("rust-check", "cargo check --tests"));
    }
    if workdir.join("package.json").is_file() {
        if workdir.join("tsconfig.json").is_file() {
            probes.push(("ts-typecheck", "npx tsc --noEmit"));
        }
        probes.push(("npm-test", "npm test -- --watchAll=false"));
    }
    if workdir.join("pyproject.toml").is_file() || workdir.join("pytest.ini").is_file() {
        probes.push(("python-pytest", "pytest -q"));
    }
    if workdir.join("go.mod").is_file() {
        probes.push(("go-test", "go test ./..."));
    }
    probes
}

/// True when every tool a skill names in backticks (e.g. `code.exec`) is actually offered.
/// A skill that tells the model to call a tool it doesn't have costs tokens and causes failed calls.
pub fn skill_fits_tools(skill: &Skill, tools: &[crate::osar_core::ToolSpec]) -> bool {
    skill.body.split('`').skip(1).step_by(2).all(|tok| {
        let looks_like_tool = tok.contains('.')
            && !tok.contains(' ')
            && tok.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        !looks_like_tool || tools.iter().any(|t| t.name == tok)
    })
}

/// File-backed `SkillStore` under `<data_dir>/skills/`.
pub struct SkillStore {
    dir: PathBuf,
}

impl SkillStore {
    pub fn open(dir: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let store = Self { dir };
        store.seed_defaults()?;
        Ok(store)
    }

    /// Seed lean, high-leverage default skills if the store is empty. Bodies are tool-neutral so they
    /// work under every tool profile (FreeHand lean has no `code.search`/`code.exec`/`scratchpad`).
    /// Untouched v1 seeds from older builds, which named tools that may not be offered, are migrated.
    fn seed_defaults(&self) -> std::io::Result<()> {
        const OLD_SEEDS: [(&str, &str); 2] = [
            ("coding-verify", "- Locate symbols with `code.search`"),
            ("long-horizon-context", "- Batch 3+ read/filter tool calls into one `code.exec`"),
        ];
        let defaults = [
            Skill {
                id: "coding-verify".into(),
                name: "Surgical Code & Verify".into(),
                triggers: vec![
                    "code".into(), "fix".into(), "bug".into(), "refactor".into(),
                    "test".into(), "rust".into(), "python".into(), "typescript".into(),
                ],
                version: 1,
                body: "- Find the code involved and read the exact lines before changing them.\n\
                       - Make the smallest change that fixes the root cause; avoid rewriting whole files.\n\
                       - After editing, run the project's fastest build or test command and fix what it reports.\n"
                    .into(),
                stats: SkillStats::default(),
            },
            Skill {
                id: "long-horizon-context".into(),
                name: "Long-Horizon Context Discipline".into(),
                triggers: vec![
                    "audit".into(), "research".into(), "analyze".into(), "benchmark".into(),
                    "multi".into(), "compare".into(), "architecture".into(),
                ],
                version: 1,
                body: "- Write verified findings to a notes file as you go, so they survive context pruning.\n\
                       - Drop bulky old tool output once you have taken what matters from it.\n\
                       - Watch the meter line: if context or cost grows fast, change approach.\n"
                    .into(),
                stats: SkillStats::default(),
            },
        ];
        let existing = self.list();
        for s in defaults {
            match existing.iter().find(|e| e.id == s.id) {
                None if existing.is_empty() => {
                    self.save(&s)?;
                }
                Some(e) if e.version == 1 && OLD_SEEDS.iter().any(|(id, head)| *id == e.id && e.body.starts_with(head)) => {
                    self.save(&s)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// SkillOpt rejected-edit memory: every patch the validation gate turned down, with why,
    /// so the proposer never spends validation compute on the same edit twice.
    pub fn record_rejection(&self, patch: &SkillPatch, reason: &str) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(format!("{}.rejected.jsonl", patch.skill_id)))?;
        writeln!(f, "{}", serde_json::json!({"round": patch.round, "edits": patch.edits, "reason": reason}))
    }

    /// Edits previously rejected for `skill_id` (serialized form, for exact comparison).
    pub fn rejected_edits(&self, skill_id: &str) -> HashSet<String> {
        let Ok(raw) = std::fs::read_to_string(self.dir.join(format!("{skill_id}.rejected.jsonl"))) else {
            return HashSet::new();
        };
        raw.lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .flat_map(|v| v["edits"].as_array().cloned().unwrap_or_default())
            .map(|e| e.to_string())
            .collect()
    }

    pub fn save(&self, skill: &Skill) -> std::io::Result<PathBuf> {
        let path = self.dir.join(format!("{}.json", skill.id));
        let json = serde_json::to_string_pretty(skill)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&path, json)?;
        Ok(path)
    }

    pub fn load(&self, id: &str) -> Option<Skill> {
        let raw = std::fs::read_to_string(self.dir.join(format!("{id}.json"))).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn list(&self) -> Vec<Skill> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return vec![] };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) == Some("json") {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(s) = serde_json::from_str::<Skill>(&raw) {
                        out.push(s);
                    }
                }
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Retrieve only skills relevant to `query` within a strict `max_tokens` budget (FreeHand anti-bloat).
    pub fn retrieve(&self, query: &str, max_skills: usize, max_tokens: usize) -> Vec<Skill> {
        let q_tokens: HashSet<String> = query
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| t.len() >= 2)
            .map(String::from)
            .collect();
        if q_tokens.is_empty() {
            return vec![];
        }
        let mut scored: Vec<(usize, Skill)> = self
            .list()
            .into_iter()
            .filter_map(|s| {
                let hits = s
                    .triggers
                    .iter()
                    .filter(|tr| q_tokens.contains(&tr.to_lowercase()))
                    .count();
                if hits > 0 { Some((hits, s)) } else { None }
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));

        let mut out = Vec::new();
        let mut used_tokens = 0usize;
        for (_, sk) in scored {
            if out.len() >= max_skills {
                break;
            }
            let cost = sk.token_estimate();
            if used_tokens + cost <= max_tokens {
                used_tokens += cost;
                out.push(sk);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_skill() -> Skill {
        Skill {
            id: "coding".into(),
            name: "Coding".into(),
            triggers: vec!["rust".into(), "edit".into()],
            version: 1,
            body: "- Run tests after changes.\n".into(),
            stats: SkillStats::default(),
        }
    }

    #[test]
    fn rrsi_annealed_budget_shrinks_over_rounds() {
        let cfg = RrsiConfig::default();
        assert_eq!(annealed_edit_budget(&cfg, 0), 3);
        assert_eq!(annealed_edit_budget(&cfg, 1), 2);
        assert_eq!(annealed_edit_budget(&cfg, 4), 1);
    }

    #[test]
    fn rrsi_critic_rejects_hardcoded_overfit_and_promotes_general_skill() {
        let base = sample_skill();
        let cfg = RrsiConfig::default();
        let base_val = ValidationMetrics { pass_rate: 0.70, avg_tokens: 12_000.0, avg_cost_usd: 0.05, cases_evaluated: 20 };

        // Overfit patch referencing machine path + benchmark ID
        let bad_patch = SkillPatch {
            skill_id: "coding".into(),
            round: 0,
            rationale: "overfit".into(),
            edits: vec![SkillEdit::AddRule {
                rule: "For swe-bench task_id 42 edit C:\\Users\\bob\\main.rs so expected output is 99.".into(),
            }],
        };
        let dec_bad = evaluate_skill_promotion(
            &base,
            &bad_patch,
            base_val,
            ValidationMetrics { pass_rate: 0.90, avg_tokens: 12_000.0, avg_cost_usd: 0.05, cases_evaluated: 20 },
            &cfg,
        );
        assert!(!dec_bad.promoted, "RRSI critic must reject benchmark-overfit patch");
        assert!(dec_bad.critic.specificity_penalty > cfg.max_specificity);

        // Clean domain-general patch that raises held-out pass rate & lowers tokens
        let good_patch = SkillPatch {
            skill_id: "coding".into(),
            round: 0,
            rationale: "general".into(),
            edits: vec![SkillEdit::AddRule {
                rule: "Inspect exact line numbers with `code.read` before invoking `code.edit`.".into(),
            }],
        };
        let dec_good = evaluate_skill_promotion(
            &base,
            &good_patch,
            base_val,
            ValidationMetrics { pass_rate: 0.85, avg_tokens: 9_500.0, avg_cost_usd: 0.04, cases_evaluated: 20 },
            &cfg,
        );
        assert!(dec_good.promoted, "clean generalized patch should be promoted: {}", dec_good.reason);
        assert_eq!(dec_good.resulting_skill.unwrap().version, 2);
    }

    fn general_patch() -> SkillPatch {
        SkillPatch {
            skill_id: "coding".into(),
            round: 0,
            rationale: "general".into(),
            edits: vec![SkillEdit::AddRule { rule: "Inspect exact line numbers before changing a file.".into() }],
        }
    }
    fn val(pass: f64, cost: f64, n: usize) -> ValidationMetrics {
        ValidationMetrics { pass_rate: pass, avg_tokens: 10_000.0, avg_cost_usd: cost, cases_evaluated: n }
    }

    #[test]
    fn skillopt_gate_needs_real_evidence_and_beats_the_noise_band() {
        let (base, cfg, p) = (sample_skill(), RrsiConfig::default(), general_patch());
        // Too few validation cases: never promoted, whatever the numbers say.
        let d = evaluate_skill_promotion(&base, &p, val(0.5, 0.05, 3), val(1.0, 0.05, 3), &cfg);
        assert!(!d.promoted && d.reason.starts_with("not enough validation evidence"), "{}", d.reason);
        // One flipped case out of 10 (0.10) is inside the band max(0.05, 1/10): not an improvement.
        let d = evaluate_skill_promotion(&base, &p, val(0.60, 0.05, 10), val(0.70, 0.05, 10), &cfg);
        assert!(!d.promoted && d.reason.contains("noise band"), "{}", d.reason);
        // A clear gain beyond the band is promoted.
        let d = evaluate_skill_promotion(&base, &p, val(0.60, 0.05, 20), val(0.80, 0.05, 20), &cfg);
        assert!(d.promoted, "{}", d.reason);
        // RRSI cost rule: +0.20 gain allows +30% cost, not +100%.
        let d = evaluate_skill_promotion(&base, &p, val(0.60, 0.05, 20), val(0.80, 0.10, 20), &cfg);
        assert!(!d.promoted && d.reason.contains("does not justify cost"), "{}", d.reason);
        // A real regression is rejected.
        let d = evaluate_skill_promotion(&base, &p, val(0.80, 0.05, 20), val(0.60, 0.05, 20), &cfg);
        assert!(!d.promoted && d.reason.contains("regressed"), "{}", d.reason);
    }

    #[test]
    fn rejected_edits_are_remembered_and_skills_must_fit_offered_tools() {
        let dir = std::env::temp_dir().join(format!("arh_skills_rej_{}", crate::osar_core::new_id("s")));
        let store = SkillStore::open(dir.clone()).unwrap();
        let p = general_patch();
        store.record_rejection(&p, "insufficient gain").unwrap();
        let rej = store.rejected_edits("coding");
        assert!(rej.contains(&serde_json::to_value(&p.edits[0]).unwrap().to_string()));
        assert_eq!(store.list().len(), 2, "rejection log must not be read as a skill");

        let mk = |n: &str| crate::osar_core::ToolSpec { name: n.into(), description: String::new(), params: serde_json::json!({}), risk: crate::osar_core::Risk::Read, source: "t".into(), path_args: vec![] };
        let lean = vec![mk("shell.exec"), mk("context.prune")];
        let mut s = sample_skill();
        s.body = "- Batch reads in `code.exec`.\n".into();
        assert!(!skill_fits_tools(&s, &lean));
        s.body = "- Run `cargo test` and prune with `context.prune`.\n".into();
        assert!(skill_fits_tools(&s, &lean), "`cargo test` is a command, not a tool name");
        // Seeds are tool-neutral, so they fit even the leanest profile.
        assert!(store.list().iter().all(|sk| skill_fits_tools(sk, &lean)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skill_store_seeds_retrieves_and_enforces_token_budget() {
        let dir = std::env::temp_dir().join(format!("arh_skills_{}", crate::osar_core::new_id("s")));
        let store = SkillStore::open(dir.clone()).unwrap();
        assert_eq!(store.list().len(), 2);
        let hits = store.retrieve("fix a rust bug and run tests", 2, 500);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "coding-verify");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
