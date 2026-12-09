//! # diagnostics — Fast Structured Compiler & Syntax Diagnostics for `code.edit`
//!
//! Runs instant in-process checks (JSON, TOML, delimiter balance) plus bounded (4s) external
//! compiler/checker probes (`cargo check --message-format=json`, `tsc --noEmit`, `pyright` /
//! `python -m py_compile`, `go vet`) filtered strictly to the edited file so the LLM gets
//! immediate line/column error feedback without slowing down edits.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticItem {
    pub severity: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub source: String,
}

impl DiagnosticItem {
    pub fn format_compact(&self) -> String {
        if self.line > 0 {
            format!(
                "[{}] L{}:{} ({}): {}",
                self.severity, self.line, self.col, self.source, self.message
            )
        } else {
            format!("[{}] ({}): {}", self.severity, self.source, self.message)
        }
    }
}

/// Format diagnostics as a concise human/LLM summary string (returns `None` when clean).
pub fn format_summary(items: &[DiagnosticItem]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    Some(
        items
            .iter()
            .take(8)
            .map(DiagnosticItem::format_compact)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Run fast in-process + optional bounded external diagnostics for an edited file.
pub async fn check_file_diagnostics(
    workdir: &Path,
    file: &Path,
    content: &str,
) -> Vec<DiagnosticItem> {
    let ext = file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // 1. Instant zero-latency in-process syntax checks
    let mut diags = match ext.as_str() {
        "json" => check_json(content),
        "toml" => check_toml(content),
        _ => vec![],
    };

    // 2. Bounded external compiler/typecheck probes (4s cap; skipped cleanly if binary absent
    //    or if `ARH_FAST_EDIT=1` is set).
    if std::env::var("ARH_FAST_EDIT").as_deref() == Ok("1") {
        return diags;
    }

    let timeout = Duration::from_secs(4);
    let rel = file
        .strip_prefix(workdir)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/");

    match ext.as_str() {
        "rs" if workdir.join("Cargo.toml").is_file() => {
            if let Some(out) = run_bounded(
                workdir,
                "cargo",
                &["check", "--message-format=json", "--quiet"],
                timeout,
            )
            .await
            {
                diags.extend(parse_cargo_json_diagnostics(&out, &rel));
            }
        }
        "ts" | "tsx" if workdir.join("tsconfig.json").is_file() => {
            let bin = if cfg!(windows) { "npx.cmd" } else { "npx" };
            if let Some(out) = run_bounded(
                workdir,
                bin,
                &["--no-install", "tsc", "--noEmit", "--pretty", "false"],
                timeout,
            )
            .await
            {
                diags.extend(parse_tsc_diagnostics(&out, &rel));
            }
        }
        "py" => {
            let fstr = file.to_string_lossy().into_owned();
            if let Some(out) = run_bounded(workdir, "pyright", &["--outputjson", &fstr], timeout).await {
                diags.extend(parse_pyright_json(&out));
            } else if let Some(out) =
                run_bounded(workdir, "python", &["-m", "py_compile", &fstr], timeout).await
            {
                diags.extend(parse_py_compile_diagnostics(&out));
            }
        }
        "go" if workdir.join("go.mod").is_file() => {
            if let Some(out) = run_bounded(workdir, "go", &["vet", "./..."], timeout).await {
                diags.extend(parse_go_vet_diagnostics(&out, &rel));
            }
        }
        _ => {}
    }

    diags.truncate(12);
    diags
}

fn check_json(content: &str) -> Vec<DiagnosticItem> {
    match serde_json::from_str::<Value>(content) {
        Ok(_) => vec![],
        Err(e) => vec![DiagnosticItem {
            severity: "error".into(),
            line: e.line(),
            col: e.column(),
            message: e.to_string(),
            source: "json".into(),
        }],
    }
}

fn check_toml(content: &str) -> Vec<DiagnosticItem> {
    let mut diags = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let code = line.split('#').next().unwrap_or("");
        let open_sq = code.chars().filter(|&c| c == '[').count();
        let close_sq = code.chars().filter(|&c| c == ']').count();
        if open_sq != close_sq && code.trim_start().starts_with('[') {
            diags.push(DiagnosticItem {
                severity: "error".into(),
                line: idx + 1,
                col: 1,
                message: format!("unbalanced brackets: {open_sq} '[' vs {close_sq} ']'"),
                source: "toml".into(),
            });
        }
    }
    diags
}

async fn run_bounded(workdir: &Path, bin: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(args)
        .current_dir(workdir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    let out = tokio::time::timeout(timeout, cmd.output()).await.ok()?.ok()?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.stderr.is_empty() {
        combined.push('\n');
        combined.push_str(&String::from_utf8_lossy(&out.stderr));
    }
    Some(combined)
}

/// Parse `cargo check --message-format=json` lines filtered to `target_rel`.
pub fn parse_cargo_json_diagnostics(output: &str, target_rel: &str) -> Vec<DiagnosticItem> {
    let norm_target = target_rel.replace('\\', "/");
    let mut out = Vec::new();
    for line in output.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v["reason"].as_str() != Some("compiler-message") {
            continue;
        }
        let msg = &v["message"];
        let level = msg["level"].as_str().unwrap_or("warning");
        if level != "error" && level != "warning" {
            continue;
        }
        let text = msg["message"].as_str().unwrap_or("").trim();
        let spans = msg["spans"].as_array();
        if let Some(sp) = spans.and_then(|arr| arr.iter().find(|s| s["is_primary"].as_bool() == Some(true)).or_else(|| arr.first())) {
            let fname = sp["file_name"].as_str().unwrap_or("").replace('\\', "/");
            if !fname.is_empty() && !fname.ends_with(&norm_target) && !norm_target.ends_with(&fname) {
                continue;
            }
            out.push(DiagnosticItem {
                severity: level.to_string(),
                line: sp["line_start"].as_u64().unwrap_or(0) as usize,
                col: sp["column_start"].as_u64().unwrap_or(0) as usize,
                message: text.to_string(),
                source: "rustc".into(),
            });
        }
    }
    out
}

/// Parse `tsc --noEmit --pretty false` output (`path(line,col): error TSxxxx: msg`).
pub fn parse_tsc_diagnostics(output: &str, target_rel: &str) -> Vec<DiagnosticItem> {
    let norm_target = target_rel.replace('\\', "/");
    let mut out = Vec::new();
    for raw in output.lines() {
        let l = raw.trim();
        let Some((lhs, rest)) = l.split_once("): ") else {
            continue;
        };
        let Some((file_part, coords)) = lhs.rsplit_once('(') else {
            continue;
        };
        let fname = file_part.replace('\\', "/");
        if !fname.ends_with(&norm_target) && !norm_target.ends_with(&fname) {
            continue;
        }
        let mut cparts = coords.split(',');
        let line = cparts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let col = cparts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let severity = if rest.starts_with("error") { "error" } else { "warning" };
        out.push(DiagnosticItem {
            severity: severity.into(),
            line,
            col,
            message: rest.to_string(),
            source: "tsc".into(),
        });
    }
    out
}

pub fn parse_pyright_json(output: &str) -> Vec<DiagnosticItem> {
    let Ok(v) = serde_json::from_str::<Value>(output) else {
        return vec![];
    };
    v["generalDiagnostics"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|d| DiagnosticItem {
                    severity: d["severity"].as_str().unwrap_or("error").to_string(),
                    line: d["range"]["start"]["line"].as_u64().unwrap_or(0) as usize + 1,
                    col: d["range"]["start"]["character"].as_u64().unwrap_or(0) as usize + 1,
                    message: d["message"].as_str().unwrap_or("").to_string(),
                    source: "pyright".into(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_py_compile_diagnostics(output: &str) -> Vec<DiagnosticItem> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return vec![];
    }
    vec![DiagnosticItem {
        severity: "error".into(),
        line: 0,
        col: 0,
        message: trimmed.lines().last().unwrap_or(trimmed).to_string(),
        source: "py_compile".into(),
    }]
}

fn parse_go_vet_diagnostics(output: &str, target_rel: &str) -> Vec<DiagnosticItem> {
    let norm_target = target_rel.replace('\\', "/");
    let mut out = Vec::new();
    for raw in output.lines() {
        let parts: Vec<&str> = raw.splitn(4, ':').collect();
        if parts.len() == 4 {
            let fname = parts[0].trim().replace('\\', "/");
            if !fname.ends_with(&norm_target) && !norm_target.ends_with(&fname) {
                continue;
            }
            if let Ok(line) = parts[1].trim().parse::<usize>() {
                let col = parts[2].trim().parse::<usize>().unwrap_or(0);
                out.push(DiagnosticItem {
                    severity: "error".into(),
                    line,
                    col,
                    message: parts[3].trim().to_string(),
                    source: "go-vet".into(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_json_and_toml_diagnostics() {
        let j = check_json("{\"a\": 1, }");
        assert_eq!(j.len(), 1);
        assert_eq!(j[0].source, "json");

        let t = check_toml("[package\nname = \"x\"");
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].line, 1);
        assert_eq!(t[0].source, "toml");
    }

    #[test]
    fn parses_rustc_json_and_tsc_diagnostics_filtered_to_target_file() {
        let cargo_out = r#"{"reason":"compiler-message","message":{"level":"error","message":"expected `;`","spans":[{"file_name":"src/main.rs","line_start":12,"column_start":18,"is_primary":true}]}}
{"reason":"compiler-message","message":{"level":"error","message":"other file","spans":[{"file_name":"src/other.rs","line_start":3,"column_start":1,"is_primary":true}]}}"#;
        let rust = parse_cargo_json_diagnostics(cargo_out, "src/main.rs");
        assert_eq!(rust.len(), 1);
        assert_eq!(rust[0].line, 12);
        assert_eq!(rust[0].col, 18);
        assert_eq!(rust[0].source, "rustc");

        let tsc_out = "src/App.tsx(24,7): error TS2322: Type 'number' is not assignable to type 'string'.\nsrc/Other.tsx(2,1): error TS1005: ';' expected.";
        let ts = parse_tsc_diagnostics(tsc_out, "src/App.tsx");
        assert_eq!(ts.len(), 1);
        assert_eq!(ts[0].line, 24);
        assert_eq!(ts[0].col, 7);
        assert_eq!(ts[0].source, "tsc");
    }
}
