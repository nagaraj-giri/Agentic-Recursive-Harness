//! Spaces: Claude-style projects with ClickUp-style folders.
//! A space has a name, description, goal, an instructions file and context files. Inside it, items live
//! at the root or in (nested) folders: docs, notes, sheets, artifacts, live artifacts and tasks (with subtasks).
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Spaces {
    db: Mutex<Connection>,
    files_dir: PathBuf,
}

pub const KINDS: &[&str] = &["folder", "doc", "note", "sheet", "artifact", "live", "task", "opportunity"];
const MAX_TEXT: usize = 2_000_000;

fn now() -> i64 { osar_core::now_ms() }
fn clean(s: &str, max: usize) -> String { s.trim().chars().take(max).collect() }
fn err(e: impl std::fmt::Display) -> String { e.to_string() }

impl Spaces {
    pub fn open(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir.join("space-files")).map_err(err)?;
        let c = Connection::open(dir.join("spaces.db")).map_err(err)?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS space(
               id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL DEFAULT '', goal TEXT NOT NULL DEFAULT '',
               instructions TEXT NOT NULL DEFAULT '', icon TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS node(
               id TEXT PRIMARY KEY, space_id TEXT NOT NULL REFERENCES space(id) ON DELETE CASCADE,
               parent_id TEXT REFERENCES node(id) ON DELETE CASCADE,
               kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT '', priority TEXT NOT NULL DEFAULT '', start_on TEXT NOT NULL DEFAULT '', due_on TEXT NOT NULL DEFAULT '',
               sort REAL NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS node_space ON node(space_id, parent_id);
             CREATE TABLE IF NOT EXISTS space_file(
               id TEXT PRIMARY KEY, space_id TEXT NOT NULL REFERENCES space(id) ON DELETE CASCADE,
               kind TEXT NOT NULL, name TEXT NOT NULL, path TEXT NOT NULL, bytes INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
             -- chats: thread meta in columns, the full thread (messages, context) as JSON. space_id is a soft link:
             -- deleting a space sets it NULL so the chat falls back to Home.
             CREATE TABLE IF NOT EXISTS chat(
               id TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT '', space_id TEXT, data TEXT NOT NULL,
               created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS chat_updated ON chat(updated_at DESC);
             -- scheduled agent runs. rule: 'daily HH:MM' (local time) | 'every N' (minutes).
             CREATE TABLE IF NOT EXISTS schedule(
               id TEXT PRIMARY KEY, space_id TEXT, title TEXT NOT NULL, prompt TEXT NOT NULL, rule TEXT NOT NULL,
               enabled INTEGER NOT NULL DEFAULT 1, next_run INTEGER NOT NULL, last_run INTEGER, last_status TEXT NOT NULL DEFAULT '',
               last_job TEXT NOT NULL DEFAULT '', runs INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             -- per-space MCP server enablement & tool risk overrides
             CREATE TABLE IF NOT EXISTS space_mcp(
               space_id TEXT NOT NULL REFERENCES space(id) ON DELETE CASCADE,
               server_name TEXT NOT NULL,
               enabled INTEGER NOT NULL DEFAULT 1,
               risk_overrides TEXT NOT NULL DEFAULT '{}',
               PRIMARY KEY(space_id, server_name));
             -- proactive inbox proposals (2-stage safe triage queue)
             CREATE TABLE IF NOT EXISTS proactive_item(
               id TEXT PRIMARY KEY,
               pack TEXT NOT NULL,
               space_id TEXT,
               title TEXT NOT NULL,
               summary TEXT NOT NULL DEFAULT '',
               proposed_prompt TEXT NOT NULL DEFAULT '',
               priority TEXT NOT NULL DEFAULT 'medium',
               status TEXT NOT NULL DEFAULT 'pending',
               dedupe_key TEXT NOT NULL DEFAULT '',
               created_at INTEGER NOT NULL,
               decided_at INTEGER);
             CREATE INDEX IF NOT EXISTS ix_proactive_status ON proactive_item(status, created_at DESC);",
        ).map_err(err)?;
        Ok(Spaces { db: Mutex::new(c), files_dir: dir.join("space-files") })
    }
    fn db(&self) -> std::sync::MutexGuard<'_, Connection> { self.db.lock().unwrap_or_else(|e| e.into_inner()) }

    pub fn list(&self) -> Result<Value, String> {
        let c = self.db();
        let mut st = c.prepare("SELECT s.id, s.name, s.description, s.goal, s.icon, s.updated_at,
              (SELECT COUNT(*) FROM node n WHERE n.space_id=s.id AND n.kind!='folder') FROM space s ORDER BY s.updated_at DESC").map_err(err)?;
        let v: Vec<Value> = st.query_map([], |r| Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?,
            "goal": r.get::<_, String>(3)?, "icon": r.get::<_, String>(4)?, "updated_at": r.get::<_, i64>(5)?, "items": r.get::<_, i64>(6)?})))
            .map_err(err)?.filter_map(|x| x.ok()).collect();
        Ok(json!(v))
    }

    pub fn get(&self, id: &str) -> Result<Value, String> {
        let c = self.db();
        let space = c.query_row("SELECT id, name, description, goal, instructions, icon, created_at, updated_at FROM space WHERE id=?1", [id], |r| Ok(json!({
            "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "goal": r.get::<_, String>(3)?,
            "instructions": r.get::<_, String>(4)?, "icon": r.get::<_, String>(5)?, "created_at": r.get::<_, i64>(6)?, "updated_at": r.get::<_, i64>(7)?})))
            .optional().map_err(err)?.ok_or("space not found")?;
        // tree without bodies (bodies load on open)
        let mut st = c.prepare("SELECT id, parent_id, kind, title, status, priority, start_on, due_on, sort, updated_at, length(body) FROM node WHERE space_id=?1 ORDER BY sort, created_at").map_err(err)?;
        let nodes: Vec<Value> = st.query_map([id], |r| Ok(json!({"id": r.get::<_, String>(0)?, "parent_id": r.get::<_, Option<String>>(1)?, "kind": r.get::<_, String>(2)?,
            "title": r.get::<_, String>(3)?, "status": r.get::<_, String>(4)?, "priority": r.get::<_, String>(5)?, "start_on": r.get::<_, String>(6)?,
            "due_on": r.get::<_, String>(7)?, "sort": r.get::<_, f64>(8)?, "updated_at": r.get::<_, i64>(9)?, "size": r.get::<_, i64>(10)?})))
            .map_err(err)?.filter_map(|x| x.ok()).collect();
        let mut st = c.prepare("SELECT id, kind, name, path, bytes, created_at FROM space_file WHERE space_id=?1 ORDER BY created_at").map_err(err)?;
        let files: Vec<Value> = st.query_map([id], |r| Ok(json!({"id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?,
            "path": r.get::<_, String>(3)?, "bytes": r.get::<_, i64>(4)?, "created_at": r.get::<_, i64>(5)?})))
            .map_err(err)?.filter_map(|x| x.ok()).collect();
        Ok(json!({"space": space, "nodes": nodes, "files": files}))
    }

    pub fn save(&self, v: &Value) -> Result<Value, String> {
        let name = clean(v["name"].as_str().unwrap_or(""), 120);
        if name.is_empty() { return Err("Give the space a name.".into()); }
        let (desc, goal, instr, icon) = (clean(v["description"].as_str().unwrap_or(""), 4000), clean(v["goal"].as_str().unwrap_or(""), 4000),
            clean(v["instructions"].as_str().unwrap_or(""), 100_000), clean(v["icon"].as_str().unwrap_or(""), 16));
        let c = self.db();
        let id = match v["id"].as_str().filter(|s| !s.is_empty()) {
            Some(id) => {
                let n = c.execute("UPDATE space SET name=?2, description=?3, goal=?4, instructions=?5, icon=?6, updated_at=?7 WHERE id=?1",
                    params![id, name, desc, goal, instr, icon, now()]).map_err(err)?;
                if n == 0 { return Err("space not found".into()); }
                id.to_string()
            }
            None => {
                let id = osar_core::new_id("spc");
                c.execute("INSERT INTO space(id, name, description, goal, instructions, icon, created_at, updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)",
                    params![id, name, desc, goal, instr, icon, now()]).map_err(err)?;
                id
            }
        };
        Ok(json!({"id": id}))
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        {
            let c = self.db();
            c.execute("DELETE FROM space WHERE id=?1", [id]).map_err(err)?;
            // chats and schedules outlive their space: back to Home / unscoped, schedules paused
            c.execute("UPDATE chat SET space_id=NULL WHERE space_id=?1", [id]).map_err(err)?;
            c.execute("UPDATE schedule SET space_id=NULL, enabled=0 WHERE space_id=?1", [id]).map_err(err)?;
        }
        let _ = std::fs::remove_dir_all(self.files_dir.join(safe_seg(id)));
        Ok(())
    }

    // ------------------------------------------------------------------ chats

    /// All chats, newest first, as the UI's thread objects (space link from the column wins over the JSON).
    pub fn chat_all(&self) -> Result<Value, String> {
        let c = self.db();
        let mut st = c.prepare("SELECT data, space_id, title FROM chat ORDER BY updated_at DESC").map_err(err)?;
        let v: Vec<Value> = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?)))
            .map_err(err)?.filter_map(|x| x.ok())
            .filter_map(|(d, sp, title)| {
                let mut t: Value = serde_json::from_str(&d).ok()?;
                t["spaceId"] = sp.map(Value::String).unwrap_or(Value::Null);
                if !title.is_empty() { t["title"] = Value::String(title); }
                Some(t)
            }).collect();
        Ok(json!(v))
    }

    /// Insert or replace whole threads (the UI sends only the ones that changed).
    pub fn chat_upsert(&self, threads: &[Value]) -> Result<usize, String> {
        let mut c = self.db();
        let tx = c.transaction().map_err(err)?;
        let mut n = 0;
        for t in threads {
            let id = t["id"].as_str().unwrap_or("");
            if id.is_empty() || id.len() > 120 { continue; }
            let data = serde_json::to_string(t).map_err(err)?;
            if data.len() > 20 * MAX_TEXT { continue; }
            let title = clean(t["title"].as_str().unwrap_or(""), 200);
            let space = t["spaceId"].as_str().filter(|s| !s.is_empty());
            tx.execute("INSERT INTO chat(id, title, space_id, data, created_at, updated_at) VALUES(?1,?2,?3,?4,?5,?5)
                        ON CONFLICT(id) DO UPDATE SET title=?2, space_id=?3, data=?4, updated_at=?5",
                params![id, title, space, data, now()]).map_err(err)?;
            n += 1;
        }
        tx.commit().map_err(err)?;
        Ok(n)
    }

    pub fn chat_delete(&self, ids: &[String]) -> Result<usize, String> {
        let c = self.db();
        let mut n = 0;
        for id in ids { n += c.execute("DELETE FROM chat WHERE id=?1", [id]).map_err(err)?; }
        Ok(n)
    }

    pub fn chat_count(&self) -> i64 { self.db().query_row("SELECT COUNT(*) FROM chat", [], |r| r.get(0)).unwrap_or(0) }

    /// Recent user prompts from persisted chats (for behavior-based proactive suggestions).
    pub fn recent_user_prompts(&self, limit: usize) -> Vec<(Option<String>, String)> {
        let c = self.db();
        let Ok(mut st) = c.prepare("SELECT space_id, data FROM chat ORDER BY updated_at DESC LIMIT ?1") else { return vec![] };
        let mut out = vec![];
        let Ok(rows) = st.query_map([limit.min(200) as i64], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?))) else { return vec![] };
        for row in rows.flatten() {
            let (sid, data) = row;
            if let Ok(v) = serde_json::from_str::<Value>(&data) {
                if let Some(msgs) = v["messages"].as_array() {
                    for m in msgs {
                        if m["sender"].as_str().unwrap_or("") == "user" {
                            let text = m["text"].as_str().or_else(|| m["content"].as_str()).unwrap_or("").trim();
                            if text.len() >= 18 && text.len() <= 500 {
                                out.push((sid.clone(), text.to_string()));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    // ------------------------------------------------------------------ schedules

    pub fn schedule_list(&self) -> Result<Value, String> {
        let c = self.db();
        let mut st = c.prepare("SELECT id, space_id, title, prompt, rule, enabled, next_run, last_run, last_status, last_job, runs, created_at FROM schedule ORDER BY created_at DESC").map_err(err)?;
        let v: Vec<Value> = st.query_map([], |r| Ok(json!({
            "id": r.get::<_, String>(0)?, "space_id": r.get::<_, Option<String>>(1)?, "title": r.get::<_, String>(2)?, "prompt": r.get::<_, String>(3)?,
            "rule": r.get::<_, String>(4)?, "enabled": r.get::<_, i64>(5)? != 0, "next_run": r.get::<_, i64>(6)?, "last_run": r.get::<_, Option<i64>>(7)?,
            "last_status": r.get::<_, String>(8)?, "last_job": r.get::<_, String>(9)?, "runs": r.get::<_, i64>(10)?, "created_at": r.get::<_, i64>(11)?})))
            .map_err(err)?.filter_map(|x| x.ok()).collect();
        Ok(json!(v))
    }

    /// Create or update. `next_run` is computed by the caller from the rule.
    pub fn schedule_save(&self, v: &Value, next_run: i64) -> Result<Value, String> {
        let title = clean(v["title"].as_str().unwrap_or(""), 200);
        let prompt = clean(v["prompt"].as_str().unwrap_or(""), 20_000);
        let rule = clean(v["rule"].as_str().unwrap_or(""), 40);
        if title.is_empty() || prompt.is_empty() { return Err("A schedule needs a title and what to do.".into()); }
        let space = v["space_id"].as_str().filter(|s| !s.is_empty());
        let enabled = v["enabled"].as_bool().unwrap_or(true) as i64;
        let c = self.db();
        let id = match v["id"].as_str().filter(|s| !s.is_empty()) {
            Some(id) => {
                let n = c.execute("UPDATE schedule SET space_id=?2, title=?3, prompt=?4, rule=?5, enabled=?6, next_run=?7, updated_at=?8 WHERE id=?1",
                    params![id, space, title, prompt, rule, enabled, next_run, now()]).map_err(err)?;
                if n == 0 { return Err("schedule not found".into()); }
                id.to_string()
            }
            None => {
                let id = osar_core::new_id("sch");
                c.execute("INSERT INTO schedule(id, space_id, title, prompt, rule, enabled, next_run, created_at, updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8)",
                    params![id, space, title, prompt, rule, enabled, next_run, now()]).map_err(err)?;
                id
            }
        };
        Ok(json!({"id": id}))
    }

    pub fn schedule_delete(&self, id: &str) -> Result<(), String> {
        self.db().execute("DELETE FROM schedule WHERE id=?1", [id]).map_err(err)?; Ok(())
    }

    /// Enabled schedules whose time has come: (id, space_id, title, prompt, rule).
    pub fn schedule_due(&self, at: i64) -> Vec<(String, Option<String>, String, String, String)> {
        let c = self.db();
        let Ok(mut st) = c.prepare("SELECT id, space_id, title, prompt, rule FROM schedule WHERE enabled=1 AND next_run<=?1") else { return vec![] };
        st.query_map([at], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map(|it| it.filter_map(|x| x.ok()).collect()).unwrap_or_default()
    }

    /// Record a run and move the schedule to its next slot (missed slots collapse into this one run).
    pub fn schedule_mark(&self, id: &str, status: &str, job: &str, next_run: i64) {
        let _ = self.db().execute("UPDATE schedule SET last_run=?2, last_status=?3, last_job=?4, runs=runs+1, next_run=?5 WHERE id=?1",
            params![id, now(), status, job, next_run]);
    }

    /// (last_status, last_job) of a schedule, used to avoid stacking runs.
    pub fn schedule_last(&self, id: &str) -> (String, String) {
        self.db().query_row("SELECT last_status, last_job FROM schedule WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or_default()
    }

    pub fn schedule_force_due(&self, id: &str) -> Result<(), String> {
        let n = self.db().execute("UPDATE schedule SET next_run=0 WHERE id=?1", [id]).map_err(err)?;
        if n == 0 { Err("schedule not found".into()) } else { Ok(()) }
    }

    pub fn schedule_set_next(&self, id: &str, next_run: i64) {
        let _ = self.db().execute("UPDATE schedule SET next_run=?2 WHERE id=?1", params![id, next_run]);
    }

    pub fn schedule_status(&self, job: &str, status: &str) {
        let _ = self.db().execute("UPDATE schedule SET last_status=?2 WHERE last_job=?1", params![job, status]);
    }

    // ------------------------------------------------------------------ per-space MCP overrides

    pub fn space_mcp_list(&self, space_id: &str) -> Result<Value, String> {
        let c = self.db();
        let mut st = c.prepare("SELECT server_name, enabled, risk_overrides FROM space_mcp WHERE space_id=?1 ORDER BY server_name").map_err(err)?;
        let v: Vec<Value> = st.query_map([space_id], |r| Ok(json!({
            "server_name": r.get::<_, String>(0)?,
            "enabled": r.get::<_, i64>(1)? != 0,
            "risk_overrides": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or(json!({})),
        }))).map_err(err)?.filter_map(|x| x.ok()).collect();
        Ok(json!(v))
    }

    pub fn space_mcp_set(&self, space_id: &str, server_name: &str, enabled: bool, risk_overrides: &Value) -> Result<(), String> {
        self.db().execute(
            "INSERT INTO space_mcp(space_id, server_name, enabled, risk_overrides) VALUES(?1,?2,?3,?4)
             ON CONFLICT(space_id, server_name) DO UPDATE SET enabled=?3, risk_overrides=?4",
            params![space_id, server_name, enabled as i64, risk_overrides.to_string()],
        ).map_err(err)?;
        Ok(())
    }

    // ------------------------------------------------------------------ proactive inbox

    pub fn proactive_list(&self, status: Option<&str>, limit: u32) -> Result<Value, String> {
        let c = self.db();
        let mut st = c.prepare(
            "SELECT id, pack, space_id, title, summary, proposed_prompt, priority, status, dedupe_key, created_at, decided_at
             FROM proactive_item WHERE (?1 IS NULL OR status=?1) ORDER BY created_at DESC LIMIT ?2"
        ).map_err(err)?;
        let v: Vec<Value> = st.query_map(params![status, limit.min(200)], |r| Ok(json!({
            "id": r.get::<_, String>(0)?, "pack": r.get::<_, String>(1)?, "space_id": r.get::<_, Option<String>>(2)?,
            "title": r.get::<_, String>(3)?, "summary": r.get::<_, String>(4)?, "proposed_prompt": r.get::<_, String>(5)?,
            "priority": r.get::<_, String>(6)?, "status": r.get::<_, String>(7)?, "dedupe_key": r.get::<_, String>(8)?,
            "created_at": r.get::<_, i64>(9)?, "decided_at": r.get::<_, Option<i64>>(10)?,
        }))).map_err(err)?.filter_map(|x| x.ok()).collect();
        Ok(json!(v))
    }

    /// Insert a new proposal unless an identical `dedupe_key` already exists (returns None if deduped).
    pub fn proactive_add(&self, pack: &str, space_id: Option<&str>, title: &str, summary: &str, proposed_prompt: &str, priority: &str, dedupe_key: &str) -> Result<Option<String>, String> {
        let c = self.db();
        if !dedupe_key.is_empty() {
            let exists: bool = c.query_row("SELECT 1 FROM proactive_item WHERE dedupe_key=?1 LIMIT 1", [dedupe_key], |_| Ok(true)).optional().map_err(err)?.unwrap_or(false);
            if exists { return Ok(None); }
        }
        let id = osar_core::new_id("pro");
        c.execute(
            "INSERT INTO proactive_item(id, pack, space_id, title, summary, proposed_prompt, priority, status, dedupe_key, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,'pending',?8,?9)",
            params![id, clean(pack, 60), space_id, clean(title, 200), clean(summary, 2000), clean(proposed_prompt, 8000), clean(priority, 20), clean(dedupe_key, 200), now()],
        ).map_err(err)?;
        Ok(Some(id))
    }

    pub fn proactive_get(&self, id: &str) -> Result<Value, String> {
        self.db().query_row(
            "SELECT id, pack, space_id, title, summary, proposed_prompt, priority, status, dedupe_key, created_at FROM proactive_item WHERE id=?1",
            [id],
            |r| Ok(json!({
                "id": r.get::<_, String>(0)?, "pack": r.get::<_, String>(1)?, "space_id": r.get::<_, Option<String>>(2)?,
                "title": r.get::<_, String>(3)?, "summary": r.get::<_, String>(4)?, "proposed_prompt": r.get::<_, String>(5)?,
                "priority": r.get::<_, String>(6)?, "status": r.get::<_, String>(7)?, "dedupe_key": r.get::<_, String>(8)?,
                "created_at": r.get::<_, i64>(9)?,
            })),
        ).optional().map_err(err)?.ok_or_else(|| "proactive item not found".to_string())
    }

    pub fn proactive_set_status(&self, id: &str, status: &str) -> Result<(), String> {
        self.db().execute("UPDATE proactive_item SET status=?2, decided_at=?3 WHERE id=?1", params![id, status, now()]).map_err(err)?;
        Ok(())
    }

    pub fn proactive_count_since(&self, since_ms: i64) -> u32 {
        self.db().query_row("SELECT COUNT(*) FROM proactive_item WHERE created_at>=?1", [since_ms], |r| r.get::<_, i64>(0)).unwrap_or(0) as u32
    }

    /// Return open tasks across all spaces for proactive monitoring: (id, space_id, space_name, title, status, due_on, updated_at).
    pub fn open_tasks_all(&self) -> Vec<(String, String, String, String, String, String, i64)> {
        let c = self.db();
        let Ok(mut st) = c.prepare(
            "SELECT n.id, n.space_id, s.name, n.title, n.status, n.due_on, n.updated_at
             FROM node n JOIN space s ON s.id=n.space_id
             WHERE n.kind='task' AND lower(n.status) NOT IN ('done','completed','finished')
             ORDER BY n.updated_at ASC LIMIT 200"
        ) else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))
            .map(|it| it.filter_map(|x| x.ok()).collect()).unwrap_or_default()
    }

    /// All tasks (and subtasks) across all spaces or a single space, enriched with space name, parent info, and subtask counts.
    pub fn tasks_all(&self, space_id: Option<&str>) -> Result<Value, String> {
        let c = self.db();
        let sid = space_id.map(str::trim).filter(|s| !s.is_empty());
        let mut st = c.prepare(
            "SELECT n.id, n.space_id, s.name, n.parent_id, p.title, p.kind, n.title, n.body, n.status, n.priority, n.start_on, n.due_on, n.sort, n.created_at, n.updated_at,
                    (SELECT COUNT(*) FROM node sub WHERE sub.parent_id=n.id AND sub.kind='task'),
                    (SELECT COUNT(*) FROM node sub WHERE sub.parent_id=n.id AND sub.kind='task' AND lower(sub.status) IN ('done','completed','finished'))
             FROM node n
             JOIN space s ON s.id=n.space_id
             LEFT JOIN node p ON p.id=n.parent_id
             WHERE n.kind='task' AND (?1 IS NULL OR n.space_id=?1)
             ORDER BY n.sort ASC, n.updated_at DESC"
        ).map_err(err)?;
        let rows: Vec<Value> = st.query_map(params![sid], |r| Ok(json!({
            "id": r.get::<_, String>(0)?,
            "space_id": r.get::<_, String>(1)?,
            "space_name": r.get::<_, String>(2)?,
            "parent_id": r.get::<_, Option<String>>(3)?,
            "parent_title": r.get::<_, Option<String>>(4)?,
            "parent_kind": r.get::<_, Option<String>>(5)?,
            "title": r.get::<_, String>(6)?,
            "body": r.get::<_, String>(7)?,
            "status": r.get::<_, String>(8)?,
            "priority": r.get::<_, String>(9)?,
            "start_on": r.get::<_, String>(10)?,
            "due_on": r.get::<_, String>(11)?,
            "sort": r.get::<_, f64>(12)?,
            "created_at": r.get::<_, i64>(13)?,
            "updated_at": r.get::<_, i64>(14)?,
            "subtask_count": r.get::<_, i64>(15)?,
            "subtask_done": r.get::<_, i64>(16)?,
        }))).map_err(err)?.filter_map(|x| x.ok()).collect();
        Ok(json!(rows))
    }

    fn touch(c: &Connection, space: &str) { let _ = c.execute("UPDATE space SET updated_at=?2 WHERE id=?1", params![space, now()]); }

    /// Folder must exist in the same space; moving a folder into itself or its descendants is refused.
    fn check_parent(c: &Connection, space: &str, parent: Option<&str>, me: Option<&str>) -> Result<(), String> {
        let Some(mut p) = parent.map(|s| s.to_string()) else { return Ok(()) };
        for _ in 0..64 {
            if Some(p.as_str()) == me { return Err("A folder can't be moved inside itself.".into()); }
            let row: Option<(String, String, Option<String>)> = c.query_row("SELECT space_id, kind, parent_id FROM node WHERE id=?1", [&p],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(err)?;
            let Some((sp, kind, up)) = row else { return Err("That folder no longer exists.".into()) };
            if sp != space { return Err("Folder belongs to another space.".into()); }
            if kind != "folder" && kind != "task" { return Err("Items can only go inside folders or tasks.".into()); }
            match up { Some(u) => p = u, None => return Ok(()) }
        }
        Err("Folder nesting is too deep.".into())
    }

    pub fn node_save(&self, v: &Value) -> Result<Value, String> {
        let c = self.db();
        let space = v["space_id"].as_str().unwrap_or("");
        let parent = v["parent_id"].as_str().filter(|s| !s.is_empty());
        match v["id"].as_str().filter(|s| !s.is_empty()) {
            Some(id) => {
                let (sp, kind): (String, String) = c.query_row("SELECT space_id, kind FROM node WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional().map_err(err)?.ok_or("item not found")?;
                // partial update: only fields present are changed
                let mut sets: Vec<String> = vec![]; let mut vals: Vec<rusqlite::types::Value> = vec![];
                let mut put = |col: &str, val: rusqlite::types::Value| { sets.push(format!("{col}=?{}", vals.len() + 2)); vals.push(val); };
                if let Some(t) = v["title"].as_str() { let t = clean(t, 300); if t.is_empty() { return Err("Title can't be empty.".into()); } put("title", t.into()); }
                if let Some(b) = v["body"].as_str() { if b.len() > MAX_TEXT { return Err("This item is too large (over 2 MB).".into()); } put("body", b.to_string().into()); }
                for col in ["status", "priority", "start_on", "due_on"] { if let Some(x) = v[col].as_str() { put(col, clean(x, 40).into()); } }
                if let Some(s) = v["sort"].as_f64() { put("sort", s.into()); }
                if v.get("parent_id").is_some() {
                    if kind == "folder" || parent.is_some() { Self::check_parent(&c, &sp, parent, Some(id))?; }
                    put("parent_id", parent.map(|p| p.to_string()).map(Into::into).unwrap_or(rusqlite::types::Value::Null));
                }
                put("updated_at", now().into());
                let sql = format!("UPDATE node SET {} WHERE id=?1", sets.join(", "));
                let mut p: Vec<rusqlite::types::Value> = vec![id.to_string().into()]; p.extend(vals);
                c.execute(&sql, rusqlite::params_from_iter(p)).map_err(err)?;
                Self::touch(&c, &sp);
                Ok(json!({"id": id}))
            }
            None => {
                let kind = v["kind"].as_str().unwrap_or("");
                if !KINDS.contains(&kind) { return Err(format!("unknown item type: {kind}")); }
                let exists: bool = c.query_row("SELECT 1 FROM space WHERE id=?1", [space], |_| Ok(true)).optional().map_err(err)?.unwrap_or(false);
                if !exists { return Err("space not found".into()); }
                Self::check_parent(&c, space, parent, None)?;
                let title = clean(v["title"].as_str().unwrap_or(""), 300);
                let title = if title.is_empty() { default_title(kind).to_string() } else { title };
                let body = v["body"].as_str().unwrap_or("");
                if body.len() > MAX_TEXT { return Err("This item is too large (over 2 MB).".into()); }
                let id = osar_core::new_id(match kind { "folder" => "fld", "task" => "tsk", _ => "itm" });
                let sort: f64 = c.query_row("SELECT COALESCE(MAX(sort), 0) + 1 FROM node WHERE space_id=?1 AND parent_id IS ?2", params![space, parent], |r| r.get(0)).unwrap_or(1.0);
                c.execute("INSERT INTO node(id, space_id, parent_id, kind, title, body, status, priority, start_on, due_on, sort, created_at, updated_at)
                           VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?12)",
                    params![id, space, parent, kind, title, body, if kind == "task" { v["status"].as_str().unwrap_or("todo") } else { "" },
                        v["priority"].as_str().unwrap_or(""), v["start_on"].as_str().unwrap_or(""), v["due_on"].as_str().unwrap_or(""), sort, now()]).map_err(err)?;
                Self::touch(&c, space);
                Ok(json!({"id": id}))
            }
        }
    }

    pub fn node_get(&self, id: &str) -> Result<Value, String> {
        self.db().query_row("SELECT id, space_id, parent_id, kind, title, body, status, priority, start_on, due_on, updated_at FROM node WHERE id=?1", [id], |r| Ok(json!({
            "id": r.get::<_, String>(0)?, "space_id": r.get::<_, String>(1)?, "parent_id": r.get::<_, Option<String>>(2)?, "kind": r.get::<_, String>(3)?,
            "title": r.get::<_, String>(4)?, "body": r.get::<_, String>(5)?, "status": r.get::<_, String>(6)?, "priority": r.get::<_, String>(7)?,
            "start_on": r.get::<_, String>(8)?, "due_on": r.get::<_, String>(9)?, "updated_at": r.get::<_, i64>(10)?})))
            .optional().map_err(err)?.ok_or_else(|| "item not found".to_string())
    }

    pub fn node_delete(&self, id: &str) -> Result<(), String> {
        let c = self.db();
        let sp: Option<String> = c.query_row("SELECT space_id FROM node WHERE id=?1", [id], |r| r.get(0)).optional().map_err(err)?;
        c.execute("DELETE FROM node WHERE id=?1", [id]).map_err(err)?;
        if let Some(sp) = sp { Self::touch(&c, &sp); }
        Ok(())
    }

    /// Context file uploaded from the PC (bytes) — copied into ARH's own folder.
    pub fn add_upload(&self, space: &str, name: &str, bytes: &[u8]) -> Result<Value, String> {
        if bytes.len() > 25 * 1024 * 1024 { return Err(format!("{name} is over 25 MB.")); }
        let name = safe_name(name);
        let dir = self.files_dir.join(safe_seg(space));
        std::fs::create_dir_all(&dir).map_err(err)?;
        let id = osar_core::new_id("sf");
        let path = dir.join(format!("{}-{}", &id[3..11.min(id.len())], name));
        std::fs::write(&path, bytes).map_err(err)?;
        self.add_ref(space, "upload", &name, &path.to_string_lossy(), bytes.len() as i64, Some(id))
    }

    /// Reference to a local folder, an ARH library output (job/file) or a link.
    pub fn add_ref(&self, space: &str, kind: &str, name: &str, path: &str, bytes: i64, id: Option<String>) -> Result<Value, String> {
        if !matches!(kind, "upload" | "folder" | "library" | "link") { return Err("unknown context type".into()); }
        let c = self.db();
        let exists: bool = c.query_row("SELECT 1 FROM space WHERE id=?1", [space], |_| Ok(true)).optional().map_err(err)?.unwrap_or(false);
        if !exists { return Err("space not found".into()); }
        let id = id.unwrap_or_else(|| osar_core::new_id("sf"));
        c.execute("INSERT INTO space_file(id, space_id, kind, name, path, bytes, created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![id, space, kind, clean(name, 200), clean(path, 2000), bytes, now()]).map_err(err)?;
        Self::touch(&c, space);
        Ok(json!({"id": id}))
    }

    pub fn remove_file(&self, id: &str) -> Result<(), String> {
        let c = self.db();
        let row: Option<(String, String)> = c.query_row("SELECT kind, path FROM space_file WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(err)?;
        if let Some((kind, path)) = row {
            // only delete copies ARH made; never the user's own folders or library files
            if kind == "upload" && Path::new(&path).starts_with(&self.files_dir) { let _ = std::fs::remove_file(&path); }
        }
        c.execute("DELETE FROM space_file WHERE id=?1", [id]).map_err(err)?;
        Ok(())
    }

    /// A library output (job/file) was renamed: point every space reference at the new path.
    pub fn retarget_library_refs(&self, old_path: &str, new_path: &str, new_name: &str) -> Result<usize, String> {
        self.db().execute("UPDATE space_file SET path=?2, name=?3 WHERE kind='library' AND path=?1",
            params![old_path, clean(new_path, 2000), clean(new_name, 200)]).map_err(err)
    }

    /// A library output was deleted: drop the dangling space references to it.
    pub fn remove_library_refs(&self, path: &str) -> Result<usize, String> {
        self.db().execute("DELETE FROM space_file WHERE kind='library' AND path=?1", [path]).map_err(err)
    }

    /// Text the model sees for a chat inside this space: instructions, goal, and readable context (capped).
    pub fn prompt_context(&self, space: &str, read_library: &dyn Fn(&str) -> Option<String>) -> Option<String> {
        let v = self.get(space).ok()?;
        let s = &v["space"];
        let mut out = format!("SPACE: {}\n", s["name"].as_str().unwrap_or(""));
        for (label, key) in [("Description", "description"), ("Goal", "goal")] {
            let t = s[key].as_str().unwrap_or("");
            if !t.is_empty() { out.push_str(&format!("{label}: {t}\n")); }
        }
        let instr = s["instructions"].as_str().unwrap_or("");
        if !instr.trim().is_empty() { out.push_str("\nSPACE INSTRUCTIONS (follow these):\n"); out.push_str(&take(instr, 20_000)); out.push('\n'); }
        let mut budget = 60_000usize;
        let files = v["files"].as_array().cloned().unwrap_or_default();
        if !files.is_empty() { out.push_str("\nCONTEXT FILES:\n"); }
        for f in files {
            let (kind, name, path) = (f["kind"].as_str().unwrap_or(""), f["name"].as_str().unwrap_or(""), f["path"].as_str().unwrap_or(""));
            match kind {
                "folder" => {
                    let list = list_folder(Path::new(path), 150);
                    out.push_str(&format!("- Folder {path} ({} files):\n{}\n", list.len(), list.join("\n")));
                }
                "link" => out.push_str(&format!("- Link: {path}\n")),
                _ => {
                    let text = if kind == "library" { read_library(path) } else if is_text(name) { std::fs::read_to_string(path).ok() } else { None };
                    match text {
                        Some(t) if budget > 0 => { let t = take(&t, budget.min(15_000)); budget = budget.saturating_sub(t.len()); out.push_str(&format!("--- {name} ---\n{t}\n")); }
                        _ => out.push_str(&format!("- {name} (binary or too large to inline; path: {path})\n")),
                    }
                }
            }
        }
        // what already exists in the space (titles only)
        if let Some(nodes) = v["nodes"].as_array() {
            if !nodes.is_empty() {
                out.push_str("\nITEMS IN THIS SPACE:\n");
                for n in nodes.iter().take(120) {
                    out.push_str(&format!("- [{}] {}{}\n", n["kind"].as_str().unwrap_or(""), n["title"].as_str().unwrap_or(""),
                        n["status"].as_str().filter(|x| !x.is_empty()).map(|x| format!(" ({x})")).unwrap_or_default()));
                }
            }
        }
        Some(out)
    }
}

fn default_title(kind: &str) -> &'static str {
    match kind { "folder" => "New folder", "doc" => "Untitled doc", "note" => "Untitled note", "sheet" => "Untitled sheet",
        "artifact" => "Untitled artifact", "live" => "Untitled live artifact", "task" => "New task", "opportunity" => "Untitled opportunity", _ => "Untitled" }
}
fn take(s: &str, n: usize) -> String { if s.len() <= n { s.to_string() } else { let mut e = n; while !s.is_char_boundary(e) { e -= 1; } format!("{}…", &s[..e]) } }
fn safe_seg(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(80).collect() }
fn safe_name(s: &str) -> String {
    let base = s.rsplit(['/', '\\']).next().unwrap_or(s);
    let n: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).take(120).collect();
    let n = n.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if n.is_empty() { "file".into() } else { n }
}
fn is_text(name: &str) -> bool {
    let n = name.to_lowercase();
    [".md", ".txt", ".csv", ".tsv", ".json", ".yaml", ".yml", ".xml", ".html", ".htm", ".css", ".js", ".ts", ".tsx", ".py", ".rs", ".sql", ".log", ".ini", ".toml"]
        .iter().any(|e| n.ends_with(e))
}
fn list_folder(root: &Path, max: usize) -> Vec<String> {
    let mut out = vec![]; let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            if out.len() >= max { return out; }
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "node_modules" || name == "target" { continue; }
            if p.is_dir() { stack.push(p); } else if let Ok(r) = p.strip_prefix(root) { out.push(format!("  {}", r.to_string_lossy())); }
        }
    }
    out
}

/// Folders that must never be shared as context.
pub fn folder_allowed(p: &Path) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(p).map_err(|_| "That folder doesn't exist.".to_string())?;
    let s = real.to_string_lossy().to_lowercase().replace('/', "\\");
    let s = s.trim_start_matches("\\\\?\\").to_string();
    if s.len() <= 3 { return Err("A whole drive can't be added. Pick a specific folder.".into()); }
    for bad in ["\\windows", "\\program files", "\\appdata", "\\.ssh", "\\.claude", "\\.claude-server-commander"] {
        if s.contains(bad) { return Err("That folder is a system or private folder and can't be added.".into()); }
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        if s == home.to_string_lossy().to_lowercase() { return Err("Your whole user folder can't be added. Pick a specific folder.".into()); }
    }
    Ok(real)
}

#[cfg(test)]
mod chat_tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("arh-chat-test-{}", osar_core::new_id("t")));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn chats_survive_reopen_and_space_delete() {
        let dir = tmp();
        let space_id;
        {
            let s = Spaces::open(&dir).unwrap();
            space_id = s.save(&json!({"name": "Temp"})).unwrap()["id"].as_str().unwrap().to_string();
            let threads: Vec<Value> = (0..150).map(|i| json!({
                "id": format!("chat-{i}"), "title": format!("Chat {i}"),
                "spaceId": if i < 10 { Value::String(space_id.clone()) } else { Value::Null },
                "messages": [{"role": "user", "text": format!("hello {i}")}],
            })).collect();
            assert_eq!(s.chat_upsert(&threads).unwrap(), 150);
        }
        // "restart": reopen the database from disk
        let s = Spaces::open(&dir).unwrap();
        assert_eq!(s.chat_count(), 150);
        let all = s.chat_all().unwrap();
        let all = all.as_array().unwrap();
        assert_eq!(all.len(), 150);
        assert_eq!(all.iter().filter(|t| t["spaceId"] == json!(space_id)).count(), 10);
        let c149 = all.iter().find(|t| t["id"] == "chat-149").unwrap();
        assert_eq!(c149["messages"][0]["text"], "hello 149");

        // deleting the space keeps its chats, now in Home
        s.delete(&space_id).unwrap();
        let all = s.chat_all().unwrap();
        let all = all.as_array().unwrap();
        assert_eq!(all.len(), 150);
        assert!(all.iter().all(|t| t["spaceId"].is_null()));

        // rename + delete
        s.chat_upsert(&[json!({"id": "chat-0", "title": "Renamed", "messages": []})]).unwrap();
        assert_eq!(s.chat_all().unwrap().as_array().unwrap().iter().find(|t| t["id"] == "chat-0").unwrap()["title"], "Renamed");
        assert_eq!(s.chat_delete(&["chat-0".into()]).unwrap(), 1);
        assert_eq!(s.chat_count(), 149);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
