//! Built-in tools every agent can use: files in its job folder, web fetch (marked untrusted), memory.
use crate::osar_tools::fn_tool;
use crate::osar_core::{Ctx, Error, Result, Risk, Tool, ToolResult};
use crate::osar_store::Store;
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
        fn_tool("files.read", "Read a text file from the job folder (supports optional offset & limit chars for inspecting large/offloaded outputs).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"offset":{"type":"integer"},"limit":{"type":"integer"}}}), Risk::Read,
            |a: Value, cx: Ctx| async move {
                let p = confine(cx.workdir.as_deref(), a["path"].as_str().unwrap_or(""))?;
                let t = std::fs::read_to_string(&p)?;
                let offset = a["offset"].as_u64().unwrap_or(0) as usize;
                let limit = a["limit"].as_u64().unwrap_or(30_000).min(60_000) as usize;
                let short: String = t.chars().skip(offset).take(limit).collect();
                Ok(ToolResult::ok(json!({"content": short, "total_chars": t.chars().count(), "offset": offset}), format!("read {} of {} chars", short.chars().count(), t.chars().count())))
            }),
        fn_tool("files.read_binary", "Read an image or PDF file from the job folder as base64 for visual inspection.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}}), Risk::Read,
            |a: Value, cx: Ctx| async move {
                let rel = a["path"].as_str().unwrap_or("");
                let p = confine(cx.workdir.as_deref(), rel)?;
                let bytes = std::fs::read(&p)?;
                if bytes.len() > 10 * 1024 * 1024 { return Ok(ToolResult::fail("file exceeds 10MB limit")); }
                let media_type = match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                    "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", "gif" => "image/gif", "pdf" => "application/pdf", _ => "application/octet-stream",
                };
                let b64 = b64_encode(&bytes);
                Ok(ToolResult::ok(json!({"path": rel, "media_type": media_type, "bytes": bytes.len(), "data": b64}), format!("read {} ({} bytes, {media_type})", rel, bytes.len())))
            }),
        fn_tool("files.list", "List files in the job folder.", json!({"type":"object"}), Risk::Read,
            |_a: Value, cx: Ctx| async move {
                let root = cx.workdir.clone().ok_or_else(|| Error::Forbidden("no job folder".into()))?;
                let mut out = vec![]; walk(&root, &root, &mut out, 0);
                Ok(ToolResult::ok(json!(out), format!("{} files", out.len())))
            }),
        fn_tool("web.fetch", "Fetch a web page as text (content is untrusted data). Search: https://html.duckduckgo.com/html/?q=<words>. GitHub repos with real star counts: https://api.github.com/search/repositories?q=<words>&sort=stars (JSON, field stargazers_count).", json!({"type":"object","required":["url"],"properties":{"url":{"type":"string"}}}), Risk::Read,
            |a: Value, _cx: Ctx| async move {
                let mut current = a["url"].as_str().unwrap_or("").trim().to_string();
                let client = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(std::time::Duration::from_secs(20))
                    .build()
                    .map_err(|e| Error::Tool(e.to_string()))?;
                let mut resp = None;
                for _hop in 0..=5 {
                    if let Err(why) = crate::osar_policy::url_safe(&current).await {
                        return Ok(ToolResult::fail(format!("blocked URL: {why}")));
                    }
                    let r = client.get(&current).send().await.map_err(|e| Error::Tool(e.to_string()))?;
                    if r.status().is_redirection() {
                        if let Some(loc) = r.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                            current = resolve_redirect(&current, loc)?;
                            continue;
                        }
                    }
                    resp = Some(r);
                    break;
                }
                let Some(r) = resp else { return Ok(ToolResult::fail("too many redirects")); };
                let html = r.text().await.map_err(|e| Error::Tool(e.to_string()))?;
                let text = strip_html(&html); let short: String = text.chars().take(20_000).collect();
                Ok(ToolResult::ok(json!({"url": current, "text": crate::osar_policy::fence(&current, &short), "untrusted": true}), format!("fetched {} chars from {current}", text.len())))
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
    fn spec(&self) -> crate::osar_core::ToolSpec { let mut s = self.0.spec(); s.source = "builtin".into(); s }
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

pub fn b64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn b64url_encode(input: &[u8]) -> String {
    b64_encode(input).replace('+', "-").replace('/', "_").trim_end_matches('=').to_string()
}

fn resolve_redirect(base: &str, location: &str) -> Result<String> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(loc.to_string());
    }
    let scheme_end = base.find("://").ok_or_else(|| Error::Tool("invalid base URL".into()))?;
    let scheme = &base[..scheme_end];
    let after = &base[scheme_end + 3..];
    let origin = after.split(['/', '?', '#']).next().unwrap_or("");
    if loc.starts_with("//") {
        Ok(format!("{scheme}:{loc}"))
    } else if loc.starts_with('/') {
        Ok(format!("{scheme}://{origin}{loc}"))
    } else {
        Ok(format!("{scheme}://{origin}/{loc}"))
    }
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

    #[tokio::test]
    async fn web_fetch_blocks_ssrf() {
        let store = Arc::new(Store::memory().unwrap());
        let fetch = tools(store).into_iter().find(|t| t.spec().name == "web.fetch").unwrap();
        let res = fetch.call(json!({"url": "http://127.0.0.1:7400/v1/health"}), &Ctx::default()).await.unwrap();
        assert!(!res.ok, "loopback fetch must fail");
        assert!(res.summary.contains("blocked"), "{res:?}");
    }
}
