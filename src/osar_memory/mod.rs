//! # osar-memory
//! [`Memory`] is what agents remember between jobs.
//! - `Local` = SQLite FTS5 (zero setup, project/user scoped).
//! - `HybridLocal` = SQLite FTS5 + embedding cosine similarity fused via Reciprocal Rank Fusion (RRF).
//! - `Cognee` = local/remote Cognee knowledge graph server, isolated by `(dataset, project_id, user_id)`.
use async_trait::async_trait;
use crate::osar_core::{Ctx, Error, Result};
use crate::osar_store::Store;
use serde_json::json;
use std::sync::Arc;

#[async_trait]
pub trait Memory: Send + Sync {
    fn name(&self) -> &str;
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()>;
    async fn recall(&self, query: &str, cx: &Ctx) -> Result<Vec<String>>;
}

/// Embedding generator used by [`HybridLocal`] for semantic vector similarity recall.
#[async_trait]
pub trait Embedder: Send + Sync {
    async fn embed(&self, text: &str) -> Result<Vec<f32>>;
}

/// OpenAI-compatible `/embeddings` adapter (works with OpenAI, Ollama, vLLM, LM Studio, OpenRouter).
pub struct OpenAiCompatEmbedder {
    pub base_url: String,
    pub model: String,
    pub key: Option<String>,
    http: reqwest::Client,
}
impl OpenAiCompatEmbedder {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>, key: Option<String>) -> Self {
        Self { base_url: base_url.into().trim_end_matches('/').into(), model: model.into(), key, http: reqwest::Client::new() }
    }
}
#[async_trait]
impl Embedder for OpenAiCompatEmbedder {
    async fn embed(&self, text: &str) -> Result<Vec<f32>> {
        let mut rq = self.http.post(format!("{}/embeddings", self.base_url))
            .json(&json!({"model": self.model, "input": text}))
            .timeout(std::time::Duration::from_secs(30));
        if let Some(k) = &self.key { rq = rq.bearer_auth(k); }
        let r = rq.send().await.map_err(|e| Error::Provider(format!("embedder: {e}")))?;
        if !r.status().is_success() { return Err(Error::Provider(format!("embedder HTTP {}", r.status()))); }
        let v: serde_json::Value = r.json().await.map_err(|e| Error::Provider(e.to_string()))?;
        let arr = v["data"][0]["embedding"].as_array().ok_or_else(|| Error::Provider("missing embedding array".into()))?;
        Ok(arr.iter().filter_map(|n| n.as_f64().map(|x| x as f32)).collect())
    }
}

pub struct Local(pub Arc<Store>);
#[async_trait]
impl Memory for Local {
    fn name(&self) -> &str { "local" }
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()> {
        let user = (!cx.principal.user_id.is_empty()).then_some(cx.principal.user_id.as_str());
        self.0.remember_scoped(
            cx.principal.agent_id.as_deref(),
            user,
            cx.principal.project_id.as_deref(),
            text,
            &format!("job:{}", cx.principal.job_id.clone().unwrap_or_default()),
            None,
            None,
        ).map(|_| ())
    }
    async fn recall(&self, q: &str, cx: &Ctx) -> Result<Vec<String>> {
        let user = (!cx.principal.user_id.is_empty()).then_some(cx.principal.user_id.as_str());
        Ok(self.0.recall_hybrid(cx.principal.agent_id.as_deref(), user, cx.principal.project_id.as_deref(), q, None, 6)?
            .into_iter().filter_map(|v| v["text"].as_str().map(String::from)).collect())
    }
}

/// Local SQLite hybrid memory: FTS5 + semantic vector embeddings combined via RRF with scope isolation.
pub struct HybridLocal {
    pub store: Arc<Store>,
    pub embedder: Option<Arc<dyn Embedder>>,
    pub default_ttl_ms: Option<i64>,
}
impl HybridLocal {
    pub fn new(store: Arc<Store>, embedder: Option<Arc<dyn Embedder>>) -> Self {
        Self { store, embedder, default_ttl_ms: None }
    }
}
#[async_trait]
impl Memory for HybridLocal {
    fn name(&self) -> &str { "hybrid_local" }
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()> {
        let vec = match &self.embedder {
            Some(e) => e.embed(text).await.ok(),
            None => None,
        };
        let user = (!cx.principal.user_id.is_empty()).then_some(cx.principal.user_id.as_str());
        self.store.remember_scoped(
            cx.principal.agent_id.as_deref(),
            user,
            cx.principal.project_id.as_deref(),
            text,
            &format!("job:{}", cx.principal.job_id.clone().unwrap_or_default()),
            vec.as_deref(),
            self.default_ttl_ms,
        ).map(|_| ())
    }
    async fn recall(&self, q: &str, cx: &Ctx) -> Result<Vec<String>> {
        let qvec = match &self.embedder {
            Some(e) => e.embed(q).await.ok(),
            None => None,
        };
        let user = (!cx.principal.user_id.is_empty()).then_some(cx.principal.user_id.as_str());
        Ok(self.store.recall_hybrid(
            cx.principal.agent_id.as_deref(),
            user,
            cx.principal.project_id.as_deref(),
            q,
            qvec.as_deref(),
            6,
        )?.into_iter().filter_map(|v| v["text"].as_str().map(String::from)).collect())
    }
}

/// Cognee 1.x HTTP API (`/api/v1/remember`, `/api/v1/recall`), isolated by project & user scope.
pub struct Cognee { pub base: String, pub api_key: String, pub dataset: String, http: reqwest::Client }
impl Cognee {
    pub fn new(base: &str, api_key: &str, dataset: &str) -> Self { Self { base: base.trim_end_matches('/').into(), api_key: api_key.into(), dataset: dataset.into(), http: reqwest::Client::new() } }
    pub async fn online(&self) -> bool {
        self.http.get(format!("{}/health", self.base)).timeout(std::time::Duration::from_secs(3)).send().await.map(|r| r.status().is_success()).unwrap_or(false)
    }
    fn scoped_dataset(&self, cx: &Ctx) -> String {
        match &cx.principal.project_id {
            Some(pid) if !pid.trim().is_empty() => format!("{}__{}", self.dataset, pid.trim()),
            _ if !cx.principal.user_id.trim().is_empty() => format!("{}__{}", self.dataset, cx.principal.user_id.trim()),
            _ => self.dataset.clone(),
        }
    }
}
#[async_trait]
impl Memory for Cognee {
    fn name(&self) -> &str { "cognee" }
    async fn remember(&self, text: &str, cx: &Ctx) -> Result<()> {
        let node = cx.principal.agent_id.clone().unwrap_or_else(|| "osar".into());
        let ds = self.scoped_dataset(cx);
        let part = reqwest::multipart::Part::bytes(text.as_bytes().to_vec()).file_name(format!("{node}-{}.txt", crate::osar_core::new_id("m"))).mime_str("text/plain; charset=utf-8").map_err(|e| Error::Internal(e.to_string()))?;
        let form = reqwest::multipart::Form::new().text("datasetName", ds).text("node_set", node).text("run_in_background", "true").part("data", part);
        let r = self.http.post(format!("{}/api/v1/remember", self.base)).header("X-Api-Key", &self.api_key).multipart(form).timeout(std::time::Duration::from_secs(60)).send().await
            .map_err(|e| Error::Internal(format!("Cognee unreachable: {e}")))?;
        if r.status().is_success() || r.status().as_u16() == 409 { Ok(()) } else { Err(Error::Internal(format!("Cognee HTTP {}", r.status()))) }
    }
    async fn recall(&self, q: &str, cx: &Ctx) -> Result<Vec<String>> {
        let ds = self.scoped_dataset(cx);
        let node = cx.principal.agent_id.clone().unwrap_or_else(|| "osar".into());
        for body in [
            json!({"query": q, "top_k": 6, "datasets": [ds], "node_name": [node]}),
            json!({"query": q, "top_k": 6, "datasets": [ds]}),
        ] {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::Principal;
    struct FixedEmbedder;
    #[async_trait]
    impl Embedder for FixedEmbedder {
        async fn embed(&self, text: &str) -> Result<Vec<f32>> {
            let t = text.to_lowercase();
            // Two orthogonal semantic clusters: "outreach/enterprise/tone" vs "database/sql"
            if t.contains("outreach") || t.contains("enterprise") || t.contains("tone") || t.contains("b2b") {
                Ok(vec![1.0, 0.0, 0.0])
            } else {
                Ok(vec![0.0, 1.0, 0.0])
            }
        }
    }

    #[tokio::test]
    async fn hybrid_memory_semantic_recall_and_project_isolation() {
        let store = Arc::new(Store::memory().unwrap());
        let mem = HybridLocal::new(store, Some(Arc::new(FixedEmbedder)));
        let cx_a = Ctx { principal: Principal { user_id: "raj".into(), agent_id: Some("a1".into()), project_id: Some("proj-a".into()), ..Default::default() }, ..Default::default() };
        let cx_b = Ctx { principal: Principal { user_id: "raj".into(), agent_id: Some("a1".into()), project_id: Some("proj-b".into()), ..Default::default() }, ..Default::default() };
        // Saved under B2B Outreach Standards (no keyword overlap with "enterprise tone")
        mem.remember("B2B Outreach Standards: stay concise and formal", &cx_a).await.unwrap();
        mem.remember("B2B Outreach Standards: secret Project B tone", &cx_b).await.unwrap();
        let found_a = mem.recall("our usual enterprise tone", &cx_a).await.unwrap();
        assert_eq!(found_a.len(), 1, "{found_a:?}");
        assert!(found_a[0].contains("concise and formal"), "{found_a:?}");
        assert!(!found_a[0].contains("Project B"), "project isolation violated");
    }
}
