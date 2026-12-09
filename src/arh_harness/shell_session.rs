//! # shell_session — Stateful Persistent Shell Pool for `shell.exec`
//!
//! Keeps working directory (`cwd`) and exported environment variables alive across consecutive
//! `shell.exec` tool calls in the same session/tab (just like an interactive terminal), while
//! strictly enforcing workspace root confinement and FreeHand dynamic timeouts (1..=300s).
use crate::osar_core::{Error, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

#[derive(Debug, Clone)]
pub struct ShellExecOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub cwd: PathBuf,
    pub elapsed_ms: u64,
    pub timed_out: bool,
}

struct PersistentWorker {
    root: PathBuf,
    cwd: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl PersistentWorker {
    fn spawn(root: &Path) -> Result<Self> {
        let canon = strip_win_verbatim(std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf()));
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("powershell");
            // PowerShell 5.1 with piped stdin hangs unless `-InputFormat None` is set; reading
            // via `[Console]::In.ReadLine()` executes each line immediately in one persistent scope.
            c.args([
                "-NoProfile",
                "-NoLogo",
                "-InputFormat",
                "None",
                "-Command",
                "while ($null -ne ($__l = [Console]::In.ReadLine())) { if ($__l.Length -gt 0) { Invoke-Expression $__l } }",
            ]);
            #[cfg(windows)]
            {
                c.creation_flags(0x08000000);
            }
            c
        } else {
            let mut c = Command::new("sh");
            c.arg("-s");
            c
        };
        cmd.current_dir(&canon)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| Error::Internal(format!("spawn persistent shell: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Internal("persistent shell missing stdin".into()))?;
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| Error::Internal("persistent shell missing stdout".into()))?,
        );
        Ok(Self {
            root: canon.clone(),
            cwd: canon,
            child,
            stdin,
            stdout,
        })
    }

    async fn run(&mut self, command: &str, timeout: Duration) -> Result<ShellExecOutput> {
        let t0 = Instant::now();
        let token = crate::osar_core::new_id("sh");
        let sentinel = format!("__ARH_END_{token}__");
        let root_str = self.root.to_string_lossy().replace('\'', "''");

        // Wrap user command as a single line on Windows PowerShell `-Command -` so it executes
        // immediately without waiting for EOF, captures exit code, and enforces root confinement.
        let wrapped = if cfg!(windows) {
            let one_line = command.replace("\r\n", "; ").replace('\n', "; ");
            format!(
                "$global:LASTEXITCODE = 0; $ErrorActionPreference = 'Continue'; try {{ (& {{ {one_line} }}) 2>&1 | Out-String -Width 4096 | ForEach-Object {{ if ($_.Trim().Length -gt 0) {{ [Console]::Out.WriteLine($_.TrimEnd()) }} }} }} catch {{ [Console]::Out.WriteLine($_.Exception.Message); $global:LASTEXITCODE = 1 }}; $__rc = if ($LASTEXITCODE) {{ $LASTEXITCODE }} elseif (-not $?) {{ 1 }} else {{ 0 }}; $__cwd = (Get-Location).Path; if (-not $__cwd.StartsWith('{root_str}', [System.StringComparison]::OrdinalIgnoreCase)) {{ Set-Location -LiteralPath '{root_str}'; $__cwd = (Get-Location).Path }}; [Console]::Out.WriteLine(\"{sentinel}:${{__rc}}:${{__cwd}}\"); [Console]::Out.Flush()\n"
            )
        } else {
            format!(
                "( {command} ) 2>&1; __rc=$?\n\
                 __cwd=$(pwd -P)\n\
                 case \"$__cwd\" in '{root_str}'*) ;; *) cd '{root_str}' && __cwd=$(pwd -P) ;; esac\n\
                 printf '%s:%s:%s\\n' '{sentinel}' \"$__rc\" \"$__cwd\"\n"
            )
        };

        self.stdin
            .write_all(wrapped.as_bytes())
            .await
            .map_err(|e| Error::Internal(format!("shell write: {e}")))?;
        self.stdin
            .flush()
            .await
            .map_err(|e| Error::Internal(format!("shell flush: {e}")))?;

        let read_fut = async {
            let mut lines = Vec::new();
            let exit_code;
            let mut new_cwd = self.cwd.clone();
            loop {
                let mut line = String::new();
                let n = self
                    .stdout
                    .read_line(&mut line)
                    .await
                    .map_err(|e| Error::Internal(format!("shell read: {e}")))?;
                if n == 0 {
                    return Err(Error::Internal("persistent shell exited unexpectedly".into()));
                }
                let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
                if let Some(rest) = trimmed.strip_prefix(&format!("{sentinel}:")) {
                    let mut parts = rest.splitn(2, ':');
                    exit_code = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    if let Some(dir) = parts.next() {
                        let cand = PathBuf::from(dir.trim());
                        let canon = strip_win_verbatim(std::fs::canonicalize(&cand).unwrap_or(cand));
                        if canon.starts_with(&self.root) {
                            new_cwd = canon;
                        }
                    }
                    break;
                }
                lines.push(trimmed.to_string());
            }
            Ok::<_, Error>((exit_code, lines.join("\n"), new_cwd))
        };

        match tokio::time::timeout(timeout, read_fut).await {
            Err(_) => {
                let _ = self.child.kill().await;
                Ok(ShellExecOutput {
                    exit_code: -1,
                    stdout: String::new(),
                    stderr: String::new(),
                    cwd: self.cwd.clone(),
                    elapsed_ms: t0.elapsed().as_millis() as u64,
                    timed_out: true,
                })
            }
            Ok(Err(e)) => Err(e),
            Ok(Ok((exit_code, stdout, new_cwd))) => {
                self.cwd = new_cwd.clone();
                Ok(ShellExecOutput {
                    exit_code,
                    stdout,
                    stderr: String::new(),
                    cwd: new_cwd,
                    elapsed_ms: t0.elapsed().as_millis() as u64,
                    timed_out: false,
                })
            }
        }
    }
}

/// Thread-safe pool of stateful shells keyed by `(session_id, workdir)`.
#[derive(Default, Clone)]
pub struct ShellSessionPool {
    workers: Arc<Mutex<HashMap<(String, PathBuf), Arc<Mutex<PersistentWorker>>>>>,
}

impl ShellSessionPool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Execute `command` inside the persistent shell for `(session_id, workdir)`.
    /// Automatically recovers if the previous worker crashed or timed out.
    pub async fn exec(
        &self,
        session_id: &str,
        workdir: &Path,
        command: &str,
        timeout: Duration,
    ) -> Result<ShellExecOutput> {
        let canon = strip_win_verbatim(std::fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf()));
        let key = (session_id.to_string(), canon.clone());

        let worker_arc = {
            let mut map = self.workers.lock().await;
            if let Some(existing) = map.get(&key) {
                existing.clone()
            } else {
                let w = Arc::new(Mutex::new(PersistentWorker::spawn(&canon)?));
                map.insert(key.clone(), w.clone());
                w
            }
        };

        let mut guard = worker_arc.lock().await;
        match guard.run(command, timeout).await {
            Ok(res) => {
                if res.timed_out {
                    // Replace killed worker on next call
                    let mut map = self.workers.lock().await;
                    map.remove(&key);
                }
                Ok(res)
            }
            Err(_) => {
                // Auto-recover crashed worker once
                drop(guard);
                let fresh = Arc::new(Mutex::new(PersistentWorker::spawn(&canon)?));
                {
                    let mut map = self.workers.lock().await;
                    map.insert(key, fresh.clone());
                }
                let mut g2 = fresh.lock().await;
                g2.run(command, timeout).await
            }
        }
    }

    pub async fn reset(&self, session_id: &str) {
        let mut map = self.workers.lock().await;
        map.retain(|(sid, _), _| sid != session_id);
    }
}

fn strip_win_verbatim(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn persistent_shell_preserves_cwd_and_env_and_enforces_root_confinement() {
        let dir = std::env::temp_dir().join(format!("arh_shell_{}", crate::osar_core::new_id("t")));
        let sub = dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();

        let pool = ShellSessionPool::new();
        let timeout = Duration::from_secs(15);

        // 1. Set env var & cd into sub/
        let cmd1 = if cfg!(windows) {
            "$env:ARH_TEST_VAR = 'hello42'; Set-Location sub"
        } else {
            "export ARH_TEST_VAR=hello42; cd sub"
        };
        let r1 = pool.exec("s1", &dir, cmd1, timeout).await.unwrap();
        assert_eq!(r1.exit_code, 0);
        assert!(r1.cwd.ends_with("sub"), "expected cwd in sub, got {:?}", r1.cwd);

        // 2. Subsequent command sees persisted env var and cwd!
        let cmd2 = if cfg!(windows) {
            "Write-Output $env:ARH_TEST_VAR"
        } else {
            "echo $ARH_TEST_VAR"
        };
        let r2 = pool.exec("s1", &dir, cmd2, timeout).await.unwrap();
        assert!(r2.stdout.contains("hello42"), "env did not persist: {}", r2.stdout);
        assert!(r2.cwd.ends_with("sub"));

        // 3. Attempting to escape workspace root snaps back inside root
        let cmd3 = if cfg!(windows) { "Set-Location ..\\.." } else { "cd ../.." };
        let r3 = pool.exec("s1", &dir, cmd3, timeout).await.unwrap();
        let canon = strip_win_verbatim(std::fs::canonicalize(&dir).unwrap());
        assert!(
            r3.cwd.starts_with(&canon),
            "escaped workspace root: {:?} not under {:?}",
            r3.cwd,
            canon
        );

        pool.reset("s1").await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
