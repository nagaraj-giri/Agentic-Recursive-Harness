//! Optional durable backend (cargo feature `sqlite`): FTS5 + temporal graph in one SQLite file.
#![cfg(feature = "sqlite")]

use super::{err, from_blob, to_blob, EdgeKind, Embedding, Graph, Kind, Node, Result};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub struct SqlGraph { conn: Mutex<Connection> }

impl SqlGraph {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        if let Some(p) = path.as_ref().parent() { let _ = std::fs::create_dir_all(p); }
        let conn = Connection::open(path).map_err(err)?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(err)?;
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
        ).map_err(err)?;
        // v2: remember which model produced each vector (older rows are NULL = unknown, treated as stale).
        let has_col = conn.prepare("SELECT emb_model FROM node LIMIT 0").is_ok();
        if !has_col { conn.execute_batch("ALTER TABLE node ADD COLUMN emb_model TEXT;").map_err(err)?; }
        conn.execute_batch(&format!("UPDATE node SET emb_model='{}' WHERE emb_model IS NULL AND length(emb)={};", super::HASH_ID, super::DIM * 4)).map_err(err)?;
        // v3 (spec v2 §3): provenance, evidence, lifecycle status, explicit scope — additive columns.
        if conn.prepare("SELECT status FROM node LIMIT 0").is_err() {
            conn.execute_batch(
                "ALTER TABLE node ADD COLUMN source TEXT;
                 ALTER TABLE node ADD COLUMN evidence_count INTEGER DEFAULT 1;
                 ALTER TABLE node ADD COLUMN status TEXT DEFAULT 'inferred';
                 ALTER TABLE node ADD COLUMN scope_type TEXT DEFAULT 'project';
                 ALTER TABLE node ADD COLUMN scope_id TEXT;
                 UPDATE node SET status='superseded' WHERE is_latest=0;
                 CREATE INDEX IF NOT EXISTS idx_node_scope ON node(ns, scope_type, status);",
            ).map_err(err)?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }
    fn c(&self) -> std::sync::MutexGuard<'_, Connection> { self.conn.lock().unwrap_or_else(|x| x.into_inner()) }
}

fn row_to_node(r: &rusqlite::Row) -> rusqlite::Result<Node> {
    Ok(Node {
        id: r.get(0)?, ns: r.get(1)?, kind: Kind::parse(&r.get::<_, String>(2)?), text: r.get(3)?,
        importance: r.get(4)?, confidence: r.get(5)?, significance: r.get(6)?,
        created_at: r.get(7)?, updated_at: r.get(8)?, expires_at: r.get(9)?,
        is_latest: r.get::<_, i64>(10)? == 1, access_count: r.get(11)?,
        source: r.get(12)?,
        evidence_count: r.get::<_, Option<i64>>(13)?.unwrap_or(1),
        status: super::MemStatus::parse(&r.get::<_, Option<String>>(14)?.unwrap_or_default()),
        scope_type: super::ScopeType::parse(&r.get::<_, Option<String>>(15)?.unwrap_or_default()),
        scope_id: r.get(16)?,
    })
}

const NODE_COLS: &str = "id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count,source,evidence_count,status,scope_type,scope_id";

impl Graph for SqlGraph {
    fn add_node(&self, n: &Node, emb: &Embedding) -> Result<()> {
        let conn = self.c();
        conn.execute(
            "INSERT INTO node (id,ns,kind,text,importance,confidence,significance,created_at,updated_at,expires_at,is_latest,access_count,emb,emb_model,source,evidence_count,status,scope_type,scope_id)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,1,0,?10,?11,?12,?13,?14,?15,?16)",
            params![n.id, n.ns, n.kind.as_str(), n.text, n.importance, n.confidence, n.significance, n.created_at, n.expires_at, to_blob(&emb.v), emb.model,
                n.source, n.evidence_count, n.status.as_str(), n.scope_type.as_str(), n.scope_id],
        ).map_err(err)?;
        conn.execute("INSERT INTO node_fts (id, text) VALUES (?1, ?2)", params![n.id, n.text]).map_err(err)?;
        Ok(())
    }
    fn get(&self, id: &str) -> Option<Node> {
        self.c().query_row(&format!("SELECT {NODE_COLS} FROM node WHERE id=?1"), params![id], row_to_node).ok()
    }
    fn set_not_latest(&self, id: &str) {
        let _ = self.c().execute("UPDATE node SET is_latest=0, status='superseded', updated_at=?2 WHERE id=?1", params![id, super::now_ms()]);
    }
    fn set_status(&self, id: &str, status: super::MemStatus) {
        let _ = self.c().execute("UPDATE node SET status=?2, updated_at=?3 WHERE id=?1", params![id, status.as_str(), super::now_ms()]);
    }
    fn set_confidence(&self, id: &str, confidence: f64) {
        let _ = self.c().execute("UPDATE node SET confidence=?2, updated_at=?3 WHERE id=?1", params![id, confidence.clamp(0.0, 1.0), super::now_ms()]);
    }
    fn bump_evidence(&self, id: &str) {
        let _ = self.c().execute("UPDATE node SET evidence_count=evidence_count+1, updated_at=?2 WHERE id=?1", params![id, super::now_ms()]);
    }
    fn list_filtered(&self, ns: &str, kind: Option<Kind>, status: Option<super::MemStatus>, scope: Option<super::ScopeType>, limit: usize) -> Vec<Node> {
        let conn = self.c();
        let now = super::now_ms();
        let kind_filter = kind.map(|k| format!(" AND kind='{}'", k.as_str())).unwrap_or_default();
        let status_filter = status.map(|s| format!(" AND status='{}'", s.as_str())).unwrap_or_default();
        let scope_filter = scope.map(|s| format!(" AND scope_type='{}'", s.as_str())).unwrap_or_default();
        let sql = format!("SELECT {NODE_COLS} FROM node WHERE ns=?1{kind_filter}{status_filter}{scope_filter} AND is_latest=1 AND (expires_at IS NULL OR expires_at>{now}) ORDER BY updated_at DESC LIMIT ?2");
        let Ok(mut st) = conn.prepare(&sql) else { return vec![] };
        let out = match st.query_map(params![ns, limit as i64], row_to_node) { Ok(rows) => rows.flatten().collect(), Err(_) => vec![] };
        out
    }
    fn relate(&self, src: &str, dst: &str, kind: EdgeKind) {
        let _ = self.c().execute("INSERT OR IGNORE INTO edge (src,dst,kind,created_at) VALUES (?1,?2,?3,?4)", params![src, dst, kind.as_str(), super::now_ms()]);
    }
    fn reinforce(&self, id: &str, amount: f64) {
        let _ = self.c().execute("UPDATE node SET importance=MIN(1.0, importance+?2), access_count=access_count+1, last_access=?3, updated_at=?3 WHERE id=?1", params![id, amount, super::now_ms()]);
    }
    fn live_nodes(&self, ns: &str, include_history: bool) -> Vec<(Node, Embedding)> {
        let conn = self.c();
        let latest_filter = if include_history { "" } else { " AND is_latest=1" };
        let now = super::now_ms();
        let live = format!(" AND (expires_at IS NULL OR expires_at > {now})");
        let sql = format!("SELECT {NODE_COLS},emb,emb_model FROM node WHERE ns=?1{latest_filter}{live}");
        let Ok(mut stmt) = conn.prepare(&sql) else { return vec![] };
        let rows = stmt.query_map(params![ns], |r| {
            let n = row_to_node(r)?;
            // NULL emb (legacy/corrupt rows) must not drop the node from retrieval — FTS still matches.
            let emb: Option<Vec<u8>> = r.get(17)?;
            let model: Option<String> = r.get(18)?;
            Ok((n, Embedding { v: emb.map(|b| from_blob(&b)).unwrap_or_default(), model: model.unwrap_or_default() }))
        });
        match rows { Ok(rows) => rows.flatten().collect(), Err(_) => vec![] }
    }
    fn fts_ranks(&self, query: &str) -> HashMap<String, f64> {
        let mut out = HashMap::new();
        let fts_q: String = query.split_whitespace().map(|w| format!("\"{}\"", w.replace('"', ""))).collect::<Vec<_>>().join(" OR ");
        if fts_q.trim().is_empty() { return out; }
        let conn = self.c();
        if let Ok(mut st) = conn.prepare("SELECT id, rank FROM node_fts WHERE node_fts MATCH ?1 ORDER BY rank LIMIT 40") {
            if let Ok(rows) = st.query_map(params![fts_q], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))) {
                for (i, kv) in rows.flatten().enumerate() { out.insert(kv.0, 1.0 / (1.0 + i as f64)); }
            }
        }
        out
    }
    fn bump_access(&self, id: &str) {
        let _ = self.c().execute("UPDATE node SET access_count=access_count+1, last_access=?2 WHERE id=?1", params![id, super::now_ms()]);
    }
    fn related(&self, id: &str) -> Vec<(String, EdgeKind, String)> {
        let conn = self.c();
        let mut out = vec![];
        if let Ok(mut es) = conn.prepare("SELECT e.kind, n.text FROM edge e JOIN node n ON n.id = CASE WHEN e.src=?1 THEN e.dst ELSE e.src END WHERE e.src=?1 OR e.dst=?1 LIMIT 6") {
            if let Ok(rows) = es.query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                for (k, other_text) in rows.flatten() {
                    out.push((k.clone(), EdgeKind::parse(&k), other_text));
                }
            }
        }
        out
    }
    fn list(&self, ns: &str, kind: Option<Kind>, limit: usize) -> Vec<Node> {
        let conn = self.c();
        let now = super::now_ms();
        let kind_filter = kind.map(|k| format!(" AND kind='{}'", k.as_str())).unwrap_or_default();
        let sql = format!("SELECT {NODE_COLS} FROM node WHERE ns=?1{kind_filter} AND is_latest=1 AND (expires_at IS NULL OR expires_at>{now}) ORDER BY updated_at DESC LIMIT ?2");
        let Ok(mut st) = conn.prepare(&sql) else { return vec![] };
        let out = match st.query_map(params![ns, limit as i64], row_to_node) { Ok(rows) => rows.flatten().collect(), Err(_) => vec![] };
        out
    }
    fn get_profile(&self, ns: &str) -> Option<String> {
        self.c().query_row("SELECT dynamic_text FROM profile WHERE ns=?1", params![ns], |r| r.get(0)).ok()
    }
    fn set_profile(&self, ns: &str, text: &str) {
        let _ = self.c().execute("INSERT INTO profile (ns,dynamic_text,updated_at) VALUES (?1,?2,?3) ON CONFLICT(ns) DO UPDATE SET dynamic_text=?2, updated_at=?3", params![ns, text, super::now_ms()]);
    }
    fn decay(&self, ns: &str) -> usize {
        let conn = self.c();
        let now = super::now_ms();
        let expired = conn.execute("DELETE FROM node WHERE ns=?1 AND expires_at IS NOT NULL AND expires_at < ?2", params![ns, now]).unwrap_or(0);
        let _ = conn.execute("UPDATE node SET significance = significance * 0.9 WHERE ns=?1 AND kind='episode' AND significance < 0.7", params![ns]);
        let decayed = conn.execute("DELETE FROM node WHERE ns=?1 AND kind='episode' AND significance < 0.05 AND updated_at < ?2", params![ns, now - 30 * 86_400_000]).unwrap_or(0);
        let _ = conn.execute_batch("DELETE FROM node_fts WHERE id NOT IN (SELECT id FROM node);");
        expired + decayed
    }
    fn forget(&self, id: &str) {
        let conn = self.c();
        let _ = conn.execute("DELETE FROM node WHERE id=?1", params![id]);
        let _ = conn.execute("DELETE FROM node_fts WHERE id=?1", params![id]);
        let _ = conn.execute("DELETE FROM edge WHERE src=?1 OR dst=?1", params![id]);
    }
    fn stats(&self, ns: &str) -> serde_json::Value {
        let conn = self.c();
        let count = |k: &str| -> i64 { conn.query_row(&format!("SELECT COUNT(*) FROM node WHERE ns=?1 AND kind='{k}' AND is_latest=1"), params![ns], |r| r.get(0)).unwrap_or(0) };
        let edges: i64 = conn.query_row("SELECT COUNT(*) FROM edge", [], |r| r.get(0)).unwrap_or(0);
        serde_json::json!({
            "facts": count("fact"), "preferences": count("preference"), "episodes": count("episode"), "shared": count("shared"), "edges": edges,
        })
    }
    fn stale_nodes(&self, want: &str, limit: usize) -> Vec<(String, String)> {
        let conn = self.c();
        let Ok(mut st) = conn.prepare("SELECT id, text FROM node WHERE emb_model IS NULL OR emb_model != ?1 LIMIT ?2") else { return vec![] };
        let out = match st.query_map(params![want, limit as i64], |r| Ok((r.get(0)?, r.get(1)?))) { Ok(rows) => rows.flatten().collect(), Err(_) => vec![] };
        out
    }
    fn set_emb(&self, id: &str, emb: &Embedding) {
        let _ = self.c().execute("UPDATE node SET emb=?2, emb_model=?3 WHERE id=?1", params![id, to_blob(&emb.v), emb.model]);
    }
    fn count_stale(&self, want: &str) -> usize {
        self.c().query_row("SELECT COUNT(*) FROM node WHERE emb_model IS NULL OR emb_model != ?1", params![want], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize
    }
    fn count_nodes(&self) -> usize {
        self.c().query_row("SELECT COUNT(*) FROM node", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize
    }
}