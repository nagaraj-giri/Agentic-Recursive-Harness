//! # snapshot — Shadow-Git & Fallback Workspace Snapshots for File-Level `/undo` and `/redo`
//!
//! Captures exact working-tree state before each agent turn:
//! - Inside a Git repository: uses a temporary `GIT_INDEX_FILE` under `.arh/snapshots/`
//!   (`git add -A` + `git write-tree`) so the user's real `.git/index`, staged changes, and
//!   commit history are **never touched or polluted**.
//! - Outside Git: stores lightweight bounded copies of text files under `.arh/snapshots/<id>/`
//!   (skipping `target/`, `node_modules/`, `.git/`, `.arh/`).
use crate::osar_core::{Error, Result};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".arh",
    ".arh_outputs",
    "target",
    "node_modules",
    "dist",
    "build",
    ".venv",
    "__pycache__",
];
const MAX_FALLBACK_FILE_BYTES: u64 = 512 * 1024;
const MAX_FALLBACK_FILES: usize = 400;

/// Locate `git`: `ARH_GIT` env override, then `PATH`, then common Windows install locations.
pub fn find_git_bin() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ARH_GIT").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Ok(out) = Command::new("git").arg("--version").output() {
        if out.status.success() {
            return Some(PathBuf::from("git"));
        }
    }
    #[cfg(windows)]
    {
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Git\cmd\git.exe"),
        ];
        // Per-user Git for Windows install.
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join(r"Programs\Git\cmd\git.exe"));
        }
        for p in candidates {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub enum SnapshotKind {
    /// Git tree object hash captured via shadow `GIT_INDEX_FILE`.
    GitTree {
        tree_oid: String,
        tracked_files: HashSet<String>,
    },
    /// Non-git lightweight file snapshot map (relative path -> raw bytes).
    FileCopy { files: HashMap<String, Vec<u8>> },
}

#[derive(Debug, Clone)]
pub struct WorkspaceSnapshot {
    pub id: String,
    pub captured_at_ms: i64,
    pub kind: SnapshotKind,
}

impl WorkspaceSnapshot {
    /// Capture the current workspace state without touching the user's real git index.
    pub fn capture(workdir: &Path) -> Result<Self> {
        let id = crate::osar_core::new_id("snap");
        let captured_at_ms = crate::osar_core::now_ms();

        if workdir.join(".git").exists() {
            if let Some(git) = find_git_bin() {
                if let Ok(kind) = capture_git_shadow(&git, workdir, &id) {
                    return Ok(Self {
                        id,
                        captured_at_ms,
                        kind,
                    });
                }
            }
        }

        let files = capture_file_copy(workdir);
        Ok(Self {
            id,
            captured_at_ms,
            kind: SnapshotKind::FileCopy { files },
        })
    }

    /// Restore the workspace back to this snapshot. Returns the count of files touched/restored.
    pub fn restore(&self, workdir: &Path) -> Result<usize> {
        match &self.kind {
            SnapshotKind::GitTree {
                tree_oid,
                tracked_files,
            } => {
                let git = find_git_bin()
                    .ok_or_else(|| Error::Internal("git binary unavailable for snapshot restore".into()))?;
                restore_git_shadow(&git, workdir, tree_oid, tracked_files)
            }
            SnapshotKind::FileCopy { files } => restore_file_copy(workdir, files),
        }
    }
}

fn git_cmd(git: &Path, workdir: &Path, shadow_index: &Path) -> Command {
    let mut c = Command::new(git);
    c.current_dir(workdir).env("GIT_INDEX_FILE", shadow_index);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    c
}

fn capture_git_shadow(git: &Path, workdir: &Path, snap_id: &str) -> Result<SnapshotKind> {
    let snap_dir = workdir.join(".arh").join("snapshots");
    std::fs::create_dir_all(&snap_dir)?;
    let shadow_idx = snap_dir.join(format!("{snap_id}.idx"));

    // Seed from existing .git/index if present so git handles line endings & modes identically.
    let real_idx = workdir.join(".git").join("index");
    if real_idx.is_file() {
        let _ = std::fs::copy(&real_idx, &shadow_idx);
    }

    let add = git_cmd(git, workdir, &shadow_idx)
        .args(["add", "-A", "--", ".", ":!.arh"])
        .output()
        .map_err(|e| Error::Internal(format!("git shadow add: {e}")))?;
    if !add.status.success() {
        let _ = std::fs::remove_file(&shadow_idx);
        return Err(Error::Internal(format!(
            "git add failed: {}",
            String::from_utf8_lossy(&add.stderr)
        )));
    }

    let wt = git_cmd(git, workdir, &shadow_idx)
        .arg("write-tree")
        .output()
        .map_err(|e| Error::Internal(format!("git write-tree: {e}")))?;
    if !wt.status.success() {
        let _ = std::fs::remove_file(&shadow_idx);
        return Err(Error::Internal(format!(
            "git write-tree failed: {}",
            String::from_utf8_lossy(&wt.stderr)
        )));
    }
    let tree_oid = String::from_utf8_lossy(&wt.stdout).trim().to_string();

    let ls = git_cmd(git, workdir, &shadow_idx)
        .args(["ls-files"])
        .output()
        .map_err(|e| Error::Internal(format!("git ls-files: {e}")))?;
    let tracked_files: HashSet<String> = String::from_utf8_lossy(&ls.stdout)
        .lines()
        .map(|l| l.trim().replace('\\', "/"))
        .filter(|l| !l.is_empty())
        .collect();

    let _ = std::fs::remove_file(&shadow_idx);
    Ok(SnapshotKind::GitTree {
        tree_oid,
        tracked_files,
    })
}

fn restore_git_shadow(
    git: &Path,
    workdir: &Path,
    tree_oid: &str,
    snap_files: &HashSet<String>,
) -> Result<usize> {
    let snap_dir = workdir.join(".arh").join("snapshots");
    std::fs::create_dir_all(&snap_dir)?;
    let shadow_idx = snap_dir.join(format!("restore_{}.idx", crate::osar_core::new_id("r")));

    // Discover current non-ignored files to delete any newly created files since snapshot.
    let mut current_files = Vec::new();
    collect_files(workdir, workdir, &mut current_files, 10_000);
    let mut touched = 0usize;
    for rel in &current_files {
        if !snap_files.contains(rel) {
            let abs = workdir.join(rel);
            if abs.is_file() && std::fs::remove_file(&abs).is_ok() {
                touched += 1;
            }
        }
    }

    let rt = git_cmd(git, workdir, &shadow_idx)
        .args(["read-tree", tree_oid])
        .output()
        .map_err(|e| Error::Internal(format!("git read-tree: {e}")))?;
    if !rt.status.success() {
        let _ = std::fs::remove_file(&shadow_idx);
        return Err(Error::Internal(format!(
            "git read-tree failed: {}",
            String::from_utf8_lossy(&rt.stderr)
        )));
    }

    let co = git_cmd(git, workdir, &shadow_idx)
        .args(["checkout-index", "-a", "-f"])
        .output()
        .map_err(|e| Error::Internal(format!("git checkout-index: {e}")))?;
    let _ = std::fs::remove_file(&shadow_idx);
    if !co.status.success() {
        return Err(Error::Internal(format!(
            "git checkout-index failed: {}",
            String::from_utf8_lossy(&co.stderr)
        )));
    }
    Ok(touched + snap_files.len())
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>, max_files: usize) {
    if out.len() >= max_files {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if out.len() >= max_files {
            break;
        }
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if SKIP_DIRS.contains(&name) {
                continue;
            }
            collect_files(root, &p, out, max_files);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn capture_file_copy(workdir: &Path) -> HashMap<String, Vec<u8>> {
    let mut rels = Vec::new();
    collect_files(workdir, workdir, &mut rels, MAX_FALLBACK_FILES);
    let mut map = HashMap::new();
    for rel in rels {
        let p = workdir.join(&rel);
        if let Ok(meta) = std::fs::metadata(&p) {
            if meta.len() <= MAX_FALLBACK_FILE_BYTES {
                if let Ok(bytes) = std::fs::read(&p) {
                    map.insert(rel, bytes);
                }
            }
        }
    }
    map
}

fn restore_file_copy(workdir: &Path, files: &HashMap<String, Vec<u8>>) -> Result<usize> {
    let mut touched = 0usize;
    let mut current = Vec::new();
    collect_files(workdir, workdir, &mut current, MAX_FALLBACK_FILES * 2);
    for rel in current {
        if !files.contains_key(&rel) {
            if std::fs::remove_file(workdir.join(&rel)).is_ok() {
                touched += 1;
            }
        }
    }
    for (rel, bytes) in files {
        let target = workdir.join(rel);
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let unchanged = std::fs::read(&target).ok().as_deref() == Some(bytes.as_slice());
        if !unchanged {
            std::fs::write(&target, bytes)?;
            touched += 1;
        }
    }
    Ok(touched)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_git_file_copy_snapshot_restores_edits_and_deletes_new_files() {
        let dir = std::env::temp_dir().join(format!("arh_snap_nogit_{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app.txt"), "v1\n").unwrap();

        let snap = WorkspaceSnapshot::capture(&dir).unwrap();
        assert!(matches!(snap.kind, SnapshotKind::FileCopy { .. }));

        std::fs::write(dir.join("app.txt"), "v2 broken\n").unwrap();
        std::fs::write(dir.join("extra.txt"), "unwanted\n").unwrap();

        let n = snap.restore(&dir).unwrap();
        assert!(n >= 2);
        assert_eq!(std::fs::read_to_string(dir.join("app.txt")).unwrap(), "v1\n");
        assert!(!dir.join("extra.txt").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_shadow_snapshot_reverts_working_tree_without_polluting_real_index() {
        let Some(git) = find_git_bin() else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("arh_snap_git_{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            Command::new(&git).current_dir(&dir).args(args).output().unwrap()
        };
        run(&["init"]);
        run(&["config", "core.autocrlf", "false"]);
        run(&["config", "user.email", "arh@local"]);
        run(&["config", "user.name", "ARH"]);
        std::fs::write(dir.join("main.rs"), "fn main() { println!(\"v1\"); }\n").unwrap();
        run(&["add", "main.rs"]);
        run(&["commit", "-m", "init"]);

        let snap = WorkspaceSnapshot::capture(&dir).unwrap();
        assert!(matches!(snap.kind, SnapshotKind::GitTree { .. }));

        // Mutate tracked file and add a new untracked file
        std::fs::write(dir.join("main.rs"), "fn main() { BROKEN }\n").unwrap();
        std::fs::write(dir.join("scratch.rs"), "// temporary\n").unwrap();

        snap.restore(&dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("main.rs"))
                .unwrap()
                .replace("\r\n", "\n"),
            "fn main() { println!(\"v1\"); }\n"
        );
        assert!(!dir.join("scratch.rs").exists());

        // Real git status should stay clean (excluding .arh/)
        let st = run(&["status", "--porcelain", "--", ".", ":!.arh"]);
        assert!(
            String::from_utf8_lossy(&st.stdout).trim().is_empty(),
            "real git status polluted: {}",
            String::from_utf8_lossy(&st.stdout)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
