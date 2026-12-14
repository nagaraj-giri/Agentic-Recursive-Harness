//! # arh-memory — ARH's local-first memory engine
//!
//! A Supermemory-inspired temporal knowledge graph, model-agnostic and offline:
//! - **Tiers**: working/session (caller-managed), episodic, semantic facts, preferences, profile, shared.
//! - **Graph edges**: `updates` (newer truth wins, history kept), `extends` (adds detail), `derives` (inferred).
//! - **Hybrid retrieval**: keyword + cosine embeddings + graph traversal, reranked by importance/recency.
//! - **Lifecycle**: facts persist until updated, preferences strengthen with repetition, episodes decay,
//!   time-based expiry, noise filtering.
//!
//! Storage is durable by default ([`MemoryEngine::open`], embedded SQLite FTS5 — on via the
//! default `sqlite` cargo feature); [`MemoryEngine::in_memory`] gives a session-only graph.
//! Embeddings: neural by default (Ollama `nomic-embed-text`, with its
//! query/document prefixes), every vector tagged with the model that produced it. When Ollama is
//! offline the engine falls back to deterministic feature hashing, compares mixed vectors lexically,
//! and `reembed_stale` upgrades them once the neural model is back.

mod links;
pub use links::{extract_entities, jaccard, LinkProposal, ProposalKind};
mod mem;
#[cfg(feature = "sqlite")]
mod sqlite;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
#[cfg(feature = "sqlite")]
use std::path::Path;
use std::sync::Mutex;

pub const DIM: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("memory engine: {0}")]
    Internal(String),
}
pub type Result<T> = std::result::Result<T, Error>;
#[cfg(feature = "sqlite")]
pub(crate) fn err<E: std::fmt::Display>(e: E) -> Error { Error::Internal(e.to_string()) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Fact, Preference, Episode, Profile, Shared }
impl Kind {
    pub fn as_str(&self) -> &'static str {
        match self { Kind::Fact => "fact", Kind::Preference => "preference", Kind::Episode => "episode", Kind::Profile => "profile", Kind::Shared => "shared" }
    }
    pub fn parse(s: &str) -> Kind {
        match s { "preference" => Kind::Preference, "episode" => Kind::Episode, "profile" => Kind::Profile, "shared" => Kind::Shared, _ => Kind::Fact }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind { Updates, Extends, Derives, Supersedes, Contradicts, Prefers, Decided, Corrected }
impl EdgeKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EdgeKind::Updates => "updates", EdgeKind::Extends => "extends", EdgeKind::Derives => "derives",
            EdgeKind::Supersedes => "supersedes", EdgeKind::Contradicts => "contradicts", EdgeKind::Prefers => "prefers",
            EdgeKind::Decided => "decided", EdgeKind::Corrected => "corrected",
        }
    }
    pub fn parse(s: &str) -> EdgeKind {
        match s {
            "updates" => EdgeKind::Updates, "derives" => EdgeKind::Derives, "supersedes" => EdgeKind::Supersedes,
            "contradicts" => EdgeKind::Contradicts, "prefers" => EdgeKind::Prefers, "decided" => EdgeKind::Decided,
            "corrected" => EdgeKind::Corrected, _ => EdgeKind::Extends,
        }
    }
}

/// Lifecycle status of a memory record (redesign spec v2 §3.3/§3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MemStatus { #[default] Inferred, Confirmed, Disputed, Superseded, Expired }
impl MemStatus {
    pub fn as_str(&self) -> &'static str {
        match self { MemStatus::Inferred => "inferred", MemStatus::Confirmed => "confirmed", MemStatus::Disputed => "disputed", MemStatus::Superseded => "superseded", MemStatus::Expired => "expired" }
    }
    pub fn parse(s: &str) -> MemStatus {
        match s { "confirmed" => MemStatus::Confirmed, "disputed" => MemStatus::Disputed, "superseded" => MemStatus::Superseded, "expired" => MemStatus::Expired, _ => MemStatus::Inferred }
    }
}

/// Explicit scope of a memory (spec v2 §3.1). `ns` remains the isolation key; scope is metadata + filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ScopeType { User, Workspace, #[default] Project, Session, Global }
impl ScopeType {
    pub fn as_str(&self) -> &'static str {
        match self { ScopeType::User => "user", ScopeType::Workspace => "workspace", ScopeType::Project => "project", ScopeType::Session => "session", ScopeType::Global => "global" }
    }
    pub fn parse(s: &str) -> ScopeType {
        match s { "user" => ScopeType::User, "workspace" => ScopeType::Workspace, "session" => ScopeType::Session, "global" => ScopeType::Global, _ => ScopeType::Project }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub ns: String,
    pub kind: Kind,
    pub text: String,
    pub importance: f64,
    pub confidence: f64,
    pub significance: f64,
    pub created_at: i64,
    pub updated_at: i64,
    pub expires_at: Option<i64>,
    pub is_latest: bool,
    pub access_count: i64,
    // Spec v2 §3.3 record contract — additive, old rows/JSON load with defaults.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default = "default_evidence")]
    pub evidence_count: i64,
    #[serde(default)]
    pub status: MemStatus,
    #[serde(default)]
    pub scope_type: ScopeType,
    #[serde(default)]
    pub scope_id: Option<String>,
}

fn default_evidence() -> i64 { 1 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub node: Node,
    pub score: f64,
    pub related: Vec<(String, EdgeKind, String)>, // (edge, kind, other node text)
}

/// A retrieved memory with a human-readable selection reason (spec v2 §3.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallHit {
    pub node: Node,
    pub score: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct AddOpts {
    pub importance: Option<f64>,
    pub significance: Option<f64>,
    pub confidence: Option<f64>,
    pub expires_at: Option<i64>,
    /// Provenance, e.g. `user:explicit`, `dream:<episode-id>`, `task:<id>` (spec v2 §3.3).
    pub source: Option<String>,
    pub status: Option<MemStatus>,
    pub scope_type: Option<ScopeType>,
    pub scope_id: Option<String>,
}

const QUERY_STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "then", "so", "of", "in", "on", "at", "to", "for",
    "from", "by", "with", "about", "as", "into", "is", "are", "was", "were", "be", "been", "it",
    "its", "this", "that", "these", "those", "there", "here", "i", "me", "my", "we", "our", "you",
    "your", "he", "she", "they", "them", "do", "does", "did", "can", "could", "should", "would",
    "will", "please", "just", "some", "any", "all", "what", "which", "who", "how", "why", "when",
    "where", "not", "no", "yes", "up", "out", "over", "now", "new", "make", "get", "let", "lets",
];

/// Content words of a query for the keyword index (lower-cased, stopwords and 1-char tokens
/// dropped). Falls back to the raw query when nothing is left, e.g. a query of only stopwords.
pub fn keyword_query(query: &str) -> String {
    let words: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|w| w.chars().count() >= 2 && !QUERY_STOPWORDS.contains(w))
        .map(String::from)
        .collect();
    if words.is_empty() { query.to_string() } else { words.join(" ") }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}
pub fn new_id(prefix: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(format!("{}-{}-{}", prefix, now_ms(), std::process::id()));
    h.update(format!("{:?}", std::time::Instant::now()));
    format!("{}_{}", prefix, hex::encode(&h.finalize()[..8]))
}

/// Produces a normalized embedding for text. Neural (Ollama) by default, lexical fallback offline.
///
/// Every vector is stored with the tag of the model that produced it, so vectors from different
/// models (different spaces / dimensions) are never compared, and stale ones can be re-embedded.
#[async_trait::async_trait]
pub trait Embedder: Send + Sync {
    async fn embed(&self, text: &str) -> Vec<f32>;
    /// Tag of the model this embedder is aiming for (e.g. `ollama:nomic-embed-text`).
    fn id(&self) -> String { HASH_ID.into() }
    /// (vector, tag of the model that actually produced it). `query = true` uses the retrieval-side
    /// prompt for asymmetric models; a neural embedder that is offline returns the lexical fallback tag.
    async fn embed_tagged(&self, text: &str, _query: bool) -> (Vec<f32>, String) { (self.embed(text).await, self.id()) }
    /// Batch document embedding (default loops `embed_tagged`; neural adapters override with one HTTP call).
    async fn embed_batch(&self, texts: &[String]) -> Vec<(Vec<f32>, String)> {
        let mut out = Vec::with_capacity(texts.len());
        for t in texts { out.push(self.embed_tagged(t, false).await); }
        out
    }
}

/// Tag for the built-in lexical feature-hashing vectors.
pub const HASH_ID: &str = "hash-256";
/// Raw neural cosine that means "unrelated" (calibrated to 0).
pub const NEURAL_FLOOR: f64 = 0.40;

fn hash_embed(text: &str) -> Vec<f32> {
    let mut v = vec![0f32; DIM];
    for tok in text.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if tok.len() < 2 { continue; }
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(tok.as_bytes());
        let d = h.finalize();
        let idx = (d[0] as usize) % DIM;
        let sign = if d[1] & 1 == 0 { 1.0 } else { -1.0 };
        v[idx] += sign;
        if tok.len() >= 3 {
            let mut h2 = Sha256::new();
            h2.update(&tok.as_bytes()[..3]);
            let d2 = h2.finalize();
            v[(d2[0] as usize) % DIM] += 0.5 * sign;
        }
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 { for x in v.iter_mut() { *x /= norm; } }
    v
}

pub struct HashEmbedder;
#[async_trait::async_trait]
impl Embedder for HashEmbedder {
    async fn embed(&self, text: &str) -> Vec<f32> { hash_embed(text) }
}

/// Neural embedder via Ollama `/api/embed`; falls back to lexical hashing on any failure.
/// Adds the task prefixes asymmetric models expect (nomic: `search_query:` / `search_document:`),
/// L2-normalises the output, and backs off for 30 s after a failure so an offline Ollama never
/// adds latency to every chat turn.
pub struct OllamaEmbedder {
    pub model: String,
    pub base_url: String,
    client: reqwest::Client,
    down_until: std::sync::atomic::AtomicI64,
}
impl OllamaEmbedder {
    pub fn new(model: &str) -> Self {
        Self { model: model.into(), base_url: "http://127.0.0.1:11434".into(), client: reqwest::Client::new(), down_until: Default::default() }
    }
    fn prefix(&self, query: bool) -> &'static str {
        let m = self.model.to_lowercase();
        if m.contains("nomic") { if query { "search_query: " } else { "search_document: " } }
        else if m.contains("mxbai") && query { "Represent this sentence for searching relevant passages: " }
        else { "" }
    }
    async fn neural(&self, input: &str) -> Option<Vec<f32>> {
        use std::sync::atomic::Ordering;
        if now_ms() < self.down_until.load(Ordering::Relaxed) { return None; }
        let body = serde_json::json!({"model": self.model, "input": input, "truncate": true});
        let res = self.client.post(format!("{}/api/embed", self.base_url)).json(&body).timeout(std::time::Duration::from_secs(20)).send().await;
        let out = match res {
            Ok(resp) if resp.status().is_success() => resp.json::<serde_json::Value>().await.ok().and_then(|v| {
                v["embeddings"][0].as_array().map(|arr| arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect::<Vec<f32>>())
            }).filter(|v| !v.is_empty()),
            _ => None,
        };
        match out {
            Some(mut v) => { normalize(&mut v); Some(v) }
            None => { self.down_until.store(now_ms() + 30_000, Ordering::Relaxed); None }
        }
    }
}
#[async_trait::async_trait]
impl Embedder for OllamaEmbedder {
    async fn embed(&self, text: &str) -> Vec<f32> { self.embed_tagged(text, false).await.0 }
    fn id(&self) -> String { format!("ollama:{}", self.model) }
    async fn embed_tagged(&self, text: &str, query: bool) -> (Vec<f32>, String) {
        let input = format!("{}{}", self.prefix(query), text);
        match self.neural(&input).await { Some(v) => (v, self.id()), None => (hash_embed(text), HASH_ID.into()) }
    }
    async fn embed_batch(&self, texts: &[String]) -> Vec<(Vec<f32>, String)> {
        use std::sync::atomic::Ordering;
        if texts.is_empty() || now_ms() < self.down_until.load(Ordering::Relaxed) {
            return texts.iter().map(|t| (hash_embed(t), HASH_ID.into())).collect();
        }
        let pref = self.prefix(false);
        let inputs: Vec<String> = texts.iter().map(|t| format!("{pref}{t}")).collect();
        let body = serde_json::json!({"model": self.model, "input": inputs, "truncate": true});
        if let Ok(resp) = self.client.post(format!("{}/api/embed", self.base_url)).json(&body).timeout(std::time::Duration::from_secs(30)).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = v["embeddings"].as_array() {
                        if arr.len() == texts.len() {
                            return arr.iter().map(|e| {
                                let mut vec: Vec<f32> = e.as_array().map(|a| a.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect()).unwrap_or_default();
                                normalize(&mut vec);
                                (vec, self.id())
                            }).collect();
                        }
                    }
                }
            }
        }
        self.down_until.store(now_ms() + 30_000, Ordering::Relaxed);
        texts.iter().map(|t| (hash_embed(t), HASH_ID.into())).collect()
    }
}

/// Optional OpenAI-compatible cloud embedder (`/v1/embeddings`), with offline hash fallback.
pub struct OpenAiEmbedder {
    pub model: String,
    pub base_url: String,
    pub api_key: String,
    client: reqwest::Client,
}
impl OpenAiEmbedder {
    pub fn new(base_url: &str, api_key: &str, model: &str) -> Self {
        Self { model: model.into(), base_url: base_url.trim_end_matches('/').into(), api_key: api_key.into(), client: reqwest::Client::new() }
    }
}
#[async_trait::async_trait]
impl Embedder for OpenAiEmbedder {
    async fn embed(&self, text: &str) -> Vec<f32> { self.embed_tagged(text, false).await.0 }
    fn id(&self) -> String { format!("openai:{}", self.model) }
    async fn embed_tagged(&self, text: &str, _query: bool) -> (Vec<f32>, String) {
        let body = serde_json::json!({"model": self.model, "input": text});
        if let Ok(resp) = self.client.post(format!("{}/embeddings", self.base_url)).bearer_auth(&self.api_key).json(&body).timeout(std::time::Duration::from_secs(20)).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = v["data"][0]["embedding"].as_array() {
                        let mut vec: Vec<f32> = arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
                        if !vec.is_empty() { normalize(&mut vec); return (vec, self.id()); }
                    }
                }
            }
        }
        (hash_embed(text), HASH_ID.into())
    }
}

fn normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 { for x in v.iter_mut() { *x /= norm; } }
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() { return 0.0; }
    a.iter().zip(b.iter()).map(|(x, y)| (*x as f64) * (*y as f64)).sum::<f64>().max(0.0)
}
/// Cosine similarity of two normalised vectors (0 when the spaces differ).
pub fn similarity(a: &[f32], b: &[f32]) -> f64 { cosine(a, b) }

/// A vector together with the tag of the model that produced it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Embedding { pub v: Vec<f32>, pub model: String }
#[cfg(feature = "sqlite")]
pub(crate) fn to_blob(v: &[f32]) -> Vec<u8> { v.iter().flat_map(|f| f.to_le_bytes()).collect() }
#[cfg(feature = "sqlite")]
pub(crate) fn from_blob(b: &[u8]) -> Vec<f32> { b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }

/// Storage primitives shared by the in-memory and SQLite graph backends.
pub(crate) trait Graph: Send + Sync {
    fn add_node(&self, n: &Node, emb: &Embedding) -> Result<()>;
    fn get(&self, id: &str) -> Option<Node>;
    fn set_not_latest(&self, id: &str);
    fn set_status(&self, id: &str, status: MemStatus);
    fn set_confidence(&self, id: &str, confidence: f64);
    fn bump_evidence(&self, id: &str);
    fn list_filtered(&self, ns: &str, kind: Option<Kind>, status: Option<MemStatus>, scope: Option<ScopeType>, limit: usize) -> Vec<Node>;
    fn relate(&self, src: &str, dst: &str, kind: EdgeKind);
    fn reinforce(&self, id: &str, amount: f64);
    fn live_nodes(&self, ns: &str, include_history: bool) -> Vec<(Node, Embedding)>;
    fn fts_ranks(&self, query: &str) -> HashMap<String, f64>;
    fn bump_access(&self, id: &str);
    fn related(&self, id: &str) -> Vec<(String, EdgeKind, String)>;
    fn list(&self, ns: &str, kind: Option<Kind>, limit: usize) -> Vec<Node>;
    fn get_profile(&self, ns: &str) -> Option<String>;
    fn set_profile(&self, ns: &str, text: &str);
    fn decay(&self, ns: &str) -> usize;
    fn forget(&self, id: &str);
    fn stats(&self, ns: &str) -> serde_json::Value;
    fn stale_nodes(&self, want: &str, limit: usize) -> Vec<(String, String)>;
    fn set_emb(&self, id: &str, emb: &Embedding);
    fn count_stale(&self, want: &str) -> usize;
    fn count_nodes(&self) -> usize;
}

pub struct MemoryEngine {
    graph: Box<dyn Graph>,
    embedder: Box<dyn Embedder>,
    /// Query-side cache: one chat turn embeds the same question for memory, lessons and skills.
    qcache: Mutex<HashMap<String, Embedding>>,
}

impl MemoryEngine {
    /// Durable SQLite-backed graph at `path`. Requires the `sqlite` cargo feature.
    #[cfg(feature = "sqlite")]
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::with_embedder(path, Box::new(HashEmbedder))
    }
    #[cfg(feature = "sqlite")]
    pub fn with_embedder(path: impl AsRef<Path>, embedder: Box<dyn Embedder>) -> Result<Self> {
        Ok(Self { graph: Box::new(sqlite::SqlGraph::open(path)?), embedder, qcache: Mutex::new(Default::default()) })
    }
    /// In-process graph — the zero-config default. Memories live until the process exits.
    pub fn in_memory() -> Result<Self> { Self::in_memory_with_embedder(Box::new(HashEmbedder)) }
    pub fn in_memory_with_embedder(embedder: Box<dyn Embedder>) -> Result<Self> {
        Ok(Self { graph: Box::new(mem::MemGraph::new()), embedder, qcache: Mutex::new(Default::default()) })
    }
    /// Swap the embedder (keeps stored vectors; stale ones are upgraded by `reembed_stale`).
    pub fn set_embedder(&mut self, embedder: Box<dyn Embedder>) { self.embedder = embedder; }

    /// Embed a stored document (memory, lesson, skill).
    pub async fn embed_doc(&self, text: &str) -> Embedding {
        let (v, model) = self.embedder.embed_tagged(text, false).await;
        Embedding { v, model }
    }
    /// Embed a search query (cached; neural results only, so an offline blip is retried next time).
    pub async fn embed_query(&self, text: &str) -> Embedding {
        let key: String = text.chars().take(2000).collect();
        if let Some(e) = self.qcache.lock().unwrap().get(&key) { return e.clone(); }
        let (v, model) = self.embedder.embed_tagged(text, true).await;
        let e = Embedding { v, model };
        if e.model != HASH_ID {
            let mut c = self.qcache.lock().unwrap();
            if c.len() > 256 { c.clear(); }
            c.insert(key, e.clone());
        }
        e
    }
    /// Similarity between a query and a stored vector, on a common 0..1 scale.
    /// Neural cosines are calibrated (unrelated text already scores ~0.4 with nomic), and vectors from
    /// different models are compared lexically instead of returning 0, so retrieval keeps working
    /// while re-embedding catches up.
    pub fn score(q: &Embedding, q_text: &str, d: &Embedding, d_text: &str) -> f64 {
        if q.model == d.model {
            let c = cosine(&q.v, &d.v);
            if q.model == HASH_ID { c } else { ((c - NEURAL_FLOOR) / (1.0 - NEURAL_FLOOR)).clamp(0.0, 1.0) }
        } else { cosine(&hash_embed(q_text), &hash_embed(d_text)) }
    }
    /// The model new vectors should come from.
    pub fn embedder_id(&self) -> String { self.embedder.id() }

    /// Re-embed up to `limit` nodes whose vector is not from the current model. Stops early (returns
    /// what it managed) when the neural model is unreachable. Returns (updated, still_stale).
    pub async fn reembed_stale(&self, limit: usize) -> Result<(usize, usize)> {
        let want = self.embedder.id();
        let todo = self.graph.stale_nodes(&want, limit);
        let mut done = 0;
        for (id, text) in todo {
            let e = self.embed_doc(&text).await;
            if e.model != want { break; }
            self.graph.set_emb(&id, &e);
            done += 1;
        }
        Ok((done, self.graph.count_stale(&want)))
    }

    /// Which embedder is active, whether the neural model answers, and how much is still lexical.
    pub async fn embedder_status(&self) -> serde_json::Value {
        let want = self.embedder.id();
        let probe = self.embedder.embed_tagged("status probe", true).await;
        serde_json::json!({
            "model": want, "neural": probe.1 == want && want != HASH_ID, "active": probe.1, "dims": probe.0.len(),
            "nodes": self.graph.count_nodes(), "stale": self.graph.count_stale(&want),
        })
    }

    pub async fn add(&self, ns: &str, kind: Kind, text: &str, opts: AddOpts) -> Result<Node> {
        let id = new_id("mem");
        let now = now_ms();
        let emb = self.embed_doc(text).await;
        let importance = opts.importance.unwrap_or(0.5);
        let significance = opts.significance.unwrap_or(if kind == Kind::Episode { 0.4 } else { 0.6 });
        let confidence = opts.confidence.unwrap_or(1.0);
        let n = Node {
            id, ns: ns.into(), kind, text: text.into(), importance, confidence, significance,
            created_at: now, updated_at: now, expires_at: opts.expires_at, is_latest: true, access_count: 0,
            source: opts.source.clone(),
            evidence_count: 1,
            status: opts.status.unwrap_or(if opts.source.as_deref() == Some("user:explicit") { MemStatus::Confirmed } else { MemStatus::Inferred }),
            scope_type: opts.scope_type.unwrap_or_default(),
            scope_id: opts.scope_id.clone(),
        };
        self.graph.add_node(&n, &emb)?;
        Ok(n)
    }

    /// User confirms a memory: status `confirmed`, confidence raised, evidence bumped (spec §4.3).
    pub fn confirm(&self, id: &str) -> Result<()> {
        self.graph.set_status(id, MemStatus::Confirmed);
        self.graph.bump_evidence(id);
        if let Some(n) = self.graph.get(id) {
            self.graph.set_confidence(id, n.confidence.max(0.9));
        }
        Ok(())
    }

    /// User disputes a memory: status `disputed`, confidence halved; evidence kept for traceability.
    pub fn dispute(&self, id: &str) -> Result<()> {
        self.graph.set_status(id, MemStatus::Disputed);
        if let Some(n) = self.graph.get(id) {
            self.graph.set_confidence(id, n.confidence * 0.5);
        }
        Ok(())
    }

    /// Explicit correction outranks the old record: old superseded + `corrected`/`supersedes` edges,
    /// new record `confirmed` with provenance (spec §3.5, §4.3). History is preserved.
    pub async fn correct(&self, ns: &str, old_id: &str, new_text: &str, opts: AddOpts) -> Result<Node> {
        let opts = AddOpts { source: Some(opts.source.unwrap_or_else(|| "user:explicit".into())), status: Some(MemStatus::Confirmed), ..opts };
        let new = self.add(ns, Kind::Fact, new_text, opts).await?;
        self.graph.set_not_latest(old_id);
        self.graph.set_status(old_id, MemStatus::Superseded);
        self.relate(&new.id, old_id, EdgeKind::Supersedes)?;
        self.relate(&new.id, old_id, EdgeKind::Corrected)?;
        Ok(new)
    }

    /// Mark two records as contradictory; the inferred one becomes disputed until resolved.
    pub fn contradict(&self, a: &str, b: &str) -> Result<()> {
        self.relate(a, b, EdgeKind::Contradicts)?;
        for id in [a, b] {
            if let Some(n) = self.graph.get(id) {
                if n.status == MemStatus::Inferred {
                    self.graph.set_status(id, MemStatus::Disputed);
                }
            }
        }
        Ok(())
    }

    /// Structured filter query (spec §3.4): exact scope/kind/status filters, newest first.
    pub fn query(&self, ns: &str, kind: Option<Kind>, status: Option<MemStatus>, scope: Option<ScopeType>, limit: usize) -> Result<Vec<Node>> {
        Ok(self.graph.list_filtered(ns, kind, status, scope, limit))
    }

    pub fn relate(&self, src: &str, dst: &str, kind: EdgeKind) -> Result<()> {
        self.graph.relate(src, dst, kind);
        Ok(())
    }

    /// New fact supersedes an old one: mark old not-latest, add `updates` edge, keep history.
    pub async fn update_fact(&self, ns: &str, old_id: &str, new_text: &str, opts: AddOpts) -> Result<Node> {
        let new = self.add(ns, Kind::Fact, new_text, opts).await?;
        self.graph.set_not_latest(old_id);
        self.relate(&new.id, old_id, EdgeKind::Updates)?;
        Ok(new)
    }

    /// Strengthen a preference (repetition) or bump access.
    pub fn reinforce(&self, id: &str, amount: f64) -> Result<()> {
        self.graph.reinforce(id, amount);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Node> { self.graph.get(id) }

    /// Hybrid search: keyword + cosine + graph expansion, reranked. Returns latest facts by default.
    pub async fn search(&self, ns: &str, query: &str, limit: usize, include_history: bool) -> Result<Vec<SearchHit>> {
        let qemb = self.embed_query(query).await;
        let now = now_ms();
        // Keyword pass on content words only: "the"/"in"/"with" would otherwise make every record
        // a top keyword hit, and recall would attach unrelated memories to every task.
        let fts_scores = self.graph.fts_ranks(&keyword_query(query));
        let nodes = self.graph.live_nodes(ns, include_history);

        let mut scored: Vec<(Node, f64, f64)> = nodes.into_iter().map(|(n, emb)| {
            let cos = Self::score(&qemb, query, &emb, &n.text);
            let fts = fts_scores.get(&n.id).copied().unwrap_or(0.0);
            let age_days = ((now - n.updated_at) as f64 / 86_400_000.0).max(0.0);
            let recency = 1.0 / (1.0 + age_days / 30.0);
            let score = 0.45 * fts + 0.30 * cos + 0.15 * n.importance + 0.10 * recency;
            (n, score, cos)
        }).filter(|(_, s, cos)| *s > 0.02 || *cos > 0.15).collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        scored.truncate(limit);

        let mut hits = vec![];
        for (n, score, _) in scored {
            self.graph.bump_access(&n.id);
            hits.push(SearchHit { related: self.graph.related(&n.id), node: n, score });
        }
        Ok(hits)
    }

    pub fn list(&self, ns: &str, kind: Option<Kind>, limit: usize) -> Result<Vec<Node>> {
        Ok(self.graph.list(ns, kind, limit))
    }

    /// Ranked memory packet with selection reasons, trimmed to a token budget (spec v2 §3.4).
    /// Disputed records stay out until resolved; scope filters project-local from global.
    pub async fn recall(&self, ns: &str, query: &str, budget_tokens: usize, scope: Option<ScopeType>) -> Result<Vec<RecallHit>> {
        let hits = self.search(ns, query, 24, false).await?;
        let mut out = Vec::new();
        let mut used = 0usize;
        for h in hits {
            if let Some(s) = scope {
                if h.node.scope_type != s { continue; }
            }
            if h.node.status == MemStatus::Disputed { continue; }
            let base = if h.node.status == MemStatus::Confirmed {
                "explicit/confirmed"
            } else if h.related.iter().any(|(_, k, _)| *k == EdgeKind::Updates || *k == EdgeKind::Supersedes) {
                "supersedes an older record"
            } else if h.score > 0.5 {
                "semantic + keyword match"
            } else {
                "related memory"
            };
            let cost = h.node.text.chars().count() / 4 + 8;
            if used + cost > budget_tokens { continue; }
            used += cost;
            let reason = format!("{} · {}", h.node.scope_type.as_str(), base);
            out.push(RecallHit { node: h.node, score: h.score, reason });
        }
        Ok(out)
    }

    /// Always-on user profile: static facts + a dynamic summary of top memories.
    pub fn profile(&self, ns: &str) -> Result<String> {
        if let Some(t) = self.graph.get_profile(ns) { if !t.is_empty() { return Ok(t); } }
        self.rebuild_profile(ns)
    }

    pub fn rebuild_profile(&self, ns: &str) -> Result<String> {
        let facts = self.list(ns, Some(Kind::Fact), 12)?;
        let prefs = self.list(ns, Some(Kind::Preference), 8)?;
        let mut lines = vec![];
        if !facts.is_empty() { lines.push("Facts:".to_string()); for f in &facts { lines.push(format!("- {}", f.text)); } }
        if !prefs.is_empty() { lines.push("Preferences:".to_string()); for p in &prefs { lines.push(format!("- {}", p.text)); } }
        let text = lines.join("\n");
        self.graph.set_profile(ns, &text);
        Ok(text)
    }

    /// Forget expired + decay low-significance episodes. Returns count removed.
    pub fn decay(&self, ns: &str) -> Result<usize> { Ok(self.graph.decay(ns)) }

    pub fn forget(&self, id: &str) -> Result<()> { self.graph.forget(id); Ok(()) }

    pub fn stats(&self, ns: &str) -> Result<serde_json::Value> { Ok(self.graph.stats(ns)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eng() -> MemoryEngine { MemoryEngine::in_memory().unwrap() }

    #[tokio::test]
    async fn add_search_and_profile() {
        let e = eng();
        e.add("raj", Kind::Fact, "Raj is based in Dubai and works in tech", AddOpts::default()).await.unwrap();
        e.add("raj", Kind::Preference, "Prefers short crisp answers to save tokens", AddOpts::default()).await.unwrap();
        let hits = e.search("raj", "where does Raj live", 5, false).await.unwrap();
        assert!(hits.iter().any(|h| h.node.text.contains("Dubai")), "{hits:?}");
        let prof = e.rebuild_profile("raj").unwrap();
        assert!(prof.contains("Dubai") && prof.contains("short crisp"));
    }

    #[tokio::test]
    async fn updates_supersede_with_history() {
        let e = eng();
        let old = e.add("raj", Kind::Fact, "Raj works at Google", AddOpts::default()).await.unwrap();
        let new = e.update_fact("raj", &old.id, "Raj started at Stripe", AddOpts::default()).await.unwrap();
        let hits = e.search("raj", "where does Raj work", 5, false).await.unwrap();
        assert!(hits.iter().any(|h| h.node.id == new.id), "latest should surface");
        assert!(!hits.iter().any(|h| h.node.id == old.id), "superseded hidden by default");
        assert!(hits[0].related.iter().any(|(_, ek, _)| *ek == EdgeKind::Updates), "updates edge present");
        let hist = e.search("raj", "where does Raj work", 10, true).await.unwrap();
        assert!(hist.iter().any(|h| h.node.id == old.id), "history retained");
    }

    #[tokio::test]
    async fn extends_and_derives_edges() {
        let e = eng();
        let a = e.add("raj", Kind::Fact, "Raj is a PM at Stripe", AddOpts::default()).await.unwrap();
        let b = e.add("raj", Kind::Fact, "Raj leads a team of 5 on payments", AddOpts::default()).await.unwrap();
        let d = e.add("raj", Kind::Fact, "Raj likely works on core payments product", AddOpts { confidence: Some(0.7), ..Default::default() }).await.unwrap();
        e.relate(&b.id, &a.id, EdgeKind::Extends).unwrap();
        e.relate(&d.id, &a.id, EdgeKind::Derives).unwrap();
        let hits = e.search("raj", "what does Raj do", 5, false).await.unwrap();
        let top = hits.iter().find(|h| h.node.id == a.id).unwrap();
        assert!(!top.related.is_empty(), "graph edges surfaced");
    }

    #[tokio::test]
    async fn expiry_and_decay() {
        let e = eng();
        e.add("raj", Kind::Fact, "meeting at 3pm today", AddOpts { expires_at: Some(now_ms() - 1000), ..Default::default() }).await.unwrap();
        e.add("raj", Kind::Episode, "casual chatter about weather", AddOpts { significance: Some(0.01), ..Default::default() }).await.unwrap();
        let removed = e.decay("raj").unwrap();
        assert!(removed >= 1, "expired removed");
        let hits = e.search("raj", "meeting", 5, false).await.unwrap();
        assert!(!hits.iter().any(|h| h.node.text.contains("meeting")), "expired not retrieved");
    }

    #[tokio::test]
    async fn preference_reinforcement() {
        let e = eng();
        let p = e.add("raj", Kind::Preference, "likes bullet points", AddOpts { importance: Some(0.4), ..Default::default() }).await.unwrap();
        e.reinforce(&p.id, 0.2).unwrap();
        e.reinforce(&p.id, 0.2).unwrap();
        let n = e.get(&p.id).unwrap();
        assert!(n.importance > 0.7 && n.access_count == 2);
    }

    #[tokio::test]
    async fn namespace_isolation() {
        let e = eng();
        e.add("raj", Kind::Fact, "Raj secret fact", AddOpts::default()).await.unwrap();
        e.add("other", Kind::Fact, "Other person fact", AddOpts::default()).await.unwrap();
        let hits = e.search("other", "Raj secret", 5, false).await.unwrap();
        assert!(!hits.iter().any(|h| h.node.text.contains("Raj secret")), "namespaces isolated");
    }

    #[tokio::test]
    async fn provenance_status_and_confidence_lifecycle() {
        let e = eng();
        let n = e.add("raj", Kind::Fact, "Raj deploys on Fridays", AddOpts {
            source: Some("dream:ep1".into()), confidence: Some(0.5), ..Default::default()
        }).await.unwrap();
        assert_eq!(n.status, MemStatus::Inferred);
        assert_eq!(n.source.as_deref(), Some("dream:ep1"));
        e.confirm(&n.id).unwrap();
        let c = e.get(&n.id).unwrap();
        assert_eq!(c.status, MemStatus::Confirmed);
        assert!(c.confidence >= 0.9 && c.evidence_count == 2);
        e.dispute(&n.id).unwrap();
        let d = e.get(&n.id).unwrap();
        assert_eq!(d.status, MemStatus::Disputed);
        assert!(d.confidence < 0.5);
        // Explicit user statements start confirmed.
        let u = e.add("raj", Kind::Preference, "short answers", AddOpts { source: Some("user:explicit".into()), ..Default::default() }).await.unwrap();
        assert_eq!(u.status, MemStatus::Confirmed);
    }

    #[tokio::test]
    async fn explicit_correction_overrides_inferred_and_is_traceable() {
        let e = eng();
        let old = e.add("raj", Kind::Preference, "Raj likes long detailed answers", AddOpts { source: Some("dream:ep2".into()), ..Default::default() }).await.unwrap();
        let new = e.correct("raj", &old.id, "Raj prefers short crisp answers", AddOpts::default()).await.unwrap();
        assert_eq!(new.status, MemStatus::Confirmed);
        let o = e.get(&old.id).unwrap();
        assert_eq!(o.status, MemStatus::Superseded);
        let hits = e.search("raj", "answer length preference", 5, false).await.unwrap();
        assert!(hits.iter().any(|h| h.node.id == new.id));
        assert!(!hits.iter().any(|h| h.node.id == old.id));
        let top = hits.iter().find(|h| h.node.id == new.id).unwrap();
        assert!(top.related.iter().any(|(_, k, _)| *k == EdgeKind::Supersedes || *k == EdgeKind::Corrected));
        let hist = e.search("raj", "answer length preference", 10, true).await.unwrap();
        assert!(hist.iter().any(|h| h.node.id == old.id), "correction history retained");
    }

    #[tokio::test]
    async fn contradiction_marks_inferred_disputed_and_stays_traceable() {
        let e = eng();
        let a = e.add("raj", Kind::Fact, "Raj works remotely", AddOpts::default()).await.unwrap();
        let b = e.add("raj", Kind::Fact, "Raj works from the office daily", AddOpts { source: Some("user:explicit".into()), ..Default::default() }).await.unwrap();
        e.contradict(&a.id, &b.id).unwrap();
        assert_eq!(e.get(&a.id).unwrap().status, MemStatus::Disputed);
        assert_eq!(e.get(&b.id).unwrap().status, MemStatus::Confirmed, "explicit side untouched");
        let hits = e.search("raj", "where Raj works", 10, true).await.unwrap();
        let ha = hits.iter().find(|h| h.node.id == a.id).unwrap();
        assert!(ha.related.iter().any(|(_, k, _)| *k == EdgeKind::Contradicts));
        // Disputed records stay out of budgeted recall until resolved.
        let rec = e.recall("raj", "where Raj works", 500, None).await.unwrap();
        assert!(!rec.iter().any(|r| r.node.id == a.id));
    }

    #[tokio::test]
    async fn scope_filters_keep_project_local_out_of_global() {
        let e = eng();
        e.add("proj", Kind::Fact, "project uses SQLite", AddOpts { scope_type: Some(ScopeType::Project), scope_id: Some("arh".into()), ..Default::default() }).await.unwrap();
        e.add("proj", Kind::Fact, "user is Raj", AddOpts { scope_type: Some(ScopeType::User), ..Default::default() }).await.unwrap();
        let proj = e.query("proj", None, None, Some(ScopeType::Project), 10).unwrap();
        assert_eq!(proj.len(), 1);
        assert!(proj[0].text.contains("SQLite"));
        let user = e.query("proj", None, None, Some(ScopeType::User), 10).unwrap();
        assert_eq!(user.len(), 1);
        // Namespace isolation still holds across projects.
        assert!(e.query("other", None, None, None, 10).unwrap().is_empty());
        let rec = e.recall("proj", "SQLite user", 500, Some(ScopeType::Project)).await.unwrap();
        assert!(rec.iter().all(|r| r.node.scope_type == ScopeType::Project));
    }

    #[tokio::test]
    async fn recall_respects_token_budget_and_gives_reasons() {
        let e = eng();
        for i in 0..10 {
            e.add("raj", Kind::Fact, &format!("Raj fact number {i} about the payments platform architecture"), AddOpts::default()).await.unwrap();
        }
        let full = e.recall("raj", "payments platform", 10_000, None).await.unwrap();
        let tiny = e.recall("raj", "payments platform", 30, None).await.unwrap();
        assert!(!full.is_empty());
        assert!(tiny.len() < full.len(), "budget trims the packet");
        let cost: usize = tiny.iter().map(|r| r.node.text.chars().count() / 4 + 8).sum();
        assert!(cost <= 30);
        assert!(tiny.iter().all(|r| !r.reason.is_empty()));
    }

    #[tokio::test]
    async fn deletion_cleans_graph_edges() {
        let e = eng();
        let a = e.add("raj", Kind::Fact, "anchor fact", AddOpts::default()).await.unwrap();
        let b = e.add("raj", Kind::Fact, "linked fact", AddOpts::default()).await.unwrap();
        e.relate(&a.id, &b.id, EdgeKind::Extends).unwrap();
        let before = e.stats("raj").unwrap()["edges"].as_i64().unwrap();
        e.forget(&a.id).unwrap();
        let after = e.stats("raj").unwrap()["edges"].as_i64().unwrap();
        assert!(after < before, "edge removed with node");
        assert!(e.get(&a.id).is_none());
        assert!(e.get(&b.id).unwrap().text.contains("linked"));
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn old_schema_db_migrates_with_defaults() {
        let dir = std::env::temp_dir().join(format!("arh_mem_mig_{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("memory.db");
        {
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE node (id TEXT PRIMARY KEY, ns TEXT NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL,
                    importance REAL DEFAULT 0.5, confidence REAL DEFAULT 1.0, significance REAL DEFAULT 0.5,
                    created_at INTEGER, updated_at INTEGER, expires_at INTEGER,
                    is_latest INTEGER DEFAULT 1, access_count INTEGER DEFAULT 0, emb BLOB);
                 CREATE VIRTUAL TABLE node_fts USING fts5(id UNINDEXED, text);
                 CREATE TABLE edge (src TEXT, dst TEXT, kind TEXT, created_at INTEGER, PRIMARY KEY(src,dst,kind));
                 CREATE TABLE profile (ns TEXT PRIMARY KEY, static_json TEXT, dynamic_text TEXT, updated_at INTEGER);
                 INSERT INTO node (id,ns,kind,text,created_at,updated_at,is_latest) VALUES ('old1','raj','fact','legacy fact',1,1,1);
                 INSERT INTO node (id,ns,kind,text,created_at,updated_at,is_latest) VALUES ('old2','raj','fact','superseded legacy',1,1,0);
                 INSERT INTO node_fts (id,text) VALUES ('old1','legacy fact'),('old2','superseded legacy');",
            ).unwrap();
        }
        let e = MemoryEngine::open(&db).unwrap();
        let n = e.get("old1").unwrap();
        assert_eq!(n.status, MemStatus::Inferred);
        assert_eq!(n.evidence_count, 1);
        assert_eq!(n.scope_type, ScopeType::Project);
        assert_eq!(e.get("old2").unwrap().status, MemStatus::Superseded, "backfill from is_latest");
        let hits = e.search("raj", "legacy", 5, false).await.unwrap();
        assert!(hits.iter().any(|h| h.node.id == "old1"));
        e.confirm("old1").unwrap();
        assert_eq!(e.get("old1").unwrap().status, MemStatus::Confirmed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Embedder that is "offline" until switched on, to test tagging and re-embedding.
    struct Flaky(std::sync::atomic::AtomicBool);
    #[async_trait::async_trait]
    impl Embedder for Flaky {
        async fn embed(&self, t: &str) -> Vec<f32> { self.embed_tagged(t, false).await.0 }
        fn id(&self) -> String { "fake:neural".into() }
        async fn embed_tagged(&self, t: &str, _q: bool) -> (Vec<f32>, String) {
            if self.0.load(std::sync::atomic::Ordering::Relaxed) { let mut v = hash_embed(t); v.reverse(); (v, self.id()) } else { (hash_embed(t), HASH_ID.into()) }
        }
    }

    #[tokio::test]
    async fn tags_mixed_vectors_and_reembeds() {
        let mut e = MemoryEngine::in_memory_with_embedder(Box::new(Flaky(false.into()))).unwrap();
        e.add("raj", Kind::Fact, "Raj is based in Dubai", AddOpts::default()).await.unwrap();
        let st = e.embedder_status().await;
        assert_eq!(st["stale"], 1, "offline write is lexical = stale: {st}");
        // still retrievable while mixed
        assert!(e.search("raj", "Dubai", 5, false).await.unwrap().iter().any(|h| h.node.text.contains("Dubai")));
        // neural comes back: re-embed upgrades it
        e.set_embedder(Box::new(Flaky(true.into())));
        let (done, stale) = e.reembed_stale(100).await.unwrap();
        assert_eq!((done, stale), (1, 0));
        assert!(e.search("raj", "Dubai", 5, false).await.unwrap().iter().any(|h| h.node.text.contains("Dubai")));
    }

    /// Real neural check; skipped when Ollama / nomic-embed-text is not available.
    #[tokio::test]
    async fn neural_semantic_recall() {
        let e = MemoryEngine::in_memory_with_embedder(Box::new(OllamaEmbedder::new("nomic-embed-text"))).unwrap();
        if e.embedder_status().await["neural"] != true { eprintln!("ollama offline: skipped"); return; }
        e.add("raj", Kind::Fact, "Raj is based in Dubai", AddOpts::default()).await.unwrap();
        e.add("raj", Kind::Fact, "The quarterly budget review is on Thursday", AddOpts::default()).await.unwrap();
        e.add("raj", Kind::Preference, "Prefers dark mode in every app", AddOpts::default()).await.unwrap();
        let hits = e.search("raj", "which city does he live in", 3, false).await.unwrap();
        assert!(hits[0].node.text.contains("Dubai"), "{hits:?}");
        let q = e.embed_query("which city does he live in").await;
        let near = e.embed_doc("Raj is based in Dubai").await;
        let far = e.embed_doc("Prefers dark mode in every app").await;
        let (a, b) = (MemoryEngine::score(&q, "", &near, ""), MemoryEngine::score(&q, "", &far, ""));
        eprintln!("calibrated near={a:.3} far={b:.3}");
        assert!(a > b + 0.1);
    }
}