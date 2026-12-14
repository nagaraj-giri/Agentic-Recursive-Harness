//! Per-tool permission rules and tool hooks (Claude Code-style), read from
//! `<workspace>/.arh/settings.json` and the global `<ARH_HOME or data dir>/arh/settings.json`.
//!
//! ```json
//! {
//!   "permissions": {
//!     "allow": ["shell.exec(cargo test*)", "code.*"],
//!     "ask":   ["shell.exec(git push*)", "files.write(*.env)"],
//!     "deny":  ["web.fetch(*internal.corp*)"]
//!   },
//!   "hooks": {
//!     "pre_tool":  [{"match": "shell.exec", "command": "python .arh/check_cmd.py"}],
//!     "post_tool": [{"match": "code.edit|files.write", "command": "cargo fmt"}]
//!   }
//! }
//! ```
//! Rule syntax: `tool` or `tool(arg-glob)`; `*` matches anything. The glob is matched against the
//! tool's main argument (`command`, `path`, `url`, `query`). Precedence: deny > ask > allow >
//! built-in risky-command list (ask) > normal policy.
//!
//! Hooks run with the tool name in `ARH_TOOL_NAME` and its JSON arguments in `ARH_TOOL_ARGS`
//! (and on stdin). A pre-hook that exits with code 2 blocks the call and its stderr is shown to the
//! model; any other failure is only a warning. Post-hook output is appended to the tool result.
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rules {
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub ask: Vec<String>,
    #[serde(default)]
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Hook {
    /// Tool names separated by `|`, each may end with `*` (e.g. `code.*|files.write`). Empty = all.
    #[serde(default, rename = "match")]
    pub matcher: String,
    pub command: String,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Hooks {
    #[serde(default)]
    pub pre_tool: Vec<Hook>,
    #[serde(default)]
    pub post_tool: Vec<Hook>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub permissions: Rules,
    #[serde(default)]
    pub hooks: Hooks,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// No rule matched: normal policy applies.
    Default,
    Allow,
    Ask(String),
    Deny(String),
}

/// Shell commands that need a human yes unless an `allow` rule covers them.
const RISKY_COMMANDS: &[&str] = &[
    "rm -rf", "rm -fr", "rm -r /", "rmdir /s", "del /s", "del /q /s", "remove-item -recurse", "remove-item -r ",
    "git push --force", "git push -f", "git push origin --force", "git reset --hard", "git clean -fd", "git clean -xdf",
    "git checkout -- .", "git branch -d", "drop table", "drop database", "truncate table", "mkfs", "format c:",
    "shutdown", "reboot", "dd if=", ":(){", "chmod -r 777", "chown -r",
    "npm publish", "cargo publish", "docker system prune", "kubectl delete",
];

/// `curl ... | sh` style: piping downloaded text into a shell.
fn pipes_into_shell(c: &str) -> bool {
    ["| sh", "| bash", "|sh", "|bash", "| iex", "|iex"].iter().any(|p| c.ends_with(p) || c.contains(&format!("{p} ")))
}

fn global_settings_path() -> Option<PathBuf> {
    if let Ok(h) = std::env::var("ARH_HOME") {
        if !h.trim().is_empty() {
            return Some(PathBuf::from(h).join("settings.json"));
        }
    }
    dirs::data_local_dir().map(|d| d.join("arh").join("settings.json"))
}

fn read(path: &Path) -> Option<Settings> {
    let raw = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<Settings>(&raw) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("arh: ignoring {} ({e})", path.display());
            None
        }
    }
}

impl Settings {
    /// Global settings first, then the workspace's (workspace rules and hooks are added on top).
    pub fn load(workdir: Option<&Path>) -> Self {
        let mut s = global_settings_path().and_then(|p| read(&p)).unwrap_or_default();
        if let Some(w) = workdir.and_then(|w| read(&w.join(".arh").join("settings.json"))) {
            s.permissions.allow.extend(w.permissions.allow);
            s.permissions.ask.extend(w.permissions.ask);
            s.permissions.deny.extend(w.permissions.deny);
            s.hooks.pre_tool.extend(w.hooks.pre_tool);
            s.hooks.post_tool.extend(w.hooks.post_tool);
        }
        s
    }

    pub fn is_empty(&self) -> bool {
        self.permissions.allow.is_empty()
            && self.permissions.ask.is_empty()
            && self.permissions.deny.is_empty()
            && self.hooks.pre_tool.is_empty()
            && self.hooks.post_tool.is_empty()
    }

    /// Decide a tool call against the rules.
    pub fn check(&self, tool: &str, args: &Value) -> Verdict {
        let arg = main_arg(tool, args);
        let hit = |rules: &[String]| rules.iter().find(|r| rule_matches(r, tool, &arg)).cloned();
        if let Some(r) = hit(&self.permissions.deny) {
            return Verdict::Deny(format!("blocked by rule `{r}`"));
        }
        if let Some(r) = hit(&self.permissions.ask) {
            return Verdict::Ask(format!("rule `{r}` asks for approval"));
        }
        if hit(&self.permissions.allow).is_some() {
            return Verdict::Allow;
        }
        if tool == "shell.exec" {
            let c = normalize_cmd(&arg);
            if let Some(r) = RISKY_COMMANDS.iter().find(|r| c.contains(*r)) {
                return Verdict::Ask(format!("risky command (`{r}`)"));
            }
            if pipes_into_shell(&c) {
                return Verdict::Ask("pipes downloaded text into a shell".into());
            }
        }
        Verdict::Default
    }

    pub fn pre_hooks(&self, tool: &str) -> Vec<&Hook> {
        self.hooks.pre_tool.iter().filter(|h| hook_matches(&h.matcher, tool)).collect()
    }

    pub fn post_hooks(&self, tool: &str) -> Vec<&Hook> {
        self.hooks.post_tool.iter().filter(|h| hook_matches(&h.matcher, tool)).collect()
    }
}

fn normalize_cmd(c: &str) -> String {
    c.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The argument a rule's `(glob)` is matched against.
pub fn main_arg(tool: &str, args: &Value) -> String {
    let keys: &[&str] = match tool {
        "shell.exec" | "code.run" => &["command", "cmd"],
        "web.fetch" => &["url"],
        "web.search" | "code.search" => &["query", "pattern"],
        _ => &["path", "file", "url", "command", "query"],
    };
    // Other tools (MCP, plugins): match against the whole argument object.
    keys.iter().find_map(|k| args[*k].as_str()).map(String::from).unwrap_or_else(|| args.to_string())
}

/// `*` wildcard match, case-insensitive.
pub fn wildcard(pat: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pat.to_lowercase().chars().collect(), text.to_lowercase().chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && p[pi] != '*' && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn rule_matches(rule: &str, tool: &str, arg: &str) -> bool {
    let rule = rule.trim();
    let (name, glob) = match rule.find('(') {
        Some(i) if rule.ends_with(')') => (&rule[..i], Some(&rule[i + 1..rule.len() - 1])),
        _ => (rule, None),
    };
    wildcard(name.trim(), tool) && glob.is_none_or(|g| wildcard(g.trim(), arg.trim()))
}

fn hook_matches(matcher: &str, tool: &str) -> bool {
    matcher.trim().is_empty() || matcher.split('|').any(|m| wildcard(m.trim(), tool))
}

/// Result of running one hook.
pub struct HookRun {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Run a hook command in the shell, with the tool call on stdin and in env vars.
pub async fn run_hook(h: &Hook, tool: &str, args: &Value, workdir: Option<&Path>) -> HookRun {
    use tokio::io::AsyncWriteExt;
    let mut cmd = if cfg!(windows) {
        let mut c = tokio::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", &h.command]);
        c
    } else {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", &h.command]);
        c
    };
    if let Some(w) = workdir {
        cmd.current_dir(w);
    }
    let payload = serde_json::json!({"tool": tool, "args": args}).to_string();
    cmd.env("ARH_TOOL_NAME", tool)
        .env("ARH_TOOL_ARGS", args.to_string())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let Ok(mut child) = cmd.spawn() else {
        return HookRun { code: None, stdout: String::new(), stderr: format!("could not start hook `{}`", h.command) };
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(payload.as_bytes()).await;
    }
    let limit = Duration::from_secs(h.timeout_secs.unwrap_or(60).clamp(1, 600));
    match tokio::time::timeout(limit, child.wait_with_output()).await {
        Ok(Ok(o)) => HookRun {
            code: o.status.code(),
            stdout: String::from_utf8_lossy(&o.stdout).chars().take(4_000).collect(),
            stderr: String::from_utf8_lossy(&o.stderr).chars().take(4_000).collect(),
        },
        Ok(Err(e)) => HookRun { code: None, stdout: String::new(), stderr: e.to_string() },
        Err(_) => HookRun { code: None, stdout: String::new(), stderr: format!("hook `{}` timed out", h.command) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(raw: &str) -> Settings {
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn wildcard_matches() {
        assert!(wildcard("git push*", "git push origin main"));
        assert!(wildcard("*.env", "config/.env"));
        assert!(wildcard("code.*", "code.edit"));
        assert!(!wildcard("code.*", "files.write"));
        assert!(wildcard("*", ""));
    }

    #[test]
    fn precedence_deny_ask_allow_then_risky_default() {
        let st = s(r#"{"permissions": {
            "allow": ["shell.exec(cargo *)", "shell.exec(git push --force origin feature*)"],
            "ask":   ["files.write(*.env)"],
            "deny":  ["shell.exec(cargo publish*)"]}}"#);
        assert_eq!(st.check("shell.exec", &json!({"command": "cargo test"})), Verdict::Allow);
        assert!(matches!(st.check("shell.exec", &json!({"command": "cargo publish --dry-run"})), Verdict::Deny(_)));
        assert!(matches!(st.check("files.write", &json!({"path": "app/.env"})), Verdict::Ask(_)));
        assert_eq!(st.check("files.write", &json!({"path": "src/main.rs"})), Verdict::Default);
        // Built-in risky list asks, unless an allow rule covers the exact command.
        assert!(matches!(st.check("shell.exec", &json!({"command": "rm  -rf build"})), Verdict::Ask(_)));
        assert!(matches!(st.check("shell.exec", &json!({"command": "git push --force origin main"})), Verdict::Ask(_)));
        assert_eq!(st.check("shell.exec", &json!({"command": "git push --force origin feature-x"})), Verdict::Allow);
        assert_eq!(Settings::default().check("shell.exec", &json!({"command": "ls -la"})), Verdict::Default);
    }

    #[test]
    fn hooks_filter_by_tool() {
        let st = s(r#"{"hooks": {"post_tool": [{"match": "code.edit|files.write", "command": "echo ok"}], "pre_tool": [{"command": "echo all"}]}}"#);
        assert_eq!(st.post_hooks("code.edit").len(), 1);
        assert_eq!(st.post_hooks("shell.exec").len(), 0);
        assert_eq!(st.pre_hooks("anything").len(), 1);
    }

    #[tokio::test]
    async fn hook_runs_with_tool_env_and_exit_code() {
        let cmd = if cfg!(windows) { "Write-Output $env:ARH_TOOL_NAME; exit 2" } else { "echo $ARH_TOOL_NAME; exit 2" };
        let h = Hook { matcher: String::new(), command: cmd.into(), timeout_secs: Some(30) };
        let r = run_hook(&h, "shell.exec", &json!({"command": "x"}), None).await;
        assert_eq!(r.code, Some(2));
        assert!(r.stdout.contains("shell.exec"), "{}", r.stdout);
    }
}
