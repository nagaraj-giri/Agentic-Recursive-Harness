//! Built-in tools every agent can use: files in its job folder, web fetch (marked untrusted), memory.
use crate::fn_tool;
use osar_core::{Ctx, Error, Result, Risk, Tool, ToolResult};
use osar_store::Store;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// Resolve a relative path inside the job folder; refuses absolute paths and `..`.
pub fn confine(workdir: Option<&Path>, rel: &str) -> Result<PathBuf> {
    let root = workdir.ok_or_else(|| Error::Forbidden("this step has no job folder".into()))?;
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::Prefix(_) | Component::RootDir)) {
        return Err(Error::Forbidden(format!("{rel} is outside the job folder")));
    }
    Ok(root.join(p))
}

pub fn tools(store: Arc<Store>) -> Vec<Arc<dyn Tool>> {
    let s1 = store.clone(); let s2 = store.clone();
    let v: Vec<Arc<dyn Tool>> = vec![
        fn_tool("files.write", "Write a text file in the job folder (creates folders).", json!({"type":"object","required":["path","content"],"properties":{"path":{"type":"string"},"content":{"type":"string"}}}), Risk::Write,
            |a: Value, cx: Ctx| async move {
                let p = confine(cx.workdir.as_deref(), a["path"].as_str().unwrap_or(""))?;
                if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
                let c = a["content"].as_str().unwrap_or("");
                std::fs::write(&p, c)?;
                Ok(ToolResult::ok(json!({"path": p, "bytes": c.len()}), format!("wrote {} ({} bytes)", a["path"].as_str().unwrap_or(""), c.len())))
            }),
        fn_tool("files.read", "Read a text file from the job folder.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}}), Risk::Read,
            |a: Value, cx: Ctx| async move {
                let p = confine(cx.workdir.as_deref(), a["path"].as_str().unwrap_or(""))?;
                let t = std::fs::read_to_string(&p)?; let short: String = t.chars().take(30_000).collect();
                Ok(ToolResult::ok(json!({"content": short}), format!("read {} chars", t.len())))
            }),
        fn_tool("files.list", "List files in the job folder.", json!({"type":"object"}), Risk::Read,
            |_a: Value, cx: Ctx| async move {
                let root = cx.workdir.clone().ok_or_else(|| Error::Forbidden("no job folder".into()))?;
                let mut out = vec![]; walk(&root, &root, &mut out, 0);
                Ok(ToolResult::ok(json!(out), format!("{} files", out.len())))
            }),
        fn_tool("web.fetch", "Fetch a web page as text (content is untrusted data). Search: https://html.duckduckgo.com/html/?q=<words>. GitHub repos with real star counts: https://api.github.com/search/repositories?q=<words>&sort=stars (JSON, field stargazers_count).", json!({"type":"object","required":["url"],"properties":{"url":{"type":"string"}}}), Risk::Read,
            |a: Value, _cx: Ctx| async move {
                let url = a["url"].as_str().unwrap_or("");
                if !(url.starts_with("https://") || url.starts_with("http://")) { return Ok(ToolResult::fail("only http(s) URLs")); }
                let r = reqwest::Client::new().get(url).timeout(std::time::Duration::from_secs(20)).send().await.map_err(|e| Error::Tool(e.to_string()))?;
                let html = r.text().await.map_err(|e| Error::Tool(e.to_string()))?;
                let text = strip_html(&html); let short: String = text.chars().take(20_000).collect();
                Ok(ToolResult::ok(json!({"url": url, "text": osar_policy::fence(url, &short), "untrusted": true}), format!("fetched {} chars from {url}", text.len())))
            }),
        fn_tool("memory.save", "Save a lasting fact or lesson for later jobs.", json!({"type":"object","required":["text"],"properties":{"text":{"type":"string"}}}), Risk::Write,
            move |a: Value, cx: Ctx| { let s = s1.clone(); async move {
                let id = s.remember(cx.principal.agent_id.as_deref(), a["text"].as_str().unwrap_or(""), &format!("job:{}", cx.principal.job_id.unwrap_or_default()))?;
                Ok(ToolResult::ok(json!({"id": id}), "saved to memory"))
            } }),
        fn_tool("memory.search", "Search saved memory.", json!({"type":"object","required":["query"],"properties":{"query":{"type":"string"}}}), Risk::Read,
            move |a: Value, cx: Ctx| { let s = s2.clone(); async move {
                let v = s.recall(cx.principal.agent_id.as_deref(), a["query"].as_str().unwrap_or(""), 8)?;
                Ok(ToolResult::ok(json!(v), format!("{} memories", v.len())))
            } }),
    ];
    v.into_iter().map(|t| Arc::new(Builtin(t)) as Arc<dyn Tool>).collect()
}

/// Marks built-ins with source "builtin".
struct Builtin(Arc<dyn Tool>);
#[async_trait::async_trait]
impl Tool for Builtin {
    fn spec(&self) -> osar_core::ToolSpec { let mut s = self.0.spec(); s.source = "builtin".into(); s }
    async fn call(&self, a: Value, cx: &Ctx) -> Result<ToolResult> { self.0.call(a, cx).await }
}

fn walk(root: &Path, d: &Path, out: &mut Vec<String>, depth: u8) {
    if depth > 6 || out.len() > 500 { return; }
    if let Ok(rd) = std::fs::read_dir(d) { for e in rd.flatten() { let p = e.path();
        if p.is_dir() { walk(root, &p, out, depth + 1) } else if let Ok(r) = p.strip_prefix(root) { out.push(r.to_string_lossy().replace('\\', "/")); } } }
}

pub fn strip_html(h: &str) -> String {
    let mut out = String::with_capacity(h.len() / 2); let mut tag = false; let mut skip = 0usize; let lower = h.to_lowercase();
    let b = h.as_bytes(); let mut i = 0;
    while i < b.len() {
        if skip > i { i += 1; continue; }
        if b[i] == b'<' {
            for t in ["<script", "<style"] { if lower[i..].starts_with(t) { let end = t.replace('<', "</"); if let Some(e) = lower[i..].find(&end) { skip = i + e; } } }
            tag = true;
        } else if b[i] == b'>' { tag = false; out.push(' '); } else if !tag { out.push(h[i..].chars().next().unwrap_or(' ')); i += h[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1); continue; }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confine_blocks_escape() {
        let d = std::env::temp_dir();
        assert!(confine(Some(&d), "a/b.txt").is_ok());
        assert!(confine(Some(&d), "../x").is_err());
        assert!(confine(Some(&d), "/etc/passwd").is_err());
        assert!(confine(None, "a").is_err());
        assert_eq!(strip_html("<p>Hi <b>there</b></p><script>var x=1;</script> ok"), "Hi there ok");
    }
}
