//! # harbor — Harbor / Terminal-Bench / SWE-bench Adapter & A/B Benchmark Matrix
//!
//! Connects ARH (`arh run` and `arh bench`) to external agent benchmarks and controlled A/B evaluations:
//! 1. [`ArhRunReport`]: structured run telemetry written by `arh run --report <path>` (or `ARH_RUN_REPORT`),
//!    consumed by `harbor/arh_agent.py` (`ArhAgent.populate_context_post_run`) to populate Harbor's
//!    `AgentContext` (`n_input_tokens`, `n_cache_tokens`, `n_output_tokens`, `cost_usd`, `metadata`).
//! 2. [`parse_benchmark_task`]: zero-config loader for **SWE-bench** (`instance_id`, `problem_statement`,
//!    `test_patch`, `FAIL_TO_PASS`, `PASS_TO_PASS`), **Terminal-Bench** (`task_id`, `instruction`, `test_cmd`),
//!    and native ARH `RealBenchTask` JSON/JSONL datasets.
//! 3. [`run_ab_benchmark`]: paired A/B evaluator comparing `freehand` vs `structured`, `memory=off` vs `memory=on`,
//!    `baseline (no skills)` vs `promoted (SkillOpt)`, and `full` vs `lean` tool profiles on the exact same
//!    model, tasks, and `pass@k` attempts.
use crate::arh_eval::real_bench::{run_real_benchmark_with_attempts, RealBenchReport, RealBenchTask};
use crate::arh_harness::{Harness, HarnessMode, HarnessOverrides, LoopResult, ToolProfile};
use crate::osar_core::{Agent, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

pub const RUN_REPORT_SCHEMA: &str = "arh.run_report.v1";

/// Machine-readable telemetry report written by `arh run --report <path>` for Harbor & CI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArhRunReport {
    pub schema_version: String,
    pub ok: bool,
    pub status: String,
    pub provider: String,
    pub model: String,
    pub mode_requested: String,
    pub mode_resolved: String,
    pub tool_profile: String,
    pub sandbox: String,
    pub sandbox_image: String,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub cache_hit_ratio: f64,
    pub cost_usd: f64,
    pub turns_used: usize,
    pub tool_calls_made: usize,
    pub parallel_batches: usize,
    pub pruned_count: usize,
    pub elapsed_ms: u64,
    pub hit_turn_limit: bool,
    pub memory_recall_enabled: bool,
    pub skills_enabled: bool,
    pub approvals_pending: Vec<String>,
    pub final_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ArhRunReport {
    pub fn from_loop_result(
        h: &Harness,
        agent: &Agent,
        mode_requested: HarnessMode,
        res: &LoopResult,
    ) -> Self {
        let resolved = mode_requested.resolve(&agent.provider, &agent.model);
        let profile = h.active_tool_profile(agent, mode_requested);
        let sbx = h.sandbox_config();
        let mem_on = match h.overrides().memory_recall {
            Some(v) => v,
            None => !std::env::var("ARH_MEMORY_RECALL")
                .map(|v| matches!(v.to_ascii_lowercase().as_str(), "off" | "0" | "false" | "no"))
                .unwrap_or(false),
        };
        let in_tok = res.response.usage.input_tokens;
        let out_tok = res.response.usage.output_tokens;
        let cached_tok = res.response.usage.cached_input_tokens;
        Self {
            schema_version: RUN_REPORT_SCHEMA.into(),
            ok: !res.hit_turn_limit && res.approvals_pending.is_empty(),
            status: if res.hit_turn_limit {
                "hit_turn_limit".into()
            } else if !res.approvals_pending.is_empty() {
                "waiting_approval".into()
            } else {
                "completed".into()
            },
            provider: agent.provider.clone(),
            model: agent.model.clone(),
            mode_requested: format!("{mode_requested:?}").to_lowercase(),
            mode_resolved: format!("{resolved:?}").to_lowercase(),
            tool_profile: format!("{profile:?}").to_lowercase(),
            sandbox: sbx.backend.as_str().into(),
            sandbox_image: sbx.image,
            input_tokens: in_tok,
            cached_input_tokens: cached_tok,
            output_tokens: out_tok,
            total_tokens: in_tok + out_tok,
            cache_hit_ratio: res.cache_hit_ratio,
            cost_usd: res.cost_usd.unwrap_or(0.0),
            turns_used: res.turns_used,
            tool_calls_made: res.tool_calls_made,
            parallel_batches: res.parallel_batches,
            pruned_count: res.pruned_count,
            elapsed_ms: res.elapsed_ms,
            hit_turn_limit: res.hit_turn_limit,
            memory_recall_enabled: mem_on,
            skills_enabled: h.skills_enabled(),
            approvals_pending: res.approvals_pending.clone(),
            final_text: res.response.text.clone(),
            error: None,
        }
    }

    pub fn from_error(h: &Harness, agent: &Agent, mode_requested: HarnessMode, err: &str) -> Self {
        let resolved = mode_requested.resolve(&agent.provider, &agent.model);
        let profile = h.active_tool_profile(agent, mode_requested);
        let sbx = h.sandbox_config();
        Self {
            schema_version: RUN_REPORT_SCHEMA.into(),
            ok: false,
            status: "error".into(),
            provider: agent.provider.clone(),
            model: agent.model.clone(),
            mode_requested: format!("{mode_requested:?}").to_lowercase(),
            mode_resolved: format!("{resolved:?}").to_lowercase(),
            tool_profile: format!("{profile:?}").to_lowercase(),
            sandbox: sbx.backend.as_str().into(),
            sandbox_image: sbx.image,
            input_tokens: 0,
            cached_input_tokens: 0,
            output_tokens: 0,
            total_tokens: 0,
            cache_hit_ratio: 0.0,
            cost_usd: 0.0,
            turns_used: 0,
            tool_calls_made: 0,
            parallel_batches: 0,
            pruned_count: 0,
            elapsed_ms: 0,
            hit_turn_limit: false,
            memory_recall_enabled: true,
            skills_enabled: h.skills_enabled(),
            approvals_pending: vec![],
            final_text: String::new(),
            error: Some(err.to_string()),
        }
    }
}

/// Official SWE-bench evaluation Docker Hub image convention (`__` -> `_1776_`).
pub fn swebench_default_image(instance_id: &str) -> String {
    let normalized = instance_id.trim().to_ascii_lowercase().replace("__", "_1776_");
    format!("swebench/sweb.eval.x86_64.{normalized}:latest")
}

fn parse_string_list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('[') {
                serde_json::from_str::<Vec<String>>(trimmed).unwrap_or_default()
            } else if trimmed.is_empty() {
                vec![]
            } else {
                trimmed
                    .split_whitespace()
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect()
            }
        }
        _ => vec![],
    }
}

/// Synthesize a POSIX test verification script from SWE-bench `test_patch`, `FAIL_TO_PASS`, and `PASS_TO_PASS`.
pub fn build_swebench_verify_cmd(
    test_patch: &str,
    fail_to_pass: &[String],
    pass_to_pass: &[String],
) -> String {
    let mut parts = Vec::new();
    if !test_patch.trim().is_empty() {
        parts.push(format!(
            "cat <<'__ARH_SWEBENCH_PATCH__' > /tmp/arh_test.patch\n{}\n__ARH_SWEBENCH_PATCH__\ngit apply --check /tmp/arh_test.patch 2>/dev/null && git apply /tmp/arh_test.patch || true",
            test_patch.trim_end()
        ));
    }
    let mut targets: Vec<String> = fail_to_pass.to_vec();
    for p in pass_to_pass.iter().take(32) {
        if !targets.contains(p) {
            targets.push(p.clone());
        }
    }
    if targets.is_empty() {
        parts.push("pytest -q".into());
    } else {
        let quoted: Vec<String> = targets
            .iter()
            .map(|t| format!("'{}'", t.replace('\'', "'\\''")))
            .collect();
        parts.push(format!("pytest -q {}", quoted.join(" ")));
    }
    parts.join("\n")
}

/// Parse an ARH, Terminal-Bench, or SWE-bench JSON record into a unified [`RealBenchTask`].
pub fn parse_benchmark_task(v: &Value) -> Result<RealBenchTask> {
    let obj = v
        .as_object()
        .ok_or_else(|| Error::Invalid("benchmark task must be a JSON object".into()))?;

    // 1. SWE-bench / SWE-bench Lite / SWE-bench Verified (`instance_id` + `problem_statement`)
    if let (Some(instance_id), Some(problem)) = (
        obj.get("instance_id").and_then(Value::as_str),
        obj.get("problem_statement").and_then(Value::as_str),
    ) {
        let repo = obj.get("repo").and_then(Value::as_str).unwrap_or("repository");
        let base_commit = obj.get("base_commit").and_then(Value::as_str).unwrap_or("");
        let hints = obj.get("hints_text").and_then(Value::as_str).unwrap_or("").trim();
        let mut prompt = format!(
            "Resolve the following issue in `{repo}`{} by editing the codebase directly and verifying your fix with tests.\n\nIssue ({instance_id}):\n{}",
            if base_commit.is_empty() { String::new() } else { format!(" (base commit `{base_commit}`)") },
            problem.trim()
        );
        if !hints.is_empty() && obj.get("include_hints").and_then(Value::as_bool).unwrap_or(false) {
            prompt.push_str(&format!("\n\nHints:\n{hints}"));
        }
        let f2p = obj.get("FAIL_TO_PASS").map(parse_string_list).unwrap_or_default();
        let p2p = obj.get("PASS_TO_PASS").map(parse_string_list).unwrap_or_default();
        let test_patch = obj.get("test_patch").and_then(Value::as_str).unwrap_or("");
        let verify_cmd = obj
            .get("verify_cmd")
            .or_else(|| obj.get("test_cmd"))
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_else(|| build_swebench_verify_cmd(test_patch, &f2p, &p2p));
        let docker_image = obj
            .get("docker_image")
            .or_else(|| obj.get("image_name"))
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| Some(swebench_default_image(instance_id)));
        let repo_dir = obj.get("repo_dir").and_then(Value::as_str).map(PathBuf::from);
        let setup_cmd = obj
            .get("setup_cmd")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| {
                (!base_commit.is_empty() && repo_dir.is_some())
                    .then(|| format!("git checkout -f {base_commit}"))
            });
        let timeout_secs = obj
            .get("timeout_secs")
            .or_else(|| obj.get("max_agent_timeout_sec"))
            .and_then(Value::as_u64)
            .unwrap_or(600);
        return Ok(RealBenchTask {
            id: instance_id.to_string(),
            prompt,
            repo_dir,
            files: HashMap::new(),
            verify_cmd,
            timeout_secs,
            docker_image,
            setup_cmd,
            dataset_kind: Some("swebench".into()),
        });
    }

    // 2. Terminal-Bench / Harbor JSON task (`task_id` or `instruction`)
    if obj.contains_key("instruction") || obj.contains_key("task_id") {
        let id = obj
            .get("task_id")
            .or_else(|| obj.get("id"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| Error::Invalid("Terminal-Bench task missing `task_id` or `id`".into()))?;
        let prompt = obj
            .get("instruction")
            .or_else(|| obj.get("prompt"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| Error::Invalid(format!("task `{id}` missing `instruction`")))?;
        let verify_cmd = obj
            .get("verify_cmd")
            .or_else(|| obj.get("test_cmd"))
            .or_else(|| obj.get("parser_cmd"))
            .and_then(Value::as_str)
            .unwrap_or("bash tests/test.sh")
            .to_string();
        let timeout_secs = obj
            .get("max_agent_timeout_sec")
            .or_else(|| obj.get("timeout_secs"))
            .and_then(Value::as_u64)
            .unwrap_or(300);
        let docker_image = obj
            .get("docker_image")
            .or_else(|| obj.get("image"))
            .and_then(Value::as_str)
            .map(String::from);
        let setup_cmd = obj.get("setup_cmd").and_then(Value::as_str).map(String::from);
        let repo_dir = obj.get("repo_dir").and_then(Value::as_str).map(PathBuf::from);
        let files: HashMap<String, String> = obj
            .get("files")
            .and_then(|f| serde_json::from_value(f.clone()).ok())
            .unwrap_or_default();
        return Ok(RealBenchTask {
            id: id.to_string(),
            prompt: prompt.to_string(),
            repo_dir,
            files,
            verify_cmd,
            timeout_secs,
            docker_image,
            setup_cmd,
            dataset_kind: Some("terminal_bench".into()),
        });
    }

    // 3. Native ARH RealBenchTask
    let mut task: RealBenchTask = serde_json::from_value(v.clone()).map_err(Error::from)?;
    if task.dataset_kind.is_none() {
        task.dataset_kind = Some("arh".into());
    }
    Ok(task)
}

/// One experimental arm in a controlled A/B benchmark run.
#[derive(Debug, Clone)]
pub struct AbArm {
    pub name: String,
    pub mode: HarnessMode,
    pub overrides: HarnessOverrides,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbArmSummary {
    pub name: String,
    pub mode: String,
    pub total: usize,
    pub passed: usize,
    pub pass_rate: f64,
    pub pass_at_1: f64,
    pub avg_turns: f64,
    pub avg_tool_calls: f64,
    pub avg_tokens: f64,
    pub avg_cache_hit_ratio: f64,
    pub total_cost_usd: f64,
    pub total_elapsed_ms: u64,
    pub report: RealBenchReport,
}

impl AbArmSummary {
    fn from_report(arm: &AbArm, rep: RealBenchReport) -> Self {
        let n = rep.results.len().max(1) as f64;
        let avg_turns = rep.results.iter().map(|r| r.turns as f64).sum::<f64>() / n;
        let avg_tool_calls = rep.results.iter().map(|r| r.tool_calls as f64).sum::<f64>() / n;
        let avg_tokens = rep.results.iter().map(|r| r.tokens as f64).sum::<f64>() / n;
        let avg_cache = rep.results.iter().map(|r| r.cache_hit_ratio).sum::<f64>() / n;
        let total_cost_usd = rep.results.iter().map(|r| r.cost_usd).sum::<f64>();
        Self {
            name: arm.name.clone(),
            mode: format!("{:?}", arm.mode).to_lowercase(),
            total: rep.total,
            passed: rep.passed,
            pass_rate: rep.pass_rate,
            pass_at_1: rep.pass_at_1,
            avg_turns,
            avg_tool_calls,
            avg_tokens,
            avg_cache_hit_ratio: avg_cache,
            total_cost_usd,
            total_elapsed_ms: rep.total_elapsed_ms,
            report: rep,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbTaskPair {
    pub id: String,
    pub arm_a_passed: bool,
    pub arm_b_passed: bool,
    pub outcome: String,
    pub delta_tokens: i64,
    pub delta_elapsed_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbComparisonReport {
    pub axis: String,
    pub provider: String,
    pub model: String,
    pub attempts_per_task: usize,
    pub arm_a: AbArmSummary,
    pub arm_b: AbArmSummary,
    /// Percentage-point lift of Arm B over Arm A (`(B.pass_rate - A.pass_rate) * 100`).
    pub lift_pass_rate_pts: f64,
    pub lift_pass_at_1_pts: f64,
    pub delta_avg_tokens: f64,
    pub delta_total_cost_usd: f64,
    pub b_wins: usize,
    pub a_wins: usize,
    pub ties: usize,
    pub tasks: Vec<AbTaskPair>,
}

/// Built-in controlled A/B comparison presets:
/// - `mode`: `structured` (Arm A) vs `freehand` (Arm B)
/// - `memory`: `memory_off` (Arm A) vs `memory_on` (Arm B)
/// - `skills`: `baseline_no_skills` (Arm A) vs `promoted_skills` (Arm B)
/// - `tools`: `full_tools` (Arm A) vs `lean_tools` (Arm B)
pub fn ab_preset_arms(axis: &str, base_mode: HarnessMode) -> Result<(AbArm, AbArm)> {
    match axis.trim().to_ascii_lowercase().as_str() {
        "mode" | "freehand" | "scaffolds" => Ok((
            AbArm {
                name: "structured".into(),
                mode: HarnessMode::Structured,
                overrides: HarnessOverrides::default(),
            },
            AbArm {
                name: "freehand".into(),
                mode: HarnessMode::FreeHand,
                overrides: HarnessOverrides::default(),
            },
        )),
        "memory" | "mem" | "holdout" => Ok((
            AbArm {
                name: "memory_off".into(),
                mode: base_mode,
                overrides: HarnessOverrides {
                    memory_recall: Some(false),
                    ..Default::default()
                },
            },
            AbArm {
                name: "memory_on".into(),
                mode: base_mode,
                overrides: HarnessOverrides {
                    memory_recall: Some(true),
                    memory_holdout: Some(0.0),
                    ..Default::default()
                },
            },
        )),
        "skills" | "skillopt" | "rrsi" => Ok((
            AbArm {
                name: "baseline_no_skills".into(),
                mode: base_mode,
                overrides: HarnessOverrides {
                    skills_enabled: Some(false),
                    ..Default::default()
                },
            },
            AbArm {
                name: "promoted_skills".into(),
                mode: base_mode,
                overrides: HarnessOverrides {
                    skills_enabled: Some(true),
                    ..Default::default()
                },
            },
        )),
        "tools" | "profile" => Ok((
            AbArm {
                name: "full_tools".into(),
                mode: base_mode,
                overrides: HarnessOverrides {
                    tool_profile: Some(ToolProfile::Full),
                    ..Default::default()
                },
            },
            AbArm {
                name: "lean_tools".into(),
                mode: base_mode,
                overrides: HarnessOverrides {
                    tool_profile: Some(ToolProfile::Lean),
                    ..Default::default()
                },
            },
        )),
        other => Err(Error::Invalid(format!(
            "unknown `--ab` axis `{other}` (expected `mode`, `memory`, `skills`, or `tools`)"
        ))),
    }
}

/// Run a paired A/B evaluation across `tasks` on the same model and attempt count.
#[allow(clippy::too_many_arguments)]
pub async fn run_ab_benchmark(
    harness: &Harness,
    agent: &Agent,
    user_id: &str,
    native_tools: bool,
    axis: &str,
    arm_a: &AbArm,
    arm_b: &AbArm,
    tasks: &[RealBenchTask],
    attempts: usize,
) -> Result<AbComparisonReport> {
    let k = attempts.max(1);
    let prev_overrides = harness.overrides();

    harness.set_overrides(arm_a.overrides.clone());
    let rep_a = run_real_benchmark_with_attempts(
        harness,
        agent,
        user_id,
        native_tools,
        arm_a.mode,
        &format!("ab:{axis}:{}", arm_a.name),
        tasks,
        k,
    )
    .await?;

    harness.set_overrides(arm_b.overrides.clone());
    let rep_b = run_real_benchmark_with_attempts(
        harness,
        agent,
        user_id,
        native_tools,
        arm_b.mode,
        &format!("ab:{axis}:{}", arm_b.name),
        tasks,
        k,
    )
    .await?;

    harness.set_overrides(prev_overrides);

    let sum_a = AbArmSummary::from_report(arm_a, rep_a);
    let sum_b = AbArmSummary::from_report(arm_b, rep_b);

    let mut b_wins = 0usize;
    let mut a_wins = 0usize;
    let mut ties = 0usize;
    let mut pairs = Vec::with_capacity(tasks.len());

    for (ra, rb) in sum_a.report.results.iter().zip(sum_b.report.results.iter()) {
        let outcome = match (ra.passed, rb.passed) {
            (false, true) => {
                b_wins += 1;
                format!("{}_win", arm_b.name)
            }
            (true, false) => {
                a_wins += 1;
                format!("{}_win", arm_a.name)
            }
            (true, true) => {
                ties += 1;
                "both_pass".into()
            }
            (false, false) => {
                ties += 1;
                "both_fail".into()
            }
        };
        pairs.push(AbTaskPair {
            id: ra.id.clone(),
            arm_a_passed: ra.passed,
            arm_b_passed: rb.passed,
            outcome,
            delta_tokens: (rb.tokens as i64) - (ra.tokens as i64),
            delta_elapsed_ms: (rb.elapsed_ms as i64) - (ra.elapsed_ms as i64),
        });
    }

    Ok(AbComparisonReport {
        axis: axis.to_string(),
        provider: agent.provider.clone(),
        model: agent.model.clone(),
        attempts_per_task: k,
        lift_pass_rate_pts: (sum_b.pass_rate - sum_a.pass_rate) * 100.0,
        lift_pass_at_1_pts: (sum_b.pass_at_1 - sum_a.pass_at_1) * 100.0,
        delta_avg_tokens: sum_b.avg_tokens - sum_a.avg_tokens,
        delta_total_cost_usd: sum_b.total_cost_usd - sum_a.total_cost_usd,
        arm_a: sum_a,
        arm_b: sum_b,
        b_wins,
        a_wins,
        ties,
        tasks: pairs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_llm::{adapters::Scripted, ProviderConfig};
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn parses_swebench_and_terminal_bench_records_accurately() {
        let swe = json!({
            "instance_id": "django__django-11099",
            "repo": "django/django",
            "base_commit": "d26b2424437dabeeca94d7900b37d2df4410da0c",
            "problem_statement": "UsernameValidator allows trailing newline in usernames.",
            "test_patch": "diff --git a/tests/auth_tests/test_validators.py b/tests/auth_tests/test_validators.py\n",
            "FAIL_TO_PASS": "[\"tests/auth_tests/test_validators.py::UsernameValidatorTests::test_trailing_newline\"]",
            "PASS_TO_PASS": ["tests/auth_tests/test_validators.py::UsernameValidatorTests::test_ascii"]
        });
        let t = parse_benchmark_task(&swe).unwrap();
        assert_eq!(t.id, "django__django-11099");
        assert_eq!(t.dataset_kind.as_deref(), Some("swebench"));
        assert_eq!(
            t.docker_image.as_deref(),
            Some("swebench/sweb.eval.x86_64.django_1776_django-11099:latest")
        );
        assert!(t.prompt.contains("django/django"));
        assert!(t.verify_cmd.contains("git apply /tmp/arh_test.patch"));
        assert!(t.verify_cmd.contains("test_trailing_newline"));

        let tb = json!({
            "task_id": "fix-nginx-tls",
            "instruction": "Configure nginx on port 8443 with self-signed cert.",
            "test_cmd": "pytest /tests/test_outputs.py",
            "docker_image": "ghcr.io/laude-institute/t-bench/fix-nginx-tls:2.0",
            "max_agent_timeout_sec": 420
        });
        let t2 = parse_benchmark_task(&tb).unwrap();
        assert_eq!(t2.id, "fix-nginx-tls");
        assert_eq!(t2.dataset_kind.as_deref(), Some("terminal_bench"));
        assert_eq!(t2.timeout_secs, 420);
        assert_eq!(t2.verify_cmd, "pytest /tests/test_outputs.py");
        assert_eq!(
            t2.docker_image.as_deref(),
            Some("ghcr.io/laude-institute/t-bench/fix-nginx-tls:2.0")
        );
    }

    #[tokio::test]
    async fn ab_benchmark_compares_memory_arms_and_restores_overrides() {
        let dir = std::env::temp_dir().join(format!("arh_ab_{}", crate::osar_core::new_id("d")));
        let h = Harness::boot_with(dir.clone(), false, false).await.unwrap();

        // Seed a crucial memory fact that unlocks the fix!
        h.mem
            .add(
                "local",
                crate::arh_memory::Kind::Fact,
                "For service retry config tasks, retries must be set to 3 in config.json",
                Default::default(),
            )
            .await
            .unwrap();

        // Scripted provider: writes retries=3 ONLY when the recalled memory block is attached,
        // demonstrating a clean +100 pt lift for `memory_on` over `memory_off`!
        h.rt.llm.register(
            Arc::new(Scripted::new("abscript", vec![], |req| {
                if req.messages.iter().any(|m| m.role == crate::osar_core::Role::Assistant) {
                    return "Updated config.json.".into();
                }
                let user_txt = req
                    .messages
                    .iter()
                    .find(|m| m.role == crate::osar_core::Role::User)
                    .map(|m| m.content.as_str())
                    .unwrap_or("");
                let val = if user_txt.contains("Relevant memory") && user_txt.contains("set to 3") {
                    3
                } else {
                    1
                };
                format!(
                    "```tool_call\n{{\"name\":\"files.write\",\"arguments\":{{\"path\":\"config.json\",\"content\":\"{{\\\"service\\\":\\\"arh-api\\\",\\\"port\\\":8080,\\\"retries\\\":{val}}}\"}}}}\n```"
                )
            })),
            ProviderConfig {
                id: "abscript".into(),
                kind: "scripted".into(),
                default_model: "ab-m1".into(),
                ..Default::default()
            },
        );

        let agent = Agent {
            id: "arh-bench".into(),
            name: "ARH".into(),
            provider: "abscript".into(),
            model: "ab-m1".into(),
            tools: vec!["*".into()],
            ..Default::default()
        };
        let tasks = vec![crate::arh_eval::real_bench::builtin_mini_suite().remove(0)];
        let (arm_a, arm_b) = ab_preset_arms("memory", HarnessMode::Structured).unwrap();
        let rep = run_ab_benchmark(&h, &agent, "tester", false, "memory", &arm_a, &arm_b, &tasks, 1)
            .await
            .unwrap();

        assert_eq!(rep.arm_a.passed, 0, "memory_off control should fail");
        assert_eq!(rep.arm_b.passed, 1, "memory_on treatment should pass");
        assert!((rep.lift_pass_rate_pts - 100.0).abs() < 1e-6);
        assert_eq!(rep.b_wins, 1);
        assert_eq!(rep.a_wins, 0);
        assert_eq!(h.overrides(), HarnessOverrides::default(), "overrides must be restored");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
