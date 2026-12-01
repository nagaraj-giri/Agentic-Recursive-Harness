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

pub const KINDS: &[&str] = &["folder", "doc", "note", "sheet", "artifact", "live", "task"];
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
               kind TEXT NOT NULL, name TEXT NOT NULL, path TEXT NOT NULL, bytes INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);",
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
        self.db().execute("DELETE FROM space WHERE id=?1", [id]).map_err(err)?;
        let _ = std::fs::remove_dir_all(self.files_dir.join(safe_seg(id)));
        Ok(())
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
        "artifact" => "Untitled artifact", "live" => "Untitled live artifact", "task" => "New task", _ => "Untitled" }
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
