//! # container_ws — First-Class Container Workspace Backend (`docker` & `opensandbox`)
//!
//! Brings OpenHands-style session-scoped container isolation to ARH while preserving ARH's
//! default zero-setup `host` workflow:
//! - `WorkspaceBackend::Host` (default): direct persistent host shell (`ShellSessionPool`).
//! - `WorkspaceBackend::Docker`: binds `<workdir>` to `/workspace` inside an isolated,
//!   resource-capped `docker run -d --rm` session container (no host secrets leaked), running
//!   consecutive `shell.exec` turns via `docker exec` with stateful `cwd` and exported env vars.
//! - `WorkspaceBackend::OpenSandbox`: promotes `osar_sandbox::opensandbox::OpenSandboxClient`
//!   into a persistent multi-turn container workspace backend over HTTP.
use crate::arh_harness::shell_session::ShellExecOutput;
use crate::osar_core::{Error, Result, ToolResult};
use crate::osar_sandbox::opensandbox::{OpenSandboxClient, OpenSandboxConfig};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub const DEFAULT_CONTAINER_IMAGE: &str = "python:3.12-slim";
pub const CONTAINER_MOUNT_ROOT: &str = "/workspace";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceBackend {
    #[default]
    Host,
    Docker,
    OpenSandbox,
}

impl WorkspaceBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Docker => "docker",
            Self::OpenSandbox => "opensandbox",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "host" | "local" | "native" | "off" | "none" => Some(Self::Host),
            "docker" | "container" => Some(Self::Docker),
            "opensandbox" | "open-sandbox" | "open_sandbox" => Some(Self::OpenSandbox),
            _ => None,
        }
    }

    pub fn is_container(self) -> bool {
        !matches!(self, Self::Host)
    }
}

impl std::fmt::Display for WorkspaceBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceSandboxConfig {
    #[serde(default)]
    pub backend: WorkspaceBackend,
    #[serde(default = "default_image")]
    pub image: String,
    /// Docker network mode (`bridge`, `none`, `host`). Default `bridge` for dev, `none` for air-gapped evals.
    #[serde(default = "default_network")]
    pub network: String,
    #[serde(default = "default_memory_mb")]
    pub memory_mb: u64,
    #[serde(default = "default_cpus")]
    pub cpus: f32,
    #[serde(default = "default_pids")]
    pub pids_limit: u32,
    /// Optional OpenSandbox server URL override (`OPENSANDBOX_URL`, default `http://127.0.0.1:8080`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opensandbox_url: Option<String>,
}

fn default_image() -> String {
    DEFAULT_CONTAINER_IMAGE.into()
}
fn default_network() -> String {
    "bridge".into()
}
fn default_memory_mb() -> u64 {
    2_048
}
fn default_cpus() -> f32 {
    2.0
}
fn default_pids() -> u32 {
    256
}

impl Default for WorkspaceSandboxConfig {
    fn default() -> Self {
        Self {
            backend: WorkspaceBackend::Host,
            image: default_image(),
            network: default_network(),
            memory_mb: default_memory_mb(),
            cpus: default_cpus(),
            pids_limit: default_pids(),
            opensandbox_url: None,
        }
    }
}

impl WorkspaceSandboxConfig {
    /// Load workspace sandbox configuration from `ARH_SANDBOX*` / `OPENSANDBOX_URL` environment variables.
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if let Ok(b) = std::env::var("ARH_SANDBOX") {
            if let Some(parsed) = WorkspaceBackend::parse(&b) {
                cfg.backend = parsed;
            }
        }
        if let Ok(img) = std::env::var("ARH_SANDBOX_IMAGE") {
            if !img.trim().is_empty() {
                cfg.image = img.trim().to_string();
            }
        }
        if let Ok(net) = std::env::var("ARH_SANDBOX_NETWORK") {
            if !net.trim().is_empty() {
                cfg.network = net.trim().to_string();
            }
        }
        if let Ok(mem) = std::env::var("ARH_SANDBOX_MEMORY_MB") {
            if let Ok(v) = mem.trim().parse::<u64>() {
                cfg.memory_mb = v.clamp(128, 65_536);
            }
        }
        if let Ok(cpus) = std::env::var("ARH_SANDBOX_CPUS") {
            if let Ok(v) = cpus.trim().parse::<f32>() {
                if v > 0.0 {
                    cfg.cpus = v.clamp(0.25, 64.0);
                }
            }
        }
        if let Ok(url) = std::env::var("OPENSANDBOX_URL") {
            if !url.trim().is_empty() {
                cfg.opensandbox_url = Some(url.trim().to_string());
            }
        }
        cfg
    }

    pub fn summary(&self) -> String {
        match self.backend {
            WorkspaceBackend::Host => "host (native workspace process)".into(),
            WorkspaceBackend::Docker => format!(
                "docker (image={}, net={}, mem={}MB, cpus={})",
                self.image, self.network, self.memory_mb, self.cpus
            ),
            WorkspaceBackend::OpenSandbox => format!(
                "opensandbox (image={}, url={})",
                self.image,
                self.opensandbox_url
                    .as_deref()
                    .unwrap_or("http://127.0.0.1:8080")
            ),
        }
    }
}

/// Check whether a local `docker` daemon is reachable.
pub fn docker_daemon_available() -> bool {
    let mut c = std::process::Command::new("docker");
    c.args(["info", "--format", "{{.ServerVersion}}"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.status().map(|s| s.success()).unwrap_or(false)
}

/// Normalize a host path for `docker run -v <host>:/workspace` (strips Windows `\\?\` verbatim prefix).
pub fn docker_bind_mount_arg(host_workdir: &Path) -> String {
    let canon = std::fs::canonicalize(host_workdir).unwrap_or_else(|_| host_workdir.to_path_buf());
    let raw = canon.to_string_lossy();
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    format!("{clean}:{CONTAINER_MOUNT_ROOT}")
}

/// Build hardened `docker run` CLI arguments for a session container.
/// Never forwards host environment variables (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, etc.).
pub fn build_docker_run_args(
    cfg: &WorkspaceSandboxConfig,
    host_workdir: &Path,
    container_name: &str,
) -> Vec<String> {
    vec![
        "run".into(),
        "-d".into(),
        "--rm".into(),
        "--name".into(),
        container_name.to_string(),
        "--label".into(),
        "arh.managed=true".into(),
        format!("--pids-limit={}", cfg.pids_limit.max(32)),
        format!("--memory={}m", cfg.memory_mb.max(128)),
        format!("--cpus={}", cfg.cpus.max(0.25)),
        format!("--network={}", if cfg.network.trim().is_empty() { "bridge" } else { cfg.network.trim() }),
        "--security-opt=no-new-privileges".into(),
        "-v".into(),
        docker_bind_mount_arg(host_workdir),
        "-w".into(),
        CONTAINER_MOUNT_ROOT.into(),
        cfg.image.clone(),
        "sh".into(),
        "-c".into(),
        "trap 'exit 0' TERM INT; while :; do sleep 3600; done".into(),
    ]
}

/// Wrap a POSIX shell command so consecutive container calls preserve working directory and
/// exported environment variables via an `EXIT` trap sentinel.
pub fn wrap_stateful_container_sh(
    command: &str,
    cwd: &str,
    env_file: &str,
    sentinel: &str,
) -> String {
    let safe_cwd = cwd.replace('\'', "'\\''");
    let safe_env = env_file.replace('\'', "'\\''");
    format!(
        "[ -f '{safe_env}' ] && . '{safe_env}' >/dev/null 2>&1\n\
         cd '{safe_cwd}' >/dev/null 2>&1 || cd {CONTAINER_MOUNT_ROOT} >/dev/null 2>&1 || true\n\
         trap '__arh_rc=$?; __arh_pwd=$(pwd -P 2>/dev/null || pwd); export -p > '\\''{safe_env}'\\'' 2>/dev/null || true; printf \"\\n%s:%s:%s\\n\" \"{sentinel}\" \"$__arh_rc\" \"$__arh_pwd\"' EXIT\n\
         {command}\n"
    )
}

/// Extract `(exit_code, cleaned_stdout, new_container_cwd)` from sentinel-terminated output.
pub fn parse_sentinel_output(
    raw_stdout: &str,
    sentinel: &str,
    fallback_cwd: &str,
) -> (Option<i32>, String, String) {
    let prefix = format!("{sentinel}:");
    let mut kept = Vec::new();
    let mut code = None;
    let mut new_cwd = fallback_cwd.to_string();
    for line in raw_stdout.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            let mut parts = rest.splitn(2, ':');
            code = parts.next().and_then(|s| s.trim().parse::<i32>().ok());
            if let Some(dir) = parts.next() {
                let d = dir.trim();
                if !d.is_empty() {
                    new_cwd = d.to_string();
                }
            }
        } else {
            kept.push(trimmed);
        }
    }
    // Trim trailing blank line introduced before sentinel printf
    if kept.last().is_some_and(|l| l.is_empty()) && code.is_some() {
        kept.pop();
    }
    (code, kept.join("\n"), new_cwd)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SessionKey {
    session_id: String,
    workdir: PathBuf,
    backend: WorkspaceBackend,
    image: String,
}

enum SessionHandle {
    Docker {
        container_id: String,
        cwd: String,
        env_file: String,
    },
    OpenSandbox {
        client: Arc<OpenSandboxClient>,
        sandbox_id: String,
        cwd: String,
        env_file: String,
    },
}

/// Pool of live session containers (`Docker` and `OpenSandbox`) keyed by `(session_id, workdir, backend, image)`.
#[derive(Default, Clone)]
pub struct ContainerWorkspacePool {
    sessions: Arc<Mutex<HashMap<SessionKey, Arc<Mutex<SessionHandle>>>>>,
}

impl ContainerWorkspacePool {
    pub fn new() -> Self {
        Self::default()
    }

    fn opensandbox_client(cfg: &WorkspaceSandboxConfig) -> OpenSandboxClient {
        let mut ocfg = OpenSandboxConfig::default();
        if let Some(url) = &cfg.opensandbox_url {
            if !url.trim().is_empty() {
                ocfg.base_url = url.trim().to_string();
            }
        }
        if !cfg.image.trim().is_empty() {
            ocfg.default_image = cfg.image.clone();
        }
        OpenSandboxClient::new(ocfg)
    }

    async fn get_or_create(
        &self,
        cfg: &WorkspaceSandboxConfig,
        session_id: &str,
        workdir: &Path,
    ) -> Result<Arc<Mutex<SessionHandle>>> {
        let canon = std::fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf());
        let key = SessionKey {
            session_id: session_id.to_string(),
            workdir: canon.clone(),
            backend: cfg.backend,
            image: cfg.image.clone(),
        };
        let mut map = self.sessions.lock().await;
        if let Some(existing) = map.get(&key) {
            return Ok(existing.clone());
        }

        let env_tag: String = session_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(24)
            .collect();
        let env_file = format!("/tmp/.arh_env_{}", if env_tag.is_empty() { "default" } else { &env_tag });

        let handle = match cfg.backend {
            WorkspaceBackend::Host => {
                return Err(Error::Invalid("ContainerWorkspacePool called with host backend".into()));
            }
            WorkspaceBackend::Docker => {
                let cname = format!("arh-ws-{}", crate::osar_core::new_id("c").replace('_', "-"));
                let args = build_docker_run_args(cfg, &canon, &cname);
                let mut cmd = tokio::process::Command::new("docker");
                cmd.args(&args)
                    .env_clear()
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped());
                for k in ["PATH", "Path", "SYSTEMROOT", "SystemRoot", "HOME", "USERPROFILE", "DOCKER_HOST", "DOCKER_CONFIG", "TEMP", "TMP"] {
                    if let Ok(v) = std::env::var(k) {
                        cmd.env(k, v);
                    }
                }
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x08000000);
                }
                let out = tokio::time::timeout(Duration::from_secs(120), cmd.output())
                    .await
                    .map_err(|_| Error::Tool(format!("docker run timed out starting image `{}`", cfg.image)))?
                    .map_err(|e| Error::Tool(format!("failed to invoke `docker` (is Docker installed and running?): {e}")))?;
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(Error::Tool(format!(
                        "docker workspace startup failed for image `{}`: {}",
                        cfg.image,
                        if stderr.is_empty() { "docker daemon returned non-zero exit".into() } else { stderr }
                    )));
                }
                let cid = String::from_utf8_lossy(&out.stdout).trim().to_string();
                SessionHandle::Docker {
                    container_id: if cid.is_empty() { cname } else { cid },
                    cwd: CONTAINER_MOUNT_ROOT.into(),
                    env_file,
                }
            }
            WorkspaceBackend::OpenSandbox => {
                let client = Arc::new(Self::opensandbox_client(cfg));
                let sid = client
                    .create_sandbox(Some(&cfg.image), 3_600)
                    .await
                    .map_err(Error::Tool)?;
                SessionHandle::OpenSandbox {
                    client,
                    sandbox_id: sid,
                    cwd: CONTAINER_MOUNT_ROOT.into(),
                    env_file,
                }
            }
        };

        let arc = Arc::new(Mutex::new(handle));
        map.insert(key, arc.clone());
        Ok(arc)
    }

    /// Execute `command` inside the session container for `(session_id, workdir)`.
    pub async fn exec(
        &self,
        cfg: &WorkspaceSandboxConfig,
        session_id: &str,
        workdir: &Path,
        command: &str,
        timeout: Duration,
    ) -> Result<ShellExecOutput> {
        let t0 = Instant::now();
        let handle_arc = self.get_or_create(cfg, session_id, workdir).await?;
        let mut guard = handle_arc.lock().await;
        let sentinel = format!("__ARH_CEND_{}__", crate::osar_core::new_id("s"));

        match &mut *guard {
            SessionHandle::Docker {
                container_id,
                cwd,
                env_file,
            } => {
                let wrapped = wrap_stateful_container_sh(command, cwd, env_file, &sentinel);
                let mut cmd = tokio::process::Command::new("docker");
                cmd.args(["exec", "-i", container_id, "sh", "-c", &wrapped])
                    .env_clear()
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .kill_on_drop(true);
                for k in ["PATH", "Path", "SYSTEMROOT", "SystemRoot", "HOME", "USERPROFILE", "DOCKER_HOST", "DOCKER_CONFIG", "TEMP", "TMP"] {
                    if let Ok(v) = std::env::var(k) {
                        cmd.env(k, v);
                    }
                }
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x08000000);
                }
                match tokio::time::timeout(timeout, cmd.output()).await {
                    Err(_) => Ok(ShellExecOutput {
                        exit_code: -1,
                        stdout: String::new(),
                        stderr: String::new(),
                        cwd: PathBuf::from(cwd.as_str()),
                        elapsed_ms: t0.elapsed().as_millis() as u64,
                        timed_out: true,
                    }),
                    Ok(Err(e)) => Err(Error::Tool(format!("docker exec error: {e}"))),
                    Ok(Ok(out)) => {
                        let raw_out = String::from_utf8_lossy(&out.stdout);
                        let stderr = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
                        let (parsed_rc, stdout, new_cwd) = parse_sentinel_output(&raw_out, &sentinel, cwd);
                        *cwd = new_cwd.clone();
                        let exit_code = parsed_rc.unwrap_or_else(|| out.status.code().unwrap_or(-1));
                        Ok(ShellExecOutput {
                            exit_code,
                            stdout,
                            stderr,
                            cwd: PathBuf::from(new_cwd),
                            elapsed_ms: t0.elapsed().as_millis() as u64,
                            timed_out: false,
                        })
                    }
                }
            }
            SessionHandle::OpenSandbox {
                client,
                sandbox_id,
                cwd,
                env_file,
            } => {
                let wrapped = wrap_stateful_container_sh(command, cwd, env_file, &sentinel);
                let secs = timeout.as_secs().max(1);
                let res = client.exec_in_sandbox(sandbox_id, &wrapped, secs).await;
                if let Some(err) = res.error {
                    if err.contains("timed out") || err.contains("deadline") {
                        return Ok(ShellExecOutput {
                            exit_code: -1,
                            stdout: res.stdout,
                            stderr: res.stderr,
                            cwd: PathBuf::from(cwd.as_str()),
                            elapsed_ms: t0.elapsed().as_millis() as u64,
                            timed_out: true,
                        });
                    }
                    return Err(Error::Tool(err));
                }
                let (parsed_rc, stdout, new_cwd) = parse_sentinel_output(&res.stdout, &sentinel, cwd);
                *cwd = new_cwd.clone();
                let exit_code = parsed_rc.unwrap_or(res.exit_code as i32);
                Ok(ShellExecOutput {
                    exit_code,
                    stdout,
                    stderr: res.stderr,
                    cwd: PathBuf::from(new_cwd),
                    elapsed_ms: t0.elapsed().as_millis() as u64,
                    timed_out: false,
                })
            }
        }
    }

    /// Start a detached `background: true` job inside the session container, writing output to `.arh_outputs/<id>.log`.
    pub async fn spawn_background(
        &self,
        cfg: &WorkspaceSandboxConfig,
        session_id: &str,
        workdir: &Path,
        command: &str,
    ) -> Result<ToolResult> {
        let _ = std::fs::create_dir_all(workdir.join(".arh_outputs"));
        let id = crate::osar_core::new_id("bg");
        let log_rel = format!(".arh_outputs/{id}.log");
        let handle_arc = self.get_or_create(cfg, session_id, workdir).await?;
        let guard = handle_arc.lock().await;

        match &*guard {
            SessionHandle::Docker { container_id, cwd, .. } => {
                let container_log = format!("{CONTAINER_MOUNT_ROOT}/{log_rel}");
                let bg_script = format!(
                    "mkdir -p {CONTAINER_MOUNT_ROOT}/.arh_outputs && cd '{}' 2>/dev/null || cd {CONTAINER_MOUNT_ROOT}; nohup sh -c '{}' > '{}' 2>&1 & echo $!",
                    cwd.replace('\'', "'\\''"),
                    command.replace('\'', "'\\''"),
                    container_log.replace('\'', "'\\''")
                );
                let mut cmd = tokio::process::Command::new("docker");
                cmd.args(["exec", container_id, "sh", "-c", &bg_script])
                    .env_clear()
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped());
                for k in ["PATH", "Path", "SYSTEMROOT", "SystemRoot", "HOME", "USERPROFILE", "DOCKER_HOST", "DOCKER_CONFIG", "TEMP", "TMP"] {
                    if let Ok(v) = std::env::var(k) {
                        cmd.env(k, v);
                    }
                }
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x08000000);
                }
                let out = cmd.output().await.map_err(|e| Error::Tool(format!("docker background exec failed: {e}")))?;
                if !out.status.success() {
                    return Ok(ToolResult::fail(format!(
                        "docker background spawn failed: {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    )));
                }
                let pid = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>().unwrap_or(0);
                Ok(ToolResult {
                    ok: true,
                    output: json!({
                        "ok": true,
                        "background": true,
                        "sandbox": "docker",
                        "pid": pid,
                        "log": log_rel,
                        "hint": format!("Read progress with `tail -n 40 {log_rel}`; stop it with `kill {pid}`.")
                    }),
                    summary: format!("started in docker container background (pid {pid}, log {log_rel})"),
                })
            }
            SessionHandle::OpenSandbox {
                client,
                sandbox_id,
                cwd,
                ..
            } => {
                let bg_script = format!(
                    "mkdir -p /tmp/.arh_outputs && cd '{}' 2>/dev/null || true; nohup sh -c '{}' > '/tmp/{log_rel}' 2>&1 & echo $!",
                    cwd.replace('\'', "'\\''"),
                    command.replace('\'', "'\\''")
                );
                let res = client.exec_in_sandbox(sandbox_id, &bg_script, 15).await;
                if let Some(err) = res.error {
                    return Ok(ToolResult::fail(format!("OpenSandbox background spawn failed: {err}")));
                }
                let pid = res.stdout.trim().lines().last().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0);
                Ok(ToolResult {
                    ok: true,
                    output: json!({
                        "ok": true,
                        "background": true,
                        "sandbox": "opensandbox",
                        "pid": pid,
                        "log": format!("/tmp/{log_rel}"),
                        "hint": format!("Read progress with `tail -n 40 /tmp/{log_rel}`; stop it with `kill {pid}`.")
                    }),
                    summary: format!("started in opensandbox background (pid {pid}, log /tmp/{log_rel})"),
                })
            }
        }
    }

    /// Stop and remove all containers associated with `session_id`.
    pub async fn reset_session(&self, session_id: &str) {
        let removed: Vec<Arc<Mutex<SessionHandle>>> = {
            let mut map = self.sessions.lock().await;
            let keys: Vec<SessionKey> = map
                .keys()
                .filter(|k| k.session_id == session_id)
                .cloned()
                .collect();
            keys.into_iter().filter_map(|k| map.remove(&k)).collect()
        };
        for h in removed {
            Self::teardown_handle(h).await;
        }
    }

    /// Tear down every active container managed by this pool.
    pub async fn shutdown_all(&self) {
        let all: Vec<Arc<Mutex<SessionHandle>>> = {
            let mut map = self.sessions.lock().await;
            map.drain().map(|(_, v)| v).collect()
        };
        for h in all {
            Self::teardown_handle(h).await;
        }
    }

    async fn teardown_handle(h: Arc<Mutex<SessionHandle>>) {
        let guard = h.lock().await;
        match &*guard {
            SessionHandle::Docker { container_id, .. } => {
                let mut cmd = tokio::process::Command::new("docker");
                cmd.args(["rm", "-f", container_id])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                #[cfg(windows)]
                {
                    cmd.creation_flags(0x08000000);
                }
                let _ = tokio::time::timeout(Duration::from_secs(10), cmd.status()).await;
            }
            SessionHandle::OpenSandbox { client, sandbox_id, .. } => {
                let _ = client.destroy_sandbox(sandbox_id).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        extract::Path as AxumPath,
        routing::{delete, get, post},
        Json, Router,
    };
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn docker_args_enforce_caps_mount_and_leak_no_secrets() {
        let cfg = WorkspaceSandboxConfig {
            backend: WorkspaceBackend::Docker,
            image: "python:3.12-slim".into(),
            network: "none".into(),
            memory_mb: 1024,
            cpus: 1.5,
            pids_limit: 128,
            opensandbox_url: None,
        };
        let args = build_docker_run_args(&cfg, Path::new("."), "arh-ws-test");
        assert!(args.contains(&"--rm".to_string()));
        assert!(args.contains(&"--network=none".to_string()));
        assert!(args.contains(&"--memory=1024m".to_string()));
        assert!(args.contains(&"--cpus=1.5".to_string()));
        assert!(args.contains(&"--pids-limit=128".to_string()));
        assert!(args.contains(&"--security-opt=no-new-privileges".to_string()));
        assert!(args.contains(&"python:3.12-slim".to_string()));
        assert!(!args.iter().any(|a| a == "-e" || a.contains("API_KEY")));
        let mount_idx = args.iter().position(|a| a == "-v").unwrap();
        assert!(
            args[mount_idx + 1].ends_with(":/workspace") && !args[mount_idx + 1].starts_with(r"\\?\"),
            "unexpected mount arg: {}",
            args[mount_idx + 1]
        );
    }

    #[test]
    fn sentinel_parser_extracts_exit_code_and_updated_cwd() {
        let sentinel = "__ARH_CEND_abc__";
        let raw = "hello world\nline two\n\n__ARH_CEND_abc__:7:/workspace/src\n";
        let (rc, out, cwd) = parse_sentinel_output(raw, sentinel, "/workspace");
        assert_eq!(rc, Some(7));
        assert_eq!(out, "hello world\nline two");
        assert_eq!(cwd, "/workspace/src");
    }

    #[derive(Default)]
    struct MockOpenSandboxState {
        created: AtomicUsize,
        executed: AtomicUsize,
        destroyed: AtomicUsize,
        last_cwd: std::sync::Mutex<String>,
        exported_var: std::sync::Mutex<String>,
    }

    #[tokio::test]
    async fn opensandbox_session_persists_state_across_turns_and_cleans_up() {
        let state = Arc::new(MockOpenSandboxState::default());
        let app = Router::new()
            .route("/v1/health", get(|| async { Json(json!({"ok": true})) }))
            .route(
                "/v1/sandboxes",
                post({
                    let st = state.clone();
                    move |Json(body): Json<Value>| {
                        let st = st.clone();
                        async move {
                            let n = st.created.fetch_add(1, Ordering::SeqCst) + 1;
                            assert_eq!(body["image"]["uri"], "python:3.12-slim");
                            Json(json!({ "id": format!("sbx-{n}") }))
                        }
                    }
                }),
            )
            .route(
                "/v1/sandboxes/{id}/commands",
                post({
                    let st = state.clone();
                    move |AxumPath(id): AxumPath<String>, Json(body): Json<Value>| {
                        let st = st.clone();
                        async move {
                            assert_eq!(id, "sbx-1", "must reuse the same session container");
                            st.executed.fetch_add(1, Ordering::SeqCst);
                            let cmd = body["command"].as_str().unwrap_or("");
                            // Extract sentinel name from wrapped script
                            let sentinel = cmd
                                .lines()
                                .find_map(|l| {
                                    let idx = l.find("__ARH_CEND_")?;
                                    let rest = &l[idx..];
                                    let end = rest.find('"')?;
                                    Some(rest[..end].to_string())
                                })
                                .unwrap_or_default();

                            if cmd.contains("export FOO=bar42") && cmd.contains("cd src") {
                                *st.exported_var.lock().unwrap() = "bar42".into();
                                *st.last_cwd.lock().unwrap() = "/workspace/src".into();
                                Json(json!({
                                    "exit_code": 0,
                                    "stdout": format!("setup-ok\n\n{sentinel}:0:/workspace/src\n"),
                                    "stderr": ""
                                }))
                            } else {
                                // Verify wrapper restored previous cwd `/workspace/src`
                                assert!(cmd.contains("cd '/workspace/src'"), "cwd not restored in wrapper:\n{cmd}");
                                let val = st.exported_var.lock().unwrap().clone();
                                let cwd = st.last_cwd.lock().unwrap().clone();
                                Json(json!({
                                    "exit_code": 0,
                                    "stdout": format!("FOO={val}\n\n{sentinel}:0:{cwd}\n"),
                                    "stderr": ""
                                }))
                            }
                        }
                    }
                }),
            )
            .route(
                "/v1/sandboxes/{id}",
                delete({
                    let st = state.clone();
                    move |AxumPath(_id): AxumPath<String>| {
                        let st = st.clone();
                        async move {
                            st.destroyed.fetch_add(1, Ordering::SeqCst);
                            Json(json!({"deleted": true}))
                        }
                    }
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let cfg = WorkspaceSandboxConfig {
            backend: WorkspaceBackend::OpenSandbox,
            image: "python:3.12-slim".into(),
            opensandbox_url: Some(format!("http://{addr}")),
            ..Default::default()
        };
        let pool = ContainerWorkspacePool::new();
        let dir = std::env::temp_dir();

        // Turn 1: creates container once, exports var & cds into /workspace/src
        let r1 = pool
            .exec(&cfg, "tab-1", &dir, "export FOO=bar42 && cd src", Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(r1.exit_code, 0);
        assert_eq!(r1.stdout, "setup-ok");
        assert_eq!(r1.cwd, PathBuf::from("/workspace/src"));

        // Turn 2: reuses same container (`created` stays 1) and restores `/workspace/src`
        let r2 = pool
            .exec(&cfg, "tab-1", &dir, "echo FOO=$FOO", Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(r2.exit_code, 0);
        assert_eq!(r2.stdout, "FOO=bar42");
        assert_eq!(state.created.load(Ordering::SeqCst), 1);
        assert_eq!(state.executed.load(Ordering::SeqCst), 2);

        // Shutdown destroys the container cleanly
        pool.shutdown_all().await;
        assert_eq!(state.destroyed.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn harness_routes_shell_exec_through_container_workspace_and_updates_contract() {
        let app = Router::new()
            .route(
                "/v1/sandboxes",
                post(|| async { Json(json!({ "id": "sbx-harness" })) }),
            )
            .route(
                "/v1/sandboxes/{id}/commands",
                post(|AxumPath(_id): AxumPath<String>, Json(body): Json<Value>| async move {
                    let cmd = body["command"].as_str().unwrap_or("");
                    let sentinel = cmd
                        .lines()
                        .find_map(|l| {
                            let idx = l.find("__ARH_CEND_")?;
                            let rest = &l[idx..];
                            let end = rest.find('"')?;
                            Some(rest[..end].to_string())
                        })
                        .unwrap_or_default();
                    Json(json!({
                        "exit_code": 0,
                        "stdout": format!("from-container-sandbox\n\n{sentinel}:0:/workspace\n"),
                        "stderr": ""
                    }))
                }),
            )
            .route("/v1/sandboxes/{id}", delete(|| async { Json(json!({"deleted": true})) }));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let data_dir = std::env::temp_dir().join(format!("arh_cws_{}", crate::osar_core::new_id("d")));
        let h = crate::arh_harness::Harness::boot_with(data_dir.clone(), false, false).await.unwrap();
        let ag = crate::osar_core::Agent {
            id: "arh-cli".into(),
            name: "ARH".into(),
            provider: "anthropic".into(),
            model: "claude-opus-4-6".into(),
            tools: vec!["*".into()],
            ..Default::default()
        };

        // Host mode prompt stays standard; switch to container mode and verify prompt + shell.exec routing
        h.set_sandbox(WorkspaceSandboxConfig {
            backend: WorkspaceBackend::OpenSandbox,
            image: "python:3.12-slim".into(),
            opensandbox_url: Some(format!("http://{addr}")),
            ..Default::default()
        });
        let sys = h.build_system_prompt("run pytest", &ag, Some(&data_dir), crate::arh_harness::HarnessMode::FreeHand);
        assert!(sys.contains("isolated Linux container (opensandbox, image `python:3.12-slim`, POSIX `sh`)"), "{sys}");

        let cx = crate::osar_core::Ctx {
            principal: crate::osar_core::Principal {
                user_id: "test".into(),
                job_id: Some("job-cws".into()),
                ..Default::default()
            },
            workdir: Some(data_dir.clone()),
            ..Default::default()
        };
        let crate::osar_tools::Outcome::Done { result } = h
            .rt
            .tools
            .call(&ag, "shell.exec", json!({"command": "pytest -q"}), &cx)
            .await
            .unwrap()
        else {
            panic!("container shell.exec must not stall on host external approval");
        };
        assert!(result.ok, "{result:?}");
        assert_eq!(result.output["sandbox"], "opensandbox");
        assert_eq!(result.output["stdout"], "from-container-sandbox");

        h.shutdown_containers().await;
        let _ = std::fs::remove_dir_all(&data_dir);
    }
}
