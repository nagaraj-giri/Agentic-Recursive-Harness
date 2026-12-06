//! # arh-memory — ARH's local-first memory engine
//!
//! A Supermemory-inspired temporal knowledge graph on SQLite, model-agnostic and offline:
//! - **Tiers**: working/session (caller-managed), episodic, semantic facts, preferences, profile, shared.
//! - **Graph edges**: `updates` (newer truth wins, history kept), `extends` (adds detail), `derives` (inferred).
//! - **Hybrid retrieval**: FTS5 keyword + cosine embeddings + graph traversal, reranked by importance/recency.
//! - **Lifecycle**: facts persist until updated, preferences strengthen with repetition, episodes decay,
//!   time-based expiry, noise filtering.
//!
//! Embeddings: neural by default (Ollama `nomic-embed-text`, with its query/document prefixes),
//! every vector tagged with the model that produced it. When Ollama is offline the engine falls back
//! to deterministic feature hashing, compares mixed vectors lexically, and `reembed_stale` upgrades
//! them once the neural model is back.

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

pub const DIM: usize = 256;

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
pub enum EdgeKind { Updates, Extends, Derives }
impl EdgeKind {
    pub fn as_str(&self) -> &'static str { match self { EdgeKind::Updates => "updates", EdgeKind::Extends => "extends", EdgeKind::Derives => "derives" } }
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub node: Node,
    pub score: f64,
    pub related: Vec<(String, EdgeKind, String)>, // (edge, kind, other node text)
}

#[derive(Debug, Clone, Default)]
pub struct AddOpts {
    pub importance: Option<f64>,
    pub significance: Option<f64>,
    pub confidence: Option<f64>,
    pub expires_at: Option<i64>,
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
fn to_blob(v: &[f32]) -> Vec<u8> { v.iter().flat_map(|f| f.to_le_bytes()).collect() }
fn from_blob(b: &[u8]) -> Vec<f32> { b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }

pub struct MemoryEngine {
    conn: Mutex<Connection>,
    embedder: Box<dyn Embedder>,
    /// Query-side cache: one chat turn embeds the same question for memory, lessons and skills.
    qcache: Mutex<std::collections::HashMap<String, Embedding>>,
}

impl MemoryEngine {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        Self::with_embedder(path, Box::new(HashEmbedder))
    }
    pub fn with_embedder(path: impl AsRef<Path>, embedder: Box<dyn Embedder>) -> rusqlite::Result<Self> {
        if let Some(p) = path.as_ref().parent() { let _ = std::fs::create_dir_all(p); }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS node (
                id TEXT PRIMARY KEY, ns TEXT NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL,
                importance REAL DEFAULT 0.5, confidence REAL DEFAULT 1.0, significance REAL DEFAULT 0.5,
                created_at INTEGER, updated_at INTEGER, expires_at INTEGER,
                is_latest INTEGER DEFAULT 1, access_count INTEGER DEFAULT 0, last_access INTEGER, emb BLOB);
             CREATE INDEX IF NOT EXISTS idx_node_ns ON node(ns, kind, is_latest);
             CREATE VIRTUAL TABLE IF NOT EXISTS node_fts USING fts5(id UNINDEXED, text);
             CREATE TABLE IF NOT EXISTS edge (src TEXT, dst TEXT, kind TEXT, created_at INTEGER, PRIMARY KEY(src,dst,kind));
             CREATE TABLE IF NOT EXISTS profile (ns TEXT PRIMARY KEY, static_json TEXT, dynamic_text TEXT, updated_at INTEGER);",
        )?;
        // v2: remember which model produced each vector (older rows are NULL = unknown, treated as stale).
        let has_col = conn.prepare("SELECT emb_model FROM node LIMIT 0").is_ok();
        if !has_col { conn.execute_batch("ALTER TABLE node ADD COLUMN emb_model TEXT;")?; }
        conn.execute_batch(&format!("UPDATE node SET emb_model='{HASH_ID}' WHERE emb_model IS NULL AND length(emb)={};", DIM * 4))?;
        Ok(Self { conn: Mutex::new(conn), embedder, qcache: Mutex::new(Default::default()) })
    }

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
    pub async fn reembed_stale(&self, limit: usize) -> rusqlite::Result<(usize, usize)> {
        let want = self.embedder.id();
        let todo: Vec<(String, String)> = {
            let conn = self.conn.lock().unwrap();
            let mut st = conn.prepare("SELECT id, text FROM node WHERE emb_model IS NULL OR emb_model != ?1 LIMIT ?2")?;
            let rows = st.query_map(params![want, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
            rows
        };
        let mut done = 0;
        for (id, text) in todo {
            let e = self.embed_doc(&text).await;
            if e.model != want { break; }
            let conn = self.conn.lock().unwrap();
            conn.execute("UPDATE node SET emb=?2, emb_model=?3 WHERE id=?1", params![id, to_blob(&e.v), e.model])?;
            done += 1;
        }
        let stale: i64 = self.conn.lock().unwrap().query_row("SELECT COUNT(*) FROM node WHERE emb_model IS NULL OR emb_model != ?1", params![want], |r| r.get(0))?;
        Ok((done, stale as usize))
    }

    /// Which embedder is active, whether the neural model answers, and how much is still lexical.
    pub async fn embedder_status(&self) -> serde_json::Value {
        let want = self.embedder.id();
        let probe = self.embedder.embed_tagged("status probe", true).await;
        let conn = self.conn.lock().unwrap();
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM node", [], |r| r.get(0)).unwrap_or(0);
        let stale: i64 = conn.query_row("SELECT COUNT(*) FROM node WHERE emb_model IS NULL OR emb_model != ?1", params![want], |r| r.get(0)).unwrap_or(0);
        serde_json::json!({
            "model": want, "neural": probe.1 == want && want != HASH_ID, "active": probe.1, "dims": probe.0.len(),
            "nodes": total, "stale": stale,
        })
    }

    pub async fn add(&self, ns: &str, kind: Kind, text: &str, opts: AddOpts) -> rusqlite::Result<Node> {
        let id = new_id("mem");
        let now = now_ms();
        let emb = self.embed_doc(text).await;
        let importance = opts.importance.unwrap_or(0.5);
        let significance = opts.significance.unwrap_or(if kind == Kind::Episode { 0.4 } else { 0.6 });
        let confidence = opts.confidence.unwrap_or(1.0);
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO node (id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count,emb,emb_model)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,1,0,?10,?11)",
            params![id, ns, kind.as_str(), text, importance, confidence, significance, now, opts.expires_at, to_blob(&emb.v), emb.model],
        )?;
        conn.execute("INSERT INTO node_fts (id, text) VALUES (?1, ?2)", params![id, text])?;
        Ok(Node { id, ns: ns.into(), kind, text: text.into(), importance, confidence, significance, created_at: now, updated_at: now, expires_at: opts.expires_at, is_latest: true, access_count: 0 })
    }

    pub fn relate(&self, src: &str, dst: &str, kind: EdgeKind) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("INSERT OR IGNORE INTO edge (src,dst,kind,created_at) VALUES (?1,?2,?3,?4)", params![src, dst, kind.as_str(), now_ms()])?;
        Ok(())
    }

    /// New fact supersedes an old one: mark old not-latest, add `updates` edge, keep history.
    pub async fn update_fact(&self, ns: &str, old_id: &str, new_text: &str, opts: AddOpts) -> rusqlite::Result<Node> {
        let new = self.add(ns, Kind::Fact, new_text, opts).await?;
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE node SET is_latest=0, updated_at=?2 WHERE id=?1", params![old_id, now_ms()])?;
        drop(conn);
        self.relate(&new.id, old_id, EdgeKind::Updates)?;
        Ok(new)
    }

    /// Strengthen a preference (repetition) or bump access.
    pub fn reinforce(&self, id: &str, amount: f64) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE node SET importance=MIN(1.0, importance+?2), access_count=access_count+1, last_access=?3, updated_at=?3 WHERE id=?1", params![id, amount, now_ms()])?;
        Ok(())
    }

    fn row_to_node(r: &rusqlite::Row) -> rusqlite::Result<Node> {
        Ok(Node {
            id: r.get(0)?, ns: r.get(1)?, kind: Kind::parse(&r.get::<_, String>(2)?), text: r.get(3)?,
            importance: r.get(4)?, confidence: r.get(5)?, significance: r.get(6)?,
            created_at: r.get(7)?, updated_at: r.get(8)?, expires_at: r.get(9)?,
            is_latest: r.get::<_, i64>(10)? == 1, access_count: r.get(11)?,
        })
    }

    pub fn get(&self, id: &str) -> Option<Node> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count FROM node WHERE id=?1", params![id], Self::row_to_node).ok()
    }

    /// Hybrid search: FTS5 + cosine + graph expansion, reranked. Returns latest facts by default.
    pub async fn search(&self, ns: &str, query: &str, limit: usize, include_history: bool) -> rusqlite::Result<Vec<SearchHit>> {
        let qemb = self.embed_query(query).await;
        let conn = self.conn.lock().unwrap();
        let latest_filter = if include_history { "" } else { " AND is_latest=1" };
        let now = now_ms();
        let live = format!(" AND (expires_at IS NULL OR expires_at > {now})");

        // FTS candidates
        let mut fts_scores: std::collections::HashMap<String, f64> = Default::default();
        let fts_q: String = query.split_whitespace().map(|w| format!("\"{}\"", w.replace('"', ""))).collect::<Vec<_>>().join(" OR ");
        if !fts_q.trim().is_empty() {
            if let Ok(mut st) = conn.prepare(&format!("SELECT id, rank FROM node_fts WHERE node_fts MATCH ?1 ORDER BY rank LIMIT 40")) {
                if let Ok(rows) = st.query_map(params![fts_q], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))) {
                    for (i, kv) in rows.flatten().enumerate() { fts_scores.insert(kv.0, 1.0 / (1.0 + i as f64)); }
                }
            }
        }

        // Vector candidates over live nodes in namespace
        let mut stmt = conn.prepare(&format!("SELECT id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count,emb,emb_model FROM node WHERE ns=?1{latest_filter}{live}"))?;
        let nodes: Vec<(Node, Embedding)> = stmt.query_map(params![ns], |r| {
            let n = Self::row_to_node(r)?;
            let emb: Vec<u8> = r.get(12)?;
            let model: Option<String> = r.get(13)?;
            Ok((n, Embedding { v: from_blob(&emb), model: model.unwrap_or_default() }))
        })?.flatten().collect();
        drop(stmt);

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
            let _ = conn.execute("UPDATE node SET access_count=access_count+1, last_access=?2 WHERE id=?1", params![n.id, now]);
            let mut related = vec![];
            if let Ok(mut es) = conn.prepare("SELECT e.kind, n.text FROM edge e JOIN node n ON n.id = CASE WHEN e.src=?1 THEN e.dst ELSE e.src END WHERE e.src=?1 OR e.dst=?1 LIMIT 6") {
                if let Ok(rows) = es.query_map(params![n.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    for (k, other_text) in rows.flatten() {
                        related.push((k.clone(), match k.as_str() { "updates" => EdgeKind::Updates, "derives" => EdgeKind::Derives, _ => EdgeKind::Extends }, other_text));
                    }
                }
            }
            hits.push(SearchHit { node: n, score, related });
        }
        Ok(hits)
    }

    pub fn list(&self, ns: &str, kind: Option<Kind>, limit: usize) -> rusqlite::Result<Vec<Node>> {
        let conn = self.conn.lock().unwrap();
        let now = now_ms();
        let (sql, use_kind) = match kind {
            Some(k) => (format!("SELECT id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count FROM node WHERE ns=?1 AND kind='{}' AND is_latest=1 AND (expires_at IS NULL OR expires_at>{now}) ORDER BY updated_at DESC LIMIT ?2", k.as_str()), true),
            None => (format!("SELECT id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count FROM node WHERE ns=?1 AND is_latest=1 AND (expires_at IS NULL OR expires_at>{now}) ORDER BY updated_at DESC LIMIT ?2"), false),
        };
        let _ = use_kind;
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![ns, limit as i64], Self::row_to_node)?.flatten().collect();
        Ok(rows)
    }

    /// Always-on user profile: static facts + a dynamic summary of top memories.
    pub fn profile(&self, ns: &str) -> rusqlite::Result<String> {
        let conn = self.conn.lock().unwrap();
        let cached: Option<String> = conn.query_row("SELECT dynamic_text FROM profile WHERE ns=?1", params![ns], |r| r.get(0)).ok();
        drop(conn);
        if let Some(t) = cached { if !t.is_empty() { return Ok(t); } }
        self.rebuild_profile(ns)
    }

    pub fn rebuild_profile(&self, ns: &str) -> rusqlite::Result<String> {
        let facts = self.list(ns, Some(Kind::Fact), 12)?;
        let prefs = self.list(ns, Some(Kind::Preference), 8)?;
        let mut lines = vec![];
        if !facts.is_empty() { lines.push("Facts:".to_string()); for f in &facts { lines.push(format!("- {}", f.text)); } }
        if !prefs.is_empty() { lines.push("Preferences:".to_string()); for p in &prefs { lines.push(format!("- {}", p.text)); } }
        let text = lines.join("\n");
        let conn = self.conn.lock().unwrap();
        conn.execute("INSERT INTO profile (ns,dynamic_text,updated_at) VALUES (?1,?2,?3) ON CONFLICT(ns) DO UPDATE SET dynamic_text=?2, updated_at=?3", params![ns, text, now_ms()])?;
        Ok(text)
    }

    /// Forget expired + decay low-significance episodes. Returns count removed.
    pub fn decay(&self, ns: &str) -> rusqlite::Result<usize> {
        let conn = self.conn.lock().unwrap();
        let now = now_ms();
        let expired = conn.execute("DELETE FROM node WHERE ns=?1 AND expires_at IS NOT NULL AND expires_at < ?2", params![ns, now])?;
        // decay episodes: reduce significance; delete when negligible and old
        conn.execute("UPDATE node SET significance = significance * 0.9 WHERE ns=?1 AND kind='episode' AND significance < 0.7", params![ns])?;
        let decayed = conn.execute("DELETE FROM node WHERE ns=?1 AND kind='episode' AND significance < 0.05 AND updated_at < ?2", params![ns, now - 30 * 86_400_000])?;
        // clean orphan fts rows
        conn.execute_batch("DELETE FROM node_fts WHERE id NOT IN (SELECT id FROM node);")?;
        Ok(expired + decayed)
    }

    pub fn forget(&self, id: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM node WHERE id=?1", params![id])?;
        conn.execute("DELETE FROM node_fts WHERE id=?1", params![id])?;
        conn.execute("DELETE FROM edge WHERE src=?1 OR dst=?1", params![id])?;
        Ok(())
    }

    pub fn stats(&self, ns: &str) -> rusqlite::Result<serde_json::Value> {
        let conn = self.conn.lock().unwrap();
        let count = |k: &str| -> i64 { conn.query_row(&format!("SELECT COUNT(*) FROM node WHERE ns=?1 AND kind='{k}' AND is_latest=1"), params![ns], |r| r.get(0)).unwrap_or(0) };
        let edges: i64 = conn.query_row("SELECT COUNT(*) FROM edge", [], |r| r.get(0)).unwrap_or(0);
        Ok(serde_json::json!({
            "facts": count("fact"), "preferences": count("preference"), "episodes": count("episode"), "shared": count("shared"), "edges": edges,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eng() -> MemoryEngine {
        MemoryEngine::open(std::env::temp_dir().join(format!("arh-mem-{}.db", new_id("t")))).unwrap()
    }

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
        let e = MemoryEngine::with_embedder(std::env::temp_dir().join(format!("arh-mem-{}.db", new_id("t"))), Box::new(Flaky(false.into()))).unwrap();
        e.add("raj", Kind::Fact, "Raj is based in Dubai", AddOpts::default()).await.unwrap();
        let st = e.embedder_status().await;
        assert_eq!(st["stale"], 1, "offline write is lexical = stale: {st}");
        // still retrievable while mixed
        assert!(e.search("raj", "Dubai", 5, false).await.unwrap().iter().any(|h| h.node.text.contains("Dubai")));
        // neural comes back: re-embed upgrades it
        let flaky = Flaky(true.into());
        let e2 = MemoryEngine { conn: e.conn, embedder: Box::new(flaky), qcache: Default::default() };
        let (done, stale) = e2.reembed_stale(100).await.unwrap();
        assert_eq!((done, stale), (1, 0));
        assert!(e2.search("raj", "Dubai", 5, false).await.unwrap().iter().any(|h| h.node.text.contains("Dubai")));
    }

    /// Real neural check; skipped when Ollama / nomic-embed-text is not available.
    #[tokio::test]
    async fn neural_semantic_recall() {
        let e = MemoryEngine::with_embedder(std::env::temp_dir().join(format!("arh-mem-{}.db", new_id("t"))), Box::new(OllamaEmbedder::new("nomic-embed-text"))).unwrap();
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
