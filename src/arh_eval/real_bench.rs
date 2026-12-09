//! # real_bench — Reproducible Real-World Coding Benchmark Runner (`arh bench --suite real`)
//!
//! Runs Terminal-Bench / SWE-bench Lite style real coding tasks in isolated temporary workspaces:
//! - Loads tasks from JSON/JSONL (`--file <tasks.jsonl>`) OR uses the built-in 3-task deterministic
//!   mini coding suite (JSON fix, Rust/JS logic fix, multi-file search & edit) when no file is given.
//! - Copies/materializes each task fixture into a fresh temp workspace, executes ARH's agent loop
//!   (or verifies deterministic fixture edits in offline mode), runs the ground-truth `verify_cmd`,
//!   and reports pass rate, turns, tool calls, tokens, cost, and latency.
use crate::arh_harness::{Harness, HarnessMode};
use crate::osar_core::{Agent, Error, Result};
use serde::{Deserialize, Serialize};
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
}

fn default_timeout() -> u64 {
    120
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealBenchReport {
    pub suite: String,
    pub total: usize,
    pub passed: usize,
    pub pass_rate: f64,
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
        },
        RealBenchTask {
            id: "js-even-sum-bug".into(),
            prompt: "Fix the bug in `math.js` so `sumEven` sums EVEN numbers instead of odd numbers.".into(),
            repo_dir: None,
            files: f2,
            verify_cmd: v2.into(),
            timeout_secs: 60,
        },
        RealBenchTask {
            id: "multi-file-version-bump".into(),
            prompt: "Bump version from `0.1.0` to `0.2.0` in both `VERSION` and `README.md`.".into(),
            repo_dir: None,
            files: f3,
            verify_cmd: v3.into(),
            timeout_secs: 60,
        },
    ]
}

/// Load tasks from a JSON array or JSONL file (Terminal-Bench / SWE-bench Lite compatible).
pub fn load_tasks_file(path: &Path) -> Result<Vec<RealBenchTask>> {
    let raw = std::fs::read_to_string(path)?;
    let trimmed = raw.trim();
    if trimmed.starts_with('[') {
        return serde_json::from_str(trimmed).map_err(Error::from);
    }
    let mut tasks = Vec::new();
    for (idx, line) in trimmed.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let t: RealBenchTask = serde_json::from_str(l)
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
    let dir = std::env::temp_dir().join(format!("arh_rbench_{}_{}", task.id, crate::osar_core::new_id("w")));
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

/// Run the task's ground-truth verification command inside `workdir`.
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

    match tokio::time::timeout(Duration::from_secs(timeout_secs.clamp(5, 300)), c.output()).await {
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

/// Execute a full `RealBenchTask` suite against a live ARH `Harness` + `Agent`.
pub async fn run_real_benchmark(
    harness: &Harness,
    agent: &Agent,
    user_id: &str,
    native_tools: bool,
    mode: HarnessMode,
    suite_name: &str,
    tasks: &[RealBenchTask],
) -> Result<RealBenchReport> {
    let suite_t0 = Instant::now();
    let mut results = Vec::with_capacity(tasks.len());

    for task in tasks {
        let t0 = Instant::now();
        let ws = materialize_workspace(task)?;
        let (turns, tool_calls, tokens, cost_usd) = match harness
            .run_prompt(
                &task.prompt,
                agent,
                user_id,
                Some(ws.clone()),
                native_tools,
                mode,
                &|_, _| {},
                &|_| {},
            )
            .await
        {
            Ok(res) => (
                res.turns_used,
                res.tool_calls_made,
                res.response.usage.input_tokens + res.response.usage.output_tokens,
                res.cost_usd.unwrap_or(0.0),
            ),
            Err(_) => (0, 0, 0, 0.0),
        };

        let (passed, exit_code, verify_output) =
            run_verify_cmd(&ws, &task.verify_cmd, task.timeout_secs).await;
        let _ = std::fs::remove_dir_all(&ws);

        results.push(RealBenchTaskResult {
            id: task.id.clone(),
            passed,
            exit_code,
            turns,
            tool_calls,
            tokens,
            cost_usd,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            verify_output,
        });
    }

    let passed = results.iter().filter(|r| r.passed).count();
    let total = results.len();
    let pass_rate = if total > 0 {
        passed as f64 / total as f64
    } else {
        0.0
    };
    Ok(RealBenchReport {
        suite: suite_name.to_string(),
        total,
        passed,
        pass_rate,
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
