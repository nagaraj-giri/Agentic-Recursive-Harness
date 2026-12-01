//! # osar-memory
//! [`Memory`] is what agents remember between jobs. `Local` = SQLite full-text (zero setup).
//! `Cognee` = a local Cognee server (knowledge graph). Both are plug-ins behind one trait.
use async_trait::async_trait;
use osar_core::{Ctx, Error, Result};
use osar_store::Store;
use serde_json::json;
use std::sync::Arc;

#[async_trait]
pub trait Memory: Send + Sync {
    fn name(&self) -> &str;
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()>;
    async fn recall(&self, query: &str, cx: &Ctx) -> Result<Vec<String>>;
}

pub struct Local(pub Arc<Store>);
#[async_trait]
impl Memory for Local {
    fn name(&self) -> &str { "local" }
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()> { self.0.remember(cx.principal.agent_id.as_deref(), text, &format!("job:{}", cx.principal.job_id.clone().unwrap_or_default())).map(|_| ()) }
    async fn recall(&self, q: &str, cx: &Ctx) -> Result<Vec<String>> {
        Ok(self.0.recall(cx.principal.agent_id.as_deref(), q, 6)?.into_iter().filter_map(|v| v["text"].as_str().map(String::from)).collect())
    }
}

/// Cognee 1.x HTTP API (`/api/v1/remember`, `/api/v1/recall`).
pub struct Cognee { pub base: String, pub api_key: String, pub dataset: String, http: reqwest::Client }
impl Cognee {
    pub fn new(base: &str, api_key: &str, dataset: &str) -> Self { Self { base: base.trim_end_matches('/').into(), api_key: api_key.into(), dataset: dataset.into(), http: reqwest::Client::new() } }
    pub async fn online(&self) -> bool {
        self.http.get(format!("{}/health", self.base)).timeout(std::time::Duration::from_secs(3)).send().await.map(|r| r.status().is_success()).unwrap_or(false)
    }
}
#[async_trait]
impl Memory for Cognee {
    fn name(&self) -> &str { "cognee" }
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()> {
        let node = cx.principal.agent_id.clone().unwrap_or_else(|| "osar".into());
        let part = reqwest::multipart::Part::bytes(text.as_bytes().to_vec()).file_name(format!("{node}-{}.txt", osar_core::new_id("m"))).mime_str("text/plain; charset=utf-8").map_err(|e| Error::Internal(e.to_string()))?;
        let form = reqwest::multipart::Form::new().text("datasetName", self.dataset.clone()).text("node_set", node).text("run_in_background", "true").part("data", part);
        let r = self.http.post(format!("{}/api/v1/remember", self.base)).header("X-Api-Key", &self.api_key).multipart(form).timeout(std::time::Duration::from_secs(60)).send().await
            .map_err(|e| Error::Internal(format!("Cognee unreachable: {e}")))?;
        if r.status().is_success() || r.status().as_u16() == 409 { Ok(()) } else { Err(Error::Internal(format!("Cognee HTTP {}", r.status()))) }
    }
    async fn recall(&self, q: &str, _cx: &Ctx) -> Result<Vec<String>> {
        for body in [json!({"query": q, "top_k": 6, "datasets": [self.dataset]}), json!({"query": q, "top_k": 6})] {
            let r = self.http.post(format!("{}/api/v1/recall", self.base)).header("X-Api-Key", &self.api_key).json(&body).timeout(std::time::Duration::from_secs(45)).send().await
                .map_err(|e| Error::Internal(format!("Cognee unreachable: {e}")))?;
            if r.status().as_u16() == 400 || r.status().as_u16() == 422 { continue; }
            let t = r.text().await.unwrap_or_default();
            if t.trim().is_empty() || t.trim() == "[]" { return Ok(vec![]); }
            return Ok(vec![t.chars().take(6000).collect()]);
        }
        Ok(vec![])
    }
}
