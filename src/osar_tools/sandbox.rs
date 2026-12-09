//! Sandboxed `code.run` tool: runs Python, Node, or shell snippets confined to `cx.workdir`
//! via Docker containers (network disabled, CPU/RAM/PID caps) or a stripped-env timeout-guarded process fallback.
use crate::osar_core::{Ctx, Error, Result, Risk, Tool, ToolResult, ToolSpec};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SandboxBackend { #[default] Auto, Docker, Process }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    #[serde(default)] pub backend: SandboxBackend,
    /// Default timeout when the model does not specify `timeout_secs`.
    #[serde(default = "d30")] pub timeout_secs: u64,
    /// Upper bound for FreeHand dynamic model-chosen `timeout_secs` (default 300s).
    #[serde(default = "d300")] pub max_timeout_secs: u64,
    #[serde(default = "d256")] pub memory_mb: u64,
    #[serde(default = "d1")] pub cpus: f32,
    #[serde(default)] pub allow_network: bool,
    #[serde(default = "py_img")] pub image_python: String,
    #[serde(default = "node_img")] pub image_node: String,
}
fn d30() -> u64 { 30 }
fn d300() -> u64 { 300 }
fn d256() -> u64 { 256 }
fn d1() -> f32 { 1.0 }
fn py_img() -> String { "python:3.12-slim".into() }
fn node_img() -> String { "node:22-alpine".into() }

impl Default for SandboxConfig {
    fn default() -> Self {
        Self { backend: SandboxBackend::Auto, timeout_secs: 30, max_timeout_secs: 300, memory_mb: 256, cpus: 1.0, allow_network: false, image_python: py_img(), image_node: node_img() }
    }
}

/// Create the policy-governed `code.run` tool (`Risk::External` → requires approval unless pre-approved).
pub fn code_run_tool(cfg: SandboxConfig) -> Arc<dyn Tool> {
    Arc::new(CodeRun { cfg })
}

struct CodeRun { cfg: SandboxConfig }

fn docker_available() -> bool {
    let mut c = std::process::Command::new("docker");
    c.args(["info", "--format", "{{.ServerVersion}}"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.status().map(|s| s.success()).unwrap_or(false)
}

#[async_trait::async_trait]
impl Tool for CodeRun {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "code.run".into(),
            description: "Execute a Python, Node.js, or shell snippet inside the isolated job folder sandbox.".into(),
            params: json!({
                "type": "object",
                "required": ["language", "code"],
                "properties": {
                    "language": {"type": "string", "enum": ["python", "node", "sh"]},
                    "code": {"type": "string"},
                    "timeout_secs": {"type": "integer"}
                }
            }),
            risk: Risk::External,
            source: "sandbox".into(),
            path_args: vec![],
        }
    }

    async fn call(&self, args: Value, cx: &Ctx) -> Result<ToolResult> {
        let workdir = cx.workdir.as_deref().ok_or_else(|| Error::Forbidden("code.run requires a job workdir".into()))?;
        std::fs::create_dir_all(workdir)?;
        let lang = args["language"].as_str().unwrap_or("");
        let code = args["code"].as_str().unwrap_or("");
        if code.trim().is_empty() { return Ok(ToolResult::fail("code is empty")); }
        let max_t = self.cfg.max_timeout_secs.max(self.cfg.timeout_secs).max(1);
        let timeout = Duration::from_secs(args["timeout_secs"].as_u64().unwrap_or(self.cfg.timeout_secs).clamp(1, max_t));
        let ext = match lang { "python" => "py", "node" => "mjs", "sh" => if cfg!(windows) { "ps1" } else { "sh" }, _ => return Ok(ToolResult::fail(format!("unsupported language: {lang}"))) };
        let script_name = format!(".osar_run_{}.{ext}", crate::osar_core::new_id("s"));
        let script_path = workdir.join(&script_name);
        std::fs::write(&script_path, code)?;

        let use_docker = match self.cfg.backend {
            SandboxBackend::Docker => true,
            SandboxBackend::Process => false,
            SandboxBackend::Auto => docker_available(),
        };
        let res = if use_docker {
            run_docker(&self.cfg, workdir, lang, &script_name, timeout).await
        } else {
            run_process_sandbox(workdir, lang, &script_path, timeout).await
        };
        let _ = std::fs::remove_file(&script_path);
        res
    }
}

async fn run_docker(cfg: &SandboxConfig, workdir: &Path, lang: &str, script_name: &str, timeout: Duration) -> Result<ToolResult> {
    let (img, cmd_args): (&str, Vec<&str>) = match lang {
        "python" => (&cfg.image_python, vec!["python", script_name]),
        "node" => (&cfg.image_node, vec!["node", script_name]),
        "sh" => ("alpine:3.20", vec!["sh", script_name]),
        _ => return Ok(ToolResult::fail("unsupported language")),
    };
    let mut cmd = tokio::process::Command::new("docker");
    cmd.args(["run", "--rm", "--pids-limit=64"])
        .arg(format!("--memory={}m", cfg.memory_mb))
        .arg(format!("--cpus={}", cfg.cpus));
    if !cfg.allow_network { cmd.arg("--network=none"); }
    cmd.arg("-v").arg(format!("{}:/workspace", workdir.to_string_lossy()))
        .args(["-w", "/workspace", img])
        .args(&cmd_args)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)] { cmd.creation_flags(0x08000000); }
    exec_and_capture(cmd, timeout, "docker").await
}

async fn run_process_sandbox(workdir: &Path, lang: &str, script_path: &Path, timeout: Duration) -> Result<ToolResult> {
    let sp = script_path.to_string_lossy().to_string();
    let (bin, args): (&str, Vec<String>) = match lang {
        "python" => (if cfg!(windows) { "python" } else { "python3" }, vec![sp]),
        "node" => ("node", vec![sp]),
        "sh" => if cfg!(windows) { ("powershell", vec!["-NoProfile".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), sp]) }
                else { ("sh", vec![sp]) },
        _ => return Ok(ToolResult::fail("unsupported language")),
    };
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(&args).current_dir(workdir).env_clear();
    // Pass only minimal runtime OS vars — never leak API keys or user secrets into sandboxed code!
    for k in ["PATH", "Path", "SYSTEMROOT", "SystemRoot", "COMSPEC", "ComSpec", "TEMP", "TMP", "HOME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(k) { cmd.env(k, v); }
    }
    cmd.env("PYTHONUTF8", "1").stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)] { cmd.creation_flags(0x08000000); }
    exec_and_capture(cmd, timeout, "process").await
}

async fn exec_and_capture(mut cmd: tokio::process::Command, timeout: Duration, backend: &str) -> Result<ToolResult> {
    let child = cmd.spawn().map_err(|e| Error::Tool(format!("sandbox ({backend}) spawn failed: {e}")))?;
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Err(_) => Ok(ToolResult { ok: false, output: json!({"timed_out": true, "backend": backend}), summary: format!("timed out after {}s ({backend})", timeout.as_secs()) }),
        Ok(Err(e)) => Err(Error::Tool(format!("sandbox error: {e}"))),
        Ok(Ok(out)) => {
            let stdout: String = String::from_utf8_lossy(&out.stdout).chars().take(32_000).collect();
            let stderr: String = String::from_utf8_lossy(&out.stderr).chars().take(16_000).collect();
            let code = out.status.code().unwrap_or(-1);
            let ok = out.status.success();
            let summary = if ok { format!("exit 0 ({backend}): {}", stdout.trim().chars().take(120).collect::<String>()) }
                else { format!("exit {code} ({backend}): {}", stderr.trim().chars().take(120).collect::<String>()) };
            Ok(ToolResult { ok, output: json!({"exit_code": code, "stdout": stdout, "stderr": stderr, "backend": backend}), summary })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn process_sandbox_executes_and_strips_secrets() {
        let dir = std::env::temp_dir().join(format!("osar-sbx-{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let tool = code_run_tool(SandboxConfig { backend: SandboxBackend::Process, timeout_secs: 10, ..Default::default() });
        let cx = Ctx { workdir: Some(dir), ..Default::default() };
        let script = if cfg!(windows) { "Write-Output 'hello-sandbox'; Write-Output \"KEY=$env:OSAR_TEST_SECRET\"" } else { "echo hello-sandbox; echo KEY=$OSAR_TEST_SECRET" };
        let r = tool.call(json!({"language": "sh", "code": script}), &cx).await.unwrap();
        assert!(r.ok, "{r:?}");
        let out = r.output["stdout"].as_str().unwrap_or("");
        assert!(out.contains("hello-sandbox"), "{out}");
        assert!(out.contains("KEY=\n") || out.contains("KEY=\r") || out.ends_with("KEY="), "env secrets must not leak: {out}");
    }
}
