//! In-memory temporal graph: same lifecycle and retrieval semantics as the SQLite backend,
//! with keyword matching in place of FTS5. Used for `--no-persist` sessions and as the
//! fallback in builds without the `sqlite` feature. No database, no dependencies.

use super::{EdgeKind, Embedding, Graph, Kind, Node, Result};
use std::collections::HashMap;
use std::sync::Mutex;

struct Stored { n: Node, emb: Embedding }

#[derive(Default)]
struct State {
    nodes: HashMap<String, Stored>,
    edges: Vec<(String, String, EdgeKind)>,
    profiles: HashMap<String, String>,
}

pub struct MemGraph { s: Mutex<State> }

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

impl MemGraph {
    pub fn new() -> Self { Self { s: Mutex::new(State::default()) } }
    fn st(&self) -> std::sync::MutexGuard<'_, State> { self.s.lock().unwrap_or_else(|x| x.into_inner()) }
}

impl Graph for MemGraph {
    fn add_node(&self, n: &Node, emb: &Embedding) -> Result<()> {
        self.st().nodes.insert(n.id.clone(), Stored { n: n.clone(), emb: emb.clone() });
        Ok(())
    }
    fn get(&self, id: &str) -> Option<Node> { self.st().nodes.get(id).map(|s| s.n.clone()) }
    fn set_not_latest(&self, id: &str) {
        if let Some(s) = self.st().nodes.get_mut(id) { s.n.is_latest = false; s.n.status = super::MemStatus::Superseded; s.n.updated_at = super::now_ms(); }
    }
    fn set_status(&self, id: &str, status: super::MemStatus) {
        if let Some(s) = self.st().nodes.get_mut(id) { s.n.status = status; s.n.updated_at = super::now_ms(); }
    }
    fn set_confidence(&self, id: &str, confidence: f64) {
        if let Some(s) = self.st().nodes.get_mut(id) { s.n.confidence = confidence.clamp(0.0, 1.0); s.n.updated_at = super::now_ms(); }
    }
    fn bump_evidence(&self, id: &str) {
        if let Some(s) = self.st().nodes.get_mut(id) { s.n.evidence_count += 1; s.n.updated_at = super::now_ms(); }
    }
    fn list_filtered(&self, ns: &str, kind: Option<Kind>, status: Option<super::MemStatus>, scope: Option<super::ScopeType>, limit: usize) -> Vec<Node> {
        let now = super::now_ms();
        let s = self.st();
        let mut v: Vec<&Node> = s.nodes.values().map(|s| &s.n)
            .filter(|n| n.ns == ns && n.is_latest && kind.is_none_or(|k| n.kind == k)
                && status.is_none_or(|st| n.status == st) && scope.is_none_or(|sc| n.scope_type == sc)
                && n.expires_at.is_none_or(|e| e > now))
            .collect();
        v.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        v.into_iter().take(limit).cloned().collect()
    }
    fn relate(&self, src: &str, dst: &str, kind: EdgeKind) {
        let mut s = self.st();
        if !s.edges.iter().any(|(a, b, k)| a == src && b == dst && *k == kind) {
            s.edges.push((src.into(), dst.into(), kind));
        }
    }
    fn reinforce(&self, id: &str, amount: f64) {
        if let Some(s) = self.st().nodes.get_mut(id) {
            let now = super::now_ms();
            s.n.importance = (s.n.importance + amount).min(1.0);
            s.n.access_count += 1;
            s.n.updated_at = now;
        }
    }
    fn live_nodes(&self, ns: &str, include_history: bool) -> Vec<(Node, Embedding)> {
        let now = super::now_ms();
        self.st().nodes.values()
            .filter(|s| s.n.ns == ns && (include_history || s.n.is_latest) && s.n.expires_at.is_none_or(|e| e > now))
            .map(|s| (s.n.clone(), s.emb.clone())).collect()
    }
    fn fts_ranks(&self, query: &str) -> HashMap<String, f64> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.replace('"', "").to_lowercase()).filter(|w| !w.is_empty()).collect();
        let mut out = HashMap::new();
        if words.is_empty() { return out; }
        let s = self.st();
        let mut scored: Vec<(usize, usize, i64, &str)> = s.nodes.values().filter_map(|st| {
            let toks = tokens(&st.n.text);
            let hits = words.iter().filter(|w| toks.contains(w)).count();
            if hits == 0 { None } else { Some((hits, toks.len(), st.n.updated_at, st.n.id.as_str())) }
        }).collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)));
        for (i, (_, _, _, id)) in scored.into_iter().take(40).enumerate() {
            out.insert(id.to_string(), 1.0 / (1.0 + i as f64));
        }
        out
    }
    fn bump_access(&self, id: &str) {
        if let Some(s) = self.st().nodes.get_mut(id) { s.n.access_count += 1; }
    }
    fn related(&self, id: &str) -> Vec<(String, EdgeKind, String)> {
        let s = self.st();
        let mut out = vec![];
        for (src, dst, kind) in &s.edges {
            if src != id && dst != id { continue; }
            let other = if src == id { dst } else { src };
            if let Some(st) = s.nodes.get(other) {
                out.push((kind.as_str().to_string(), *kind, st.n.text.clone()));
                if out.len() >= 6 { break; }
            }
        }
        out
    }
    fn list(&self, ns: &str, kind: Option<Kind>, limit: usize) -> Vec<Node> {
        let now = super::now_ms();
        let s = self.st();
        let mut v: Vec<&Node> = s.nodes.values().map(|s| &s.n)
            .filter(|n| n.ns == ns && n.is_latest && kind.is_none_or(|k| n.kind == k) && n.expires_at.is_none_or(|e| e > now))
            .collect();
        v.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        v.into_iter().take(limit).cloned().collect()
    }
    fn get_profile(&self, ns: &str) -> Option<String> { self.st().profiles.get(ns).cloned() }
    fn set_profile(&self, ns: &str, text: &str) { self.st().profiles.insert(ns.into(), text.into()); }
    fn decay(&self, ns: &str) -> usize {
        let now = super::now_ms();
        let mut s = self.st();
        let expired: Vec<String> = s.nodes.values().filter(|st| st.n.ns == ns && st.n.expires_at.is_some_and(|e| e < now)).map(|st| st.n.id.clone()).collect();
        for id in &expired { s.nodes.remove(id); }
        for st in s.nodes.values_mut() {
            if st.n.ns == ns && st.n.kind == Kind::Episode && st.n.significance < 0.7 { st.n.significance *= 0.9; }
        }
        let decayed: Vec<String> = s.nodes.values().filter(|st| st.n.ns == ns && st.n.kind == Kind::Episode && st.n.significance < 0.05 && st.n.updated_at < now - 30 * 86_400_000).map(|st| st.n.id.clone()).collect();
        for id in &decayed { s.nodes.remove(id); }
        expired.len() + decayed.len()
    }
    fn forget(&self, id: &str) {
        let mut s = self.st();
        s.nodes.remove(id);
        s.edges.retain(|(a, b, _)| a != id && b != id);
    }
    fn stats(&self, ns: &str) -> serde_json::Value {
        let s = self.st();
        let count = |k: Kind| s.nodes.values().filter(|st| st.n.ns == ns && st.n.kind == k && st.n.is_latest).count();
        serde_json::json!({
            "facts": count(Kind::Fact), "preferences": count(Kind::Preference), "episodes": count(Kind::Episode), "shared": count(Kind::Shared), "edges": s.edges.len(),
        })
    }
    fn stale_nodes(&self, want: &str, limit: usize) -> Vec<(String, String)> {
        self.st().nodes.values().filter(|st| st.emb.model != want).take(limit).map(|st| (st.n.id.clone(), st.n.text.clone())).collect()
    }
    fn set_emb(&self, id: &str, emb: &Embedding) {
        if let Some(st) = self.st().nodes.get_mut(id) { st.emb = emb.clone(); }
    }
    fn count_stale(&self, want: &str) -> usize { self.st().nodes.values().filter(|st| st.emb.model != want).count() }
    fn count_nodes(&self) -> usize { self.st().nodes.len() }
}