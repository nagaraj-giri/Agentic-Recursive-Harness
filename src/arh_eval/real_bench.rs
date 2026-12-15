//! # real_bench — Reproducible Real-World Coding Benchmark Runner (`arh bench --suite real`)
//!
//! Runs Terminal-Bench / SWE-bench / Harbor style real coding tasks in isolated workspaces
//! (host temp folders or isolated Docker / OpenSandbox containers):
//! - Loads tasks from JSON/JSONL (`--file <tasks.jsonl>`) across ARH native, Terminal-Bench,
//!   and SWE-bench schemas, OR uses the built-in 3-task deterministic mini coding suite.
//! - Supports multi-attempt `pass@k` runs (`--attempts <k>`) and per-task `docker_image` overrides.
use crate::arh_harness::{Harness, HarnessMode, WorkspaceSandboxConfig};
use crate::osar_core::{Agent, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealBenchTask {
    pub id: String,
    pub prompt: String,
    /// Optional source repository/folder to copy into an isolated workspace.
    #[serde(default)]
    pub repo_dir: Option<PathBuf>,
    /// Optional inline fixture files (relative path -> content) materialized in the temp workspace.
    #[serde(default)]
    pub files: HashMap<String, String>,
    /// Ground-truth verification command run after the agent finishes (exit 0 = PASS).
    pub verify_cmd: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// Optional per-task container image (used when running under `--sandbox docker|opensandbox`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docker_image: Option<String>,
    /// Optional workspace setup command executed before the agent starts (e.g. `git checkout <commit>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_cmd: Option<String>,
    /// Detected source format (`arh`, `terminal_bench`, `swebench`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_kind: Option<String>,
}

fn default_timeout() -> u64 {
    120
}

fn one_attempt() -> usize {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealBenchTaskResult {
    pub id: String,
    pub passed: bool,
    pub exit_code: i32,
    pub turns: usize,
    pub tool_calls: usize,
    pub tokens: u64,
    pub cost_usd: f64,
    pub elapsed_ms: u64,
    pub verify_output: String,
    #[serde(default)]
    pub cache_hit_ratio: f64,
    #[serde(default = "one_attempt")]
    pub attempts: usize,
    #[serde(default)]
    pub successes: usize,
    #[serde(default)]
    pub first_attempt_passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealBenchReport {
    pub suite: String,
    pub total: usize,
    pub passed: usize,
    /// `pass@k` across `attempts_per_task` attempts (equals `pass_at_1` when `attempts_per_task == 1`).
    pub pass_rate: f64,
    #[serde(default)]
    pub pass_at_1: f64,
    #[serde(default = "one_attempt")]
    pub attempts_per_task: usize,
    pub total_elapsed_ms: u64,
    pub results: Vec<RealBenchTaskResult>,
}

/// Built-in 3-task real coding suite so `arh bench --suite real` runs out of the box.
pub fn builtin_mini_suite() -> Vec<RealBenchTask> {
    let mut f1 = HashMap::new();
    f1.insert(
        "config.json".into(),
        "{\n  \"service\": \"arh-api\",\n  \"port\": 8080,\n  \"retries\": 0\n}\n".into(),
    );
    let mut f2 = HashMap::new();
    f2.insert(
        "math.js".into(),
        "function sumEven(nums) {\n  return nums.filter(n => n % 2 === 1).reduce((a, b) => a + b, 0);\n}\nconsole.log(sumEven([1, 2, 3, 4, 5, 6]));\n".into(),
    );
    let mut f3 = HashMap::new();
    f3.insert("README.md".into(), "# Demo\nVersion: 0.1.0\n".into());
    f3.insert("VERSION".into(), "0.1.0\n".into());

    let (v1, v2, v3) = if cfg!(windows) {
        (
            "$j = Get-Content config.json -Raw | ConvertFrom-Json; if ($j.retries -eq 3) { exit 0 } else { exit 1 }",
            "$c = Get-Content math.js -Raw; if ($c -match '% 2 === 0' -or $c -match '% 2 == 0') { exit 0 } else { exit 1 }",
            "$a = (Get-Content VERSION -Raw).Trim(); $b = Get-Content README.md -Raw; if ($a -eq '0.2.0' -and $b -match '0.2.0') { exit 0 } else { exit 1 }",
        )
    } else {
        (
            "grep -q '\"retries\": 3' config.json",
            "grep -Eq '% 2 ===? 0' math.js",
            "grep -q '0.2.0' VERSION && grep -q '0.2.0' README.md",
        )
    };

    vec![
        RealBenchTask {
            id: "config-retry-fix".into(),
            prompt: "Update `config.json` so `retries` is set to `3` while keeping valid JSON.".into(),
            repo_dir: None,
            files: f1,
            verify_cmd: v1.into(),
            timeout_secs: 60,
            docker_image: None,
            setup_cmd: None,
            dataset_kind: Some("arh".into()),
        },
        RealBenchTask {
            id: "js-even-sum-bug".into(),
            prompt: "Fix the bug in `math.js` so `sumEven` sums EVEN numbers instead of odd numbers.".into(),
            repo_dir: None,
            files: f2,
            verify_cmd: v2.into(),
            timeout_secs: 60,
            docker_image: None,
            setup_cmd: None,
            dataset_kind: Some("arh".into()),
        },
        RealBenchTask {
            id: "multi-file-version-bump".into(),
            prompt: "Bump version from `0.1.0` to `0.2.0` in both `VERSION` and `README.md`.".into(),
            repo_dir: None,
            files: f3,
            verify_cmd: v3.into(),
            timeout_secs: 60,
            docker_image: None,
            setup_cmd: None,
            dataset_kind: Some("arh".into()),
        },
    ]
}

/// Load tasks from a JSON array or JSONL file (ARH, Terminal-Bench, or SWE-bench format).
pub fn load_tasks_file(path: &Path) -> Result<Vec<RealBenchTask>> {
    let raw = std::fs::read_to_string(path)?;
    let trimmed = raw.trim();
    if trimmed.starts_with('[') {
        let arr: Vec<Value> = serde_json::from_str(trimmed).map_err(Error::from)?;
        return arr
            .iter()
            .enumerate()
            .map(|(idx, v)| {
                super::harbor::parse_benchmark_task(v)
                    .map_err(|e| Error::Invalid(format!("item {}: {e}", idx + 1)))
            })
            .collect();
    }
    let mut tasks = Vec::new();
    for (idx, line) in trimmed.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let val: Value = serde_json::from_str(l)
            .map_err(|e| Error::Invalid(format!("line {}: {e}", idx + 1)))?;
        let t = super::harbor::parse_benchmark_task(&val)
            .map_err(|e| Error::Invalid(format!("line {}: {e}", idx + 1)))?;
        tasks.push(t);
    }
    Ok(tasks)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let name = entry.file_name();
        if matches!(name.to_str(), Some(".git" | "target" | "node_modules")) {
            continue;
        }
        let target = dst.join(&name);
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else {
            std::fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

/// Materialize an isolated temporary workspace for a benchmark task.
pub fn materialize_workspace(task: &RealBenchTask) -> Result<PathBuf> {
    let safe_id: String = task
        .id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(40)
        .collect();
    let dir = std::env::temp_dir().join(format!("arh_rbench_{}_{}", safe_id, crate::osar_core::new_id("w")));
    std::fs::create_dir_all(&dir)?;
    if let Some(src) = &task.repo_dir {
        if src.is_dir() {
            copy_dir_recursive(src, &dir)?;
        }
    }
    for (rel, body) in &task.files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&p, body)?;
    }
    Ok(dir)
}

/// Run the task's ground-truth verification command inside host `workdir`.
pub async fn run_verify_cmd(workdir: &Path, cmd: &str, timeout_secs: u64) -> (bool, i32, String) {
    let mut c = if cfg!(windows) {
        let mut p = tokio::process::Command::new("powershell");
        p.args(["-NoProfile", "-NonInteractive", "-Command", cmd]);
        #[cfg(windows)]
        {
            p.creation_flags(0x08000000);
        }
        p
    } else {
        let mut p = tokio::process::Command::new("sh");
        p.args(["-c", cmd]);
        p
    };
    c.current_dir(workdir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    match tokio::time::timeout(Duration::from_secs(timeout_secs.clamp(5, 600)), c.output()).await {
        Ok(Ok(out)) => {
            let code = out.status.code().unwrap_or(-1);
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            if !out.stderr.is_empty() {
                text.push_str(&String::from_utf8_lossy(&out.stderr));
            }
            (out.status.success(), code, text.trim().to_string())
        }
        Ok(Err(e)) => (false, -1, format!("verify spawn failed: {e}")),
        Err(_) => (false, -1, "verify timed out".into()),
    }
}

async fn run_cmd_for_bench(
    harness: &Harness,
    sbx_cfg: &WorkspaceSandboxConfig,
    session_id: &str,
    workdir: &Path,
    cmd: &str,
    timeout_secs: u64,
) -> (bool, i32, String) {
    if sbx_cfg.backend.is_container() {
        match harness
            .containers
            .exec(
                sbx_cfg,
                session_id,
                workdir,
                cmd,
                Duration::from_secs(timeout_secs.clamp(5, 600)),
            )
            .await
        {
            Ok(out) if out.timed_out => (false, -1, "container verify timed out".into()),
            Ok(out) => {
                let mut text = out.stdout;
                if !out.stderr.is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&out.stderr);
                }
                (out.exit_code == 0, out.exit_code, text.trim().to_string())
            }
            Err(e) => (false, -1, format!("container verify failed: {e}")),
        }
    } else {
        run_verify_cmd(workdir, cmd, timeout_secs).await
    }
}

/// Execute a full `RealBenchTask` suite (1 attempt per task) against a live ARH `Harness` + `Agent`.
pub async fn run_real_benchmark(
    harness: &Harness,
    agent: &Agent,
    user_id: &str,
    native_tools: bool,
    mode: HarnessMode,
    suite_name: &str,
    tasks: &[RealBenchTask],
) -> Result<RealBenchReport> {
    run_real_benchmark_with_attempts(harness, agent, user_id, native_tools, mode, suite_name, tasks, 1).await
}

/// Execute a `RealBenchTask` suite with `attempts` trials per task (`pass@k` + `pass@1`).
#[allow(clippy::too_many_arguments)]
pub async fn run_real_benchmark_with_attempts(
    harness: &Harness,
    agent: &Agent,
    user_id: &str,
    native_tools: bool,
    mode: HarnessMode,
    suite_name: &str,
    tasks: &[RealBenchTask],
    attempts: usize,
) -> Result<RealBenchReport> {
    let k = attempts.max(1);
    let suite_t0 = Instant::now();
    let mut results = Vec::with_capacity(tasks.len());
    let prev_auto = harness.is_auto_approve();
    let base_sbx = harness.sandbox_config();
    harness.set_auto_approve(true);

    for task in tasks {
        let task_t0 = Instant::now();
        let mut successes = 0usize;
        let mut first_passed = false;
        let mut total_turns = 0usize;
        let mut total_tools = 0usize;
        let mut total_tokens = 0u64;
        let mut total_cost = 0.0f64;
        let mut sum_cache = 0.0f64;
        let mut last_exit = -1i32;
        let mut last_output = String::new();

        let mut task_sbx = base_sbx.clone();
        if task_sbx.backend.is_container() {
            if let Some(img) = &task.docker_image {
                if !img.trim().is_empty() {
                    task_sbx.image = img.trim().to_string();
                }
            }
            harness.set_sandbox(task_sbx.clone());
        }

        for attempt in 0..k {
            let ws = materialize_workspace(task)?;
            let bench_sid = format!("bench_{}_{}_{}", task.id, attempt, crate::osar_core::new_id("b"));
            if let Some(setup) = &task.setup_cmd {
                if !setup.trim().is_empty() {
                    let _ = run_cmd_for_bench(harness, &task_sbx, &bench_sid, &ws, setup, task.timeout_secs).await;
                }
            }

            if let Ok(res) = harness
                .run_prompt_for_job(
                    &task.prompt,
                    agent,
                    user_id,
                    Some(bench_sid.clone()),
                    Some(ws.clone()),
                    native_tools,
                    mode,
                    &|_, _| {},
                    &|_| {},
                )
                .await
            {
                total_turns += res.turns_used;
                total_tools += res.tool_calls_made;
                total_tokens += res.response.usage.input_tokens + res.response.usage.output_tokens;
                total_cost += res.cost_usd.unwrap_or(0.0);
                sum_cache += res.cache_hit_ratio;
            }

            let (ok, code, out) =
                run_cmd_for_bench(harness, &task_sbx, &bench_sid, &ws, &task.verify_cmd, task.timeout_secs).await;
            if ok {
                successes += 1;
                if attempt == 0 {
                    first_passed = true;
                }
            }
            last_exit = code;
            last_output = out;

            if task_sbx.backend.is_container() {
                harness.containers.reset_session(&bench_sid).await;
            }
            let _ = std::fs::remove_dir_all(&ws);
        }

        results.push(RealBenchTaskResult {
            id: task.id.clone(),
            passed: successes > 0,
            exit_code: if successes > 0 { 0 } else { last_exit },
            turns: total_turns / k,
            tool_calls: total_tools / k,
            tokens: total_tokens / (k as u64),
            cost_usd: total_cost / (k as f64),
            elapsed_ms: task_t0.elapsed().as_millis() as u64,
            verify_output: last_output,
            cache_hit_ratio: sum_cache / (k as f64),
            attempts: k,
            successes,
            first_attempt_passed: first_passed,
        });
    }

    harness.set_sandbox(base_sbx);
    harness.set_auto_approve(prev_auto);

    let passed = results.iter().filter(|r| r.passed).count();
    let passed_at_1 = results.iter().filter(|r| r.first_attempt_passed).count();
    let total = results.len();
    let pass_rate = if total > 0 { passed as f64 / total as f64 } else { 0.0 };
    let pass_at_1 = if total > 0 { passed_at_1 as f64 / total as f64 } else { 0.0 };
    Ok(RealBenchReport {
        suite: suite_name.to_string(),
        total,
        passed,
        pass_rate,
        pass_at_1,
        attempts_per_task: k,
        total_elapsed_ms: suite_t0.elapsed().as_millis() as u64,
        results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn real_bench_fixture_isolation_and_verify_scoring_work() {
        let tasks = builtin_mini_suite();
        assert_eq!(tasks.len(), 3);
        let t = &tasks[0];
        let ws = materialize_workspace(t).unwrap();

        // Before fix -> verify fails
        let (ok_before, _, _) = run_verify_cmd(&ws, &t.verify_cmd, 15).await;
        assert!(!ok_before, "unfixed fixture should fail verify_cmd");

        // Apply expected fix -> verify passes
        std::fs::write(
            ws.join("config.json"),
            "{\n  \"service\": \"arh-api\",\n  \"port\": 8080,\n  \"retries\": 3\n}\n",
        )
        .unwrap();
        let (ok_after, code, out) = run_verify_cmd(&ws, &t.verify_cmd, 15).await;
        assert!(ok_after, "fixed fixture should pass (code={code}, out={out})");

        let _ = std::fs::remove_dir_all(&ws);
    }
}
