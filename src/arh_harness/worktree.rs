//! # worktree — Isolated Git Worktree Manager for Parallel `/teamwork` Agents
//!
//! Creates dedicated git worktrees under `<repo>/.arh/worktrees/<name>` on branch `arh/<name>`
//! so concurrent agent tabs (`architect`, `builder`, `reviewer`) never clobber each other's
//! files, with safe `diff_stat`, `merge_into_current`, and `cleanup` operations.
//! Gracefully falls back to the shared workdir when the folder is not a git repository.
use crate::arh_harness::snapshot::find_git_bin;
use crate::osar_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeHandle {
    pub name: String,
    pub branch: String,
    pub path: PathBuf,
    pub isolated: bool,
}

fn run_git(git: &Path, dir: &Path, args: &[&str]) -> Result<std::process::Output> {
    let mut c = Command::new(git);
    c.current_dir(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c.output()
        .map_err(|e| Error::Internal(format!("git {:?}: {e}", args)))
}

pub struct WorktreeManager;

impl WorktreeManager {
    /// Create (or reuse) an isolated git worktree at `<repo>/.arh/worktrees/<name>` on branch `arh/<name>`.
    /// Falls back to returning `repo` with `isolated: false` if `repo` is not a git repository.
    pub fn create(repo: &Path, raw_name: &str) -> Result<WorktreeHandle> {
        let name: String = raw_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let name = if name.is_empty() { "worker".into() } else { name };
        let branch = format!("arh/{name}");

        let Some(git) = find_git_bin() else {
            return Ok(WorktreeHandle {
                name,
                branch,
                path: repo.to_path_buf(),
                isolated: false,
            });
        };
        if !repo.join(".git").exists() {
            return Ok(WorktreeHandle {
                name,
                branch,
                path: repo.to_path_buf(),
                isolated: false,
            });
        }

        let base = repo.join(".arh").join("worktrees");
        std::fs::create_dir_all(&base)?;
        let wt_path = base.join(&name);

        if wt_path.exists() {
            return Ok(WorktreeHandle {
                name,
                branch,
                path: wt_path,
                isolated: true,
            });
        }

        let wt_str = wt_path.to_string_lossy().into_owned();
        // Try creating fresh branch; if branch already exists, attach it directly
        let out = run_git(&git, repo, &["worktree", "add", "-b", &branch, &wt_str])?;
        if !out.status.success() {
            let out2 = run_git(&git, repo, &["worktree", "add", &wt_str, &branch])?;
            if !out2.status.success() {
                return Ok(WorktreeHandle {
                    name,
                    branch,
                    path: repo.to_path_buf(),
                    isolated: false,
                });
            }
        }

        Ok(WorktreeHandle {
            name,
            branch,
            path: wt_path,
            isolated: true,
        })
    }

    /// List active ARH worktrees under `<repo>/.arh/worktrees/`.
    pub fn list(repo: &Path) -> Vec<WorktreeHandle> {
        let base = repo.join(".arh").join("worktrees");
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                        out.push(WorktreeHandle {
                            name: name.to_string(),
                            branch: format!("arh/{name}"),
                            path: p,
                            isolated: true,
                        });
                    }
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Show uncommitted + committed diff summary inside a worktree.
    pub fn diff_stat(handle: &WorktreeHandle) -> Result<String> {
        let Some(git) = find_git_bin() else {
            return Ok("git unavailable".into());
        };
        let st = run_git(&git, &handle.path, &["status", "-s"])?;
        let df = run_git(&git, &handle.path, &["diff", "--stat"])?;
        let s1 = String::from_utf8_lossy(&st.stdout).trim().to_string();
        let s2 = String::from_utf8_lossy(&df.stdout).trim().to_string();
        if s1.is_empty() && s2.is_empty() {
            Ok(format!("Worktree `{}` is clean.", handle.name))
        } else {
            Ok(format!("Worktree `{}` ({}):\n{}\n{}", handle.name, handle.branch, s1, s2))
        }
    }

    /// Commit any pending changes in `handle` and merge its branch cleanly into the repo's current branch.
    pub fn merge_into_current(repo: &Path, handle: &WorktreeHandle) -> Result<String> {
        if !handle.isolated {
            return Ok("Worktree shares main directory — no merge needed.".into());
        }
        let git = find_git_bin().ok_or_else(|| Error::Internal("git unavailable".into()))?;
        let st = run_git(&git, &handle.path, &["status", "--porcelain"])?;
        if !String::from_utf8_lossy(&st.stdout).trim().is_empty() {
            let _ = run_git(&git, &handle.path, &["add", "-A"])?;
            let msg = format!("arh teamwork: {}", handle.name);
            let _ = run_git(&git, &handle.path, &["commit", "-m", &msg])?;
        }
        let m = run_git(&git, repo, &["merge", "--no-edit", &handle.branch])?;
        if m.status.success() {
            Ok(format!(
                "Merged `{}` into current branch: {}",
                handle.branch,
                String::from_utf8_lossy(&m.stdout).trim()
            ))
        } else {
            Err(Error::Internal(format!(
                "merge `{}` failed: {}",
                handle.branch,
                String::from_utf8_lossy(&m.stderr).trim()
            )))
        }
    }

    /// Remove an isolated worktree and prune git worktree metadata.
    pub fn cleanup(repo: &Path, handle: &WorktreeHandle) -> Result<()> {
        if !handle.isolated {
            return Ok(());
        }
        if let Some(git) = find_git_bin() {
            let wt_str = handle.path.to_string_lossy().into_owned();
            let _ = run_git(&git, repo, &["worktree", "remove", "--force", &wt_str]);
            let _ = run_git(&git, repo, &["worktree", "prune"]);
            let _ = run_git(&git, repo, &["branch", "-D", &handle.branch]);
        }
        if handle.path.exists() {
            let _ = std::fs::remove_dir_all(&handle.path);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_diffs_merges_and_cleans_up_isolated_git_worktree() {
        let Some(git) = find_git_bin() else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("arh_wt_{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            Command::new(&git).current_dir(&dir).args(args).output().unwrap()
        };
        run(&["init"]);
        run(&["config", "user.email", "arh@local"]);
        run(&["config", "user.name", "ARH"]);
        std::fs::write(dir.join("README.md"), "# Demo\n").unwrap();
        run(&["add", "README.md"]);
        run(&["commit", "-m", "init"]);

        let wt = WorktreeManager::create(&dir, "builder").unwrap();
        assert!(wt.isolated);
        assert!(wt.path.exists());
        assert_eq!(WorktreeManager::list(&dir).len(), 1);

        std::fs::write(wt.path.join("feature.txt"), "built in isolation\n").unwrap();
        let stat = WorktreeManager::diff_stat(&wt).unwrap();
        assert!(stat.contains("feature.txt"), "stat={stat}");

        // Main repo does not see feature.txt until merged!
        assert!(!dir.join("feature.txt").exists());
        let merged = WorktreeManager::merge_into_current(&dir, &wt).unwrap();
        assert!(merged.contains("Merged"), "merged={merged}");
        assert!(dir.join("feature.txt").exists());

        WorktreeManager::cleanup(&dir, &wt).unwrap();
        assert!(!wt.path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
