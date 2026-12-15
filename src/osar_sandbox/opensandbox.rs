//! Tier 2 Sandbox Adapter: OpenSandbox (`https://open-sandbox.ai/`) REST client.
//! Connects to a local (`http://127.0.0.1:8080`, Docker/WSL2) or remote OpenSandbox lifecycle server
//! (`OPENSANDBOX_URL` + `OPEN_SANDBOX_API_KEY`) for full Python / Bash / container execution.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenSandboxConfig {
    pub base_url: String,
    #[serde(default)] pub api_key: Option<String>,
    #[serde(default = "default_image")] pub default_image: String,
}
fn default_image() -> String { "python:3.12-slim".into() }

impl Default for OpenSandboxConfig {
    fn default() -> Self {
        Self {
            base_url: std::env::var("OPENSANDBOX_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into()),
            api_key: std::env::var("OPEN_SANDBOX_API_KEY").ok().filter(|s| !s.is_empty()),
            default_image: default_image(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerExecResult {
    pub ok: bool,
    pub exit_code: i64,
    pub stdout: String,
    pub stderr: String,
    pub sandbox_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub struct OpenSandboxClient {
    pub cfg: OpenSandboxConfig,
    http: reqwest::Client,
}

impl OpenSandboxClient {
    pub fn new(cfg: OpenSandboxConfig) -> Self {
        Self {
            cfg,
            http: reqwest::Client::builder().connect_timeout(Duration::from_secs(5)).build().unwrap_or_default(),
        }
    }

    fn auth(&self, mut rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(k) = &self.cfg.api_key {
            rb = rb.header("OPEN-SANDBOX-API-KEY", k).bearer_auth(k);
        }
        rb
    }

    /// Check whether an OpenSandbox lifecycle server is reachable.
    pub async fn health(&self) -> bool {
        let base = self.cfg.base_url.trim_end_matches('/');
        for path in ["/health", "/v1/health", "/v1/sandboxes"] {
            if let Ok(r) = self.auth(self.http.get(format!("{base}{path}"))).timeout(Duration::from_secs(2)).send().await {
                if r.status().is_success() { return true; }
            }
        }
        false
    }

    /// Create a persistent session sandbox container and return its `sandbox_id`.
    pub async fn create_sandbox(&self, image: Option<&str>, timeout_secs: u64) -> std::result::Result<String, String> {
        let base = self.cfg.base_url.trim_end_matches('/');
        let img = image.filter(|s| !s.trim().is_empty()).unwrap_or(&self.cfg.default_image);
        let ttl = timeout_secs.clamp(60, 7_200);
        let create_body = json!({
            "image": { "uri": img },
            "timeout": ttl,
            "entrypoint": ["sleep", ttl.to_string()]
        });
        let created = match self
            .auth(self.http.post(format!("{base}/v1/sandboxes")))
            .json(&create_body)
            .timeout(Duration::from_secs(30))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r
                .json::<Value>()
                .await
                .map_err(|e| format!("bad OpenSandbox create JSON: {e}"))?,
            Ok(r) => {
                let st = r.status();
                let body = r.text().await.unwrap_or_default();
                return Err(format!(
                    "OpenSandbox create HTTP {st}: {}",
                    body.chars().take(300).collect::<String>()
                ));
            }
            Err(e) => return Err(format!("OpenSandbox unreachable at {base}: {e}")),
        };
        let sid = created["id"].as_str().unwrap_or("").trim().to_string();
        if sid.is_empty() {
            return Err("OpenSandbox did not return sandbox id".into());
        }
        Ok(sid)
    }

    /// Execute a command inside an existing OpenSandbox container without tearing it down.
    pub async fn exec_in_sandbox(&self, sandbox_id: &str, command: &str, timeout_secs: u64) -> ContainerExecResult {
        let base = self.cfg.base_url.trim_end_matches('/');
        let exec_url = format!("{base}/v1/sandboxes/{sandbox_id}/commands");
        let cmd_timeout = timeout_secs.clamp(1, 3_600);
        let exec_res = self
            .auth(self.http.post(&exec_url))
            .json(&json!({"command": command, "timeout": cmd_timeout}))
            .timeout(Duration::from_secs(cmd_timeout.saturating_add(15)))
            .send()
            .await;

        match exec_res {
            Ok(r) if r.status().is_success() => {
                let v: Value = r.json().await.unwrap_or_default();
                let code = v["exit_code"].as_i64().or_else(|| v["exitCode"].as_i64()).unwrap_or(0);
                let stdout = v["stdout"].as_str().unwrap_or("").chars().take(65_536).collect();
                let stderr = v["stderr"].as_str().unwrap_or("").chars().take(16_384).collect();
                ContainerExecResult {
                    ok: code == 0,
                    exit_code: code,
                    stdout,
                    stderr,
                    sandbox_id: Some(sandbox_id.to_string()),
                    error: None,
                }
            }
            Ok(r) => {
                let st = r.status();
                let body = r.text().await.unwrap_or_default();
                ContainerExecResult {
                    ok: false,
                    exit_code: -1,
                    stdout: String::new(),
                    stderr: String::new(),
                    sandbox_id: Some(sandbox_id.to_string()),
                    error: Some(format!(
                        "OpenSandbox exec HTTP {st}: {}",
                        body.chars().take(300).collect::<String>()
                    )),
                }
            }
            Err(e) => ContainerExecResult {
                ok: false,
                exit_code: -1,
                stdout: String::new(),
                stderr: String::new(),
                sandbox_id: Some(sandbox_id.to_string()),
                error: Some(format!("OpenSandbox exec error: {e}")),
            },
        }
    }

    /// Destroy an existing OpenSandbox container.
    pub async fn destroy_sandbox(&self, sandbox_id: &str) -> bool {
        let base = self.cfg.base_url.trim_end_matches('/');
        self.auth(self.http.delete(format!("{base}/v1/sandboxes/{sandbox_id}")))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false)
    }

    /// Create an ephemeral sandbox container, execute a command via `execd`, and destroy it.
    pub async fn run_ephemeral(&self, image: Option<&str>, command: &str, timeout_secs: u64) -> ContainerExecResult {
        let sid = match self.create_sandbox(image, timeout_secs.clamp(10, 300)).await {
            Ok(id) => id,
            Err(err) => {
                return ContainerExecResult {
                    ok: false,
                    exit_code: -1,
                    stdout: String::new(),
                    stderr: String::new(),
                    sandbox_id: None,
                    error: Some(err),
                };
            }
        };
        let res = self.exec_in_sandbox(&sid, command, timeout_secs.clamp(5, 180)).await;
        let _ = self.destroy_sandbox(&sid).await;
        res
    }
}
