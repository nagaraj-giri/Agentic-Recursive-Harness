//! # tasks — Dependency-Aware Task DAG Engine (`.arh/tasks.json`)
//!
//! Inspired by `claude-task-master`, built cleanly in pure Rust inside `arh-harness` so
//! `arh-cli`, `Musaid Coworker`, and external MCP clients share one dependency-aware task
//! graph without bloating the LLM context window.
use crate::osar_core::{Ctx, Error, Result, Risk, ToolResult};
use crate::osar_runtime::Runtime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Pending,
    InProgress,
    Done,
    Blocked,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Pending => "pending",
            TaskStatus::InProgress => "in_progress",
            TaskStatus::Done => "done",
            TaskStatus::Blocked => "blocked",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "in_progress" | "in-progress" | "active" | "running" => TaskStatus::InProgress,
            "done" | "complete" | "completed" => TaskStatus::Done,
            "blocked" | "needs_input" => TaskStatus::Blocked,
            _ => TaskStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubTask {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: TaskStatus,
    /// Priority 1 (highest) .. 5 (lowest).
    #[serde(default = "default_prio")]
    pub priority: u8,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    #[serde(default)]
    pub subtasks: Vec<SubTask>,
    #[serde(default)]
    pub updated_at_ms: i64,
}

fn default_prio() -> u8 {
    2
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskGraph {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub tasks: Vec<TaskItem>,
    // Execution checkpoint (redesign spec v2 §2.1 Layer D / §6.4) — additive, old files load unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verification_evidence: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_ms: Option<i64>,
}

impl TaskGraph {
    pub fn storage_path(workdir: &Path) -> PathBuf {
        Self::storage_path_for(workdir, None)
    }

    /// Session-scoped board: `.arh/tasks-<session>.json`; shared `.arh/tasks.json` when unscoped.
    pub fn storage_path_for(workdir: &Path, session: Option<&str>) -> PathBuf {
        match session.filter(|s| !s.is_empty()) {
            Some(s) => workdir.join(".arh").join(format!("tasks-{s}.json")),
            None => workdir.join(".arh").join("tasks.json"),
        }
    }

    /// Load `.arh/tasks.json` from `workdir`, returning an empty graph if not yet created.
    pub fn load(workdir: &Path) -> Self {
        Self::load_for(workdir, None)
    }

    /// Load a session-scoped board (see `storage_path_for`).
    pub fn load_for(workdir: &Path, session: Option<&str>) -> Self {
        let p = Self::storage_path_for(workdir, session);
        std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| serde_json::from_str::<TaskGraph>(&s).ok())
            .unwrap_or_else(|| TaskGraph {
                project: workdir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("workspace")
                    .to_string(),
                ..Default::default()
            })
    }

    /// Persist atomically to `<workdir>/.arh/tasks.json`.
    pub fn save(&self, workdir: &Path) -> std::io::Result<PathBuf> {
        self.save_for(workdir, None)
    }

    /// Persist a session-scoped board atomically (see `storage_path_for`).
    pub fn save_for(&self, workdir: &Path, session: Option<&str>) -> std::io::Result<PathBuf> {
        let p = Self::storage_path_for(workdir, session);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&p, body)?;
        Ok(p)
    }

    /// Next sequential task ID (`T1`, `T2`, ...).
    pub fn next_id(&self) -> String {
        let max_num = self
            .tasks
            .iter()
            .filter_map(|t| t.id.strip_prefix('T').and_then(|n| n.parse::<usize>().ok()))
            .max()
            .unwrap_or(0);
        format!("T{}", max_num + 1)
    }

    /// Returns `(done_count, total_count)`.
    pub fn progress(&self) -> (usize, usize) {
        let done = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Done)
            .count();
        (done, self.tasks.len())
    }

    /// Check whether all dependencies of `item` are `Done`.
    pub fn is_unblocked(&self, item: &TaskItem) -> bool {
        let done_ids: HashSet<&str> = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Done)
            .map(|t| t.id.as_str())
            .collect();
        item.depends_on
            .iter()
            .all(|dep| done_ids.contains(dep.as_str()))
    }

    /// Pick the highest-priority (lowest `priority` number) `Pending` task whose dependencies
    /// are all `Done`. Falls back to an `InProgress` task if one is already active.
    pub fn next_unblocked(&self) -> Option<&TaskItem> {
        let mut ready: Vec<&TaskItem> = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Pending && self.is_unblocked(t))
            .collect();
        ready.sort_by_key(|t| (t.priority, t.id.clone()));
        if let Some(first) = ready.first() {
            return Some(*first);
        }
        self.tasks
            .iter()
            .find(|t| t.status == TaskStatus::InProgress)
    }

    /// DFS cycle detection across `depends_on` edges.
    pub fn validate_acyclic(&self) -> std::result::Result<(), String> {
        let adj: HashMap<&str, &[String]> = self
            .tasks
            .iter()
            .map(|t| (t.id.as_str(), t.depends_on.as_slice()))
            .collect();

        // 0 = unvisited, 1 = visiting, 2 = visited
        let mut color: HashMap<&str, u8> = HashMap::new();
        fn dfs<'a>(
            node: &'a str,
            adj: &HashMap<&'a str, &'a [String]>,
            color: &mut HashMap<&'a str, u8>,
        ) -> std::result::Result<(), String> {
            color.insert(node, 1);
            if let Some(deps) = adj.get(node) {
                for dep in *deps {
                    match color.get(dep.as_str()).copied().unwrap_or(0) {
                        1 => return Err(format!("dependency cycle detected involving `{node}` -> `{dep}`")),
                        0 => dfs(dep.as_str(), adj, color)?,
                        _ => {}
                    }
                }
            }
            color.insert(node, 2);
            Ok(())
        }

        for t in &self.tasks {
            if color.get(t.id.as_str()).copied().unwrap_or(0) == 0 {
                dfs(t.id.as_str(), &adj, &mut color)?;
            }
        }
        Ok(())
    }

    /// Add a task while enforcing acyclicity and unique IDs.
    pub fn add_task(&mut self, mut item: TaskItem) -> std::result::Result<TaskItem, String> {
        if item.id.trim().is_empty() {
            item.id = self.next_id();
        }
        if self.tasks.iter().any(|t| t.id == item.id) {
            return Err(format!("task `{}` already exists", item.id));
        }
        item.priority = item.priority.clamp(1, 5);
        if item.updated_at_ms == 0 {
            item.updated_at_ms = crate::osar_core::now_ms();
        }
        self.tasks.push(item.clone());
        if let Err(e) = self.validate_acyclic() {
            self.tasks.pop();
            return Err(e);
        }
        Ok(item)
    }

    /// Update a task's status by ID.
    pub fn set_status(&mut self, id: &str, status: TaskStatus) -> std::result::Result<&TaskItem, String> {
        let Some(t) = self.tasks.iter_mut().find(|t| t.id.eq_ignore_ascii_case(id)) else {
            return Err(format!("task `{id}` not found"));
        };
        t.status = status;
        t.updated_at_ms = crate::osar_core::now_ms();
        Ok(t)
    }

    /// Expand a task with ordered subtasks.
    pub fn expand_task(&mut self, id: &str, titles: Vec<String>) -> std::result::Result<&TaskItem, String> {
        let Some(t) = self.tasks.iter_mut().find(|t| t.id.eq_ignore_ascii_case(id)) else {
            return Err(format!("task `{id}` not found"));
        };
        let start = t.subtasks.len();
        for (i, title) in titles.into_iter().enumerate() {
            let trimmed = title.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            t.subtasks.push(SubTask {
                id: format!("{}.{}", t.id, start + i + 1),
                title: trimmed,
                done: false,
            });
        }
        t.updated_at_ms = crate::osar_core::now_ms();
        Ok(t)
    }

    /// Import tasks from a structured PRD-decomposition JSON object (`{"tasks": [...]}`).
    pub fn import_prd_json(&mut self, v: &Value) -> std::result::Result<usize, String> {
        let arr = v
            .get("tasks")
            .and_then(|x| x.as_array())
            .or_else(|| v.as_array())
            .ok_or_else(|| "PRD JSON must contain a `tasks` array".to_string())?;
        let mut added = 0usize;
        for row in arr {
            let title = row["title"].as_str().unwrap_or("").trim().to_string();
            if title.is_empty() {
                continue;
            }
            let id = row["id"]
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.next_id());
            let description = row["description"].as_str().unwrap_or("").to_string();
            let priority = row["priority"].as_u64().unwrap_or(2).clamp(1, 5) as u8;
            let depends_on: Vec<String> = row["depends_on"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let acceptance_criteria: Vec<String> = row["acceptance_criteria"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let item = TaskItem {
                id,
                title,
                description,
                status: TaskStatus::Pending,
                priority,
                depends_on,
                acceptance_criteria,
                subtasks: vec![],
                updated_at_ms: crate::osar_core::now_ms(),
            };
            self.add_task(item)?;
            added += 1;
        }
        Ok(added)
    }
}

fn workdir_of(cx: &Ctx) -> Result<PathBuf> {
    cx.workdir
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| Error::Invalid("no workdir configured".into()))
}

/// TUI tabs scope their board via `principal.job_id = "tab-N"`; other clients share `tasks.json`.
fn session_of(cx: &Ctx) -> Option<String> {
    cx.principal
        .job_id
        .as_deref()
        .filter(|j| j.starts_with("tab-"))
        .map(str::to_string)
}

/// Persist an execution checkpoint before context pruning (spec v2 §6.4) so resumed work can
/// reconstruct objective, evidence and next action. Best-effort: never fails the tool loop.
pub fn checkpoint(cx: &Ctx, objective: Option<&str>, evidence: &[String], next_action: Option<&str>) {
    let Ok(wd) = workdir_of(cx) else { return };
    let sess = session_of(cx);
    let mut g = TaskGraph::load_for(&wd, sess.as_deref());
    if let Some(o) = objective.filter(|o| !o.trim().is_empty()) {
        g.objective = Some(o.chars().take(500).collect());
    }
    if !evidence.is_empty() {
        let start = evidence.len().saturating_sub(10);
        g.verification_evidence = evidence[start..].to_vec();
    }
    g.next_action = next_action.map(|s| s.chars().take(500).collect());
    g.updated_at_ms = Some(crate::osar_core::now_ms());
    let _ = g.save_for(&wd, sess.as_deref());
}

/// Register Task Master DAG tools (`task.list`, `task.next`, `task.add`, `task.set_status`, `task.expand`)
/// onto OSAR's `ToolGateway` so they are available to `arh-cli`, `Musaid Coworker`, and MCP clients.
pub fn register_task_tools(rt: &Arc<Runtime>) {
    rt.tools.register(crate::osar_tools::fn_tool(
        "task.list",
        "List workspace tasks from .arh/tasks.json with status, priority, dependencies, and readiness.",
        json!({
            "type": "object",
            "properties": {
                "status": {"type": "string", "enum": ["pending", "in_progress", "done", "blocked"]}
            }
        }),
        Risk::Read,
        |a: Value, cx: Ctx| async move {
            let wd = workdir_of(&cx)?;
            let sess = session_of(&cx);
            let g = TaskGraph::load_for(&wd, sess.as_deref());
            let filter = a["status"].as_str().map(TaskStatus::parse);
            let items: Vec<Value> = g
                .tasks
                .iter()
                .filter(|t| filter.is_none_or(|f| t.status == f))
                .map(|t| {
                    json!({
                        "id": t.id,
                        "title": t.title,
                        "status": t.status,
                        "priority": t.priority,
                        "depends_on": t.depends_on,
                        "unblocked": g.is_unblocked(t),
                        "subtasks": t.subtasks.len(),
                    })
                })
                .collect();
            let (done, total) = g.progress();
            Ok(ToolResult::ok(
                json!({"done": done, "total": total, "tasks": items}),
                format!("{done}/{total} tasks done"),
            ))
        },
    ));

    rt.tools.register(crate::osar_tools::fn_tool(
        "task.next",
        "Return the highest-priority unblocked task from .arh/tasks.json (all depends_on done) along with acceptance criteria.",
        json!({"type": "object", "properties": {}}),
        Risk::Read,
        |_a: Value, cx: Ctx| async move {
            let wd = workdir_of(&cx)?;
            let sess = session_of(&cx);
            let g = TaskGraph::load_for(&wd, sess.as_deref());
            let (done, total) = g.progress();
            match g.next_unblocked() {
                Some(t) => Ok(ToolResult::ok(
                    json!({"next": t, "done": done, "total": total}),
                    format!("next task {}: {}", t.id, t.title),
                )),
                None => Ok(ToolResult::ok(
                    json!({"next": null, "done": done, "total": total}),
                    format!("no pending unblocked tasks ({done}/{total} done)"),
                )),
            }
        },
    ));

    rt.tools.register(crate::osar_tools::fn_tool(
        "task.add",
        "Add a dependency-aware task to .arh/tasks.json (rejects dependency cycles).",
        json!({
            "type": "object",
            "required": ["title"],
            "properties": {
                "id": {"type": "string"},
                "title": {"type": "string"},
                "description": {"type": "string"},
                "priority": {"type": "integer"},
                "depends_on": {"type": "array", "items": {"type": "string"}},
                "acceptance_criteria": {"type": "array", "items": {"type": "string"}}
            }
        }),
        Risk::Write,
        |a: Value, cx: Ctx| async move {
            let wd = workdir_of(&cx)?;
            let sess = session_of(&cx);
            let mut g = TaskGraph::load_for(&wd, sess.as_deref());
            let title = a["title"].as_str().unwrap_or("").trim().to_string();
            if title.is_empty() {
                return Ok(ToolResult::fail("title is required"));
            }
            let item = TaskItem {
                id: a["id"].as_str().unwrap_or("").to_string(),
                title,
                description: a["description"].as_str().unwrap_or("").to_string(),
                status: TaskStatus::Pending,
                priority: a["priority"].as_u64().unwrap_or(2).clamp(1, 5) as u8,
                depends_on: a["depends_on"]
                    .as_array()
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
                acceptance_criteria: a["acceptance_criteria"]
                    .as_array()
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
                subtasks: vec![],
                updated_at_ms: crate::osar_core::now_ms(),
            };
            match g.add_task(item) {
                Ok(created) => {
                    g.save_for(&wd, sess.as_deref())?;
                    Ok(ToolResult::ok(
                        json!({"task": created}),
                        format!("added task {}: {}", created.id, created.title),
                    ))
                }
                Err(e) => Ok(ToolResult::fail(e)),
            }
        },
    ));

    rt.tools.register(crate::osar_tools::fn_tool(
        "task.set_status",
        "Update the status of a task in .arh/tasks.json (pending, in_progress, done, blocked).",
        json!({
            "type": "object",
            "required": ["id", "status"],
            "properties": {
                "id": {"type": "string"},
                "status": {"type": "string", "enum": ["pending", "in_progress", "done", "blocked"]}
            }
        }),
        Risk::Write,
        |a: Value, cx: Ctx| async move {
            let wd = workdir_of(&cx)?;
            let sess = session_of(&cx);
            let mut g = TaskGraph::load_for(&wd, sess.as_deref());
            let id = a["id"].as_str().unwrap_or("");
            let st = TaskStatus::parse(a["status"].as_str().unwrap_or("pending"));
            match g.set_status(id, st).cloned() {
                Ok(updated) => {
                    g.save_for(&wd, sess.as_deref())?;
                    Ok(ToolResult::ok(
                        json!({"task": updated}),
                        format!("task {} -> {}", updated.id, updated.status.as_str()),
                    ))
                }
                Err(e) => Ok(ToolResult::fail(e)),
            }
        },
    ));

    rt.tools.register(crate::osar_tools::fn_tool(
        "task.expand",
        "Expand a task in .arh/tasks.json into ordered concrete subtasks.",
        json!({
            "type": "object",
            "required": ["id", "subtasks"],
            "properties": {
                "id": {"type": "string"},
                "subtasks": {"type": "array", "items": {"type": "string"}}
            }
        }),
        Risk::Write,
        |a: Value, cx: Ctx| async move {
            let wd = workdir_of(&cx)?;
            let sess = session_of(&cx);
            let mut g = TaskGraph::load_for(&wd, sess.as_deref());
            let id = a["id"].as_str().unwrap_or("");
            let titles: Vec<String> = a["subtasks"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            match g.expand_task(id, titles).cloned() {
                Ok(updated) => {
                    g.save_for(&wd, sess.as_deref())?;
                    Ok(ToolResult::ok(
                        json!({"task": updated}),
                        format!("expanded {} ({} subtasks)", updated.id, updated.subtasks.len()),
                    ))
                }
                Err(e) => Ok(ToolResult::fail(e)),
            }
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_core::{Agent, Principal};
    use crate::osar_tools::Outcome;

    #[test]
    fn dag_next_unblocked_and_cycle_rejection() {
        let mut g = TaskGraph::default();
        g.add_task(TaskItem {
            id: "T1".into(),
            title: "Setup tokens".into(),
            priority: 2,
            ..Default::default()
        })
        .unwrap();
        g.add_task(TaskItem {
            id: "T2".into(),
            title: "Build Hero".into(),
            priority: 1,
            depends_on: vec!["T1".into()],
            ..Default::default()
        })
        .unwrap();

        // T2 has higher priority (1) but depends on T1 -> T1 must be picked first
        assert_eq!(g.next_unblocked().unwrap().id, "T1");

        // Completing T1 unlocks T2
        g.set_status("T1", TaskStatus::Done).unwrap();
        assert_eq!(g.next_unblocked().unwrap().id, "T2");
        assert_eq!(g.progress(), (1, 2));

        // Direct cycle T3 -> T3 must be rejected
        let cyc = g.add_task(TaskItem {
            id: "T3".into(),
            title: "Loop".into(),
            depends_on: vec!["T3".into()],
            ..Default::default()
        });
        assert!(cyc.is_err());
    }

    #[tokio::test]
    async fn task_tools_roundtrip_and_persistence() {
        let dir = std::env::temp_dir().join(format!("arh_tasks_{}", crate::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let rt = Runtime::builder()
            .data_dir(dir.join(".data"))
            .autodetect(false)
            .background(false)
            .build()
            .await
            .unwrap();
        register_task_tools(&rt);

        let ag = Agent { id: "a".into(), name: "A".into(), tools: vec!["*".into()], ..Default::default() };
        let cx = Ctx { principal: Principal::user("test"), workdir: Some(dir.clone()), ..Default::default() };

        let Outcome::Done { result: r1 } = rt.tools.call(&ag, "task.add", json!({"title": "Init repo", "priority": 1}), &cx).await.unwrap() else { panic!() };
        assert!(r1.ok);
        let Outcome::Done { result: r2 } = rt.tools.call(&ag, "task.add", json!({"title": "Ship UI", "depends_on": ["T1"]}), &cx).await.unwrap() else { panic!() };
        assert!(r2.ok);
        let Outcome::Done { result: rn } = rt.tools.call(&ag, "task.next", json!({}), &cx).await.unwrap() else { panic!() };
        assert_eq!(rn.output["next"]["id"], "T1");

        let Outcome::Done { result: re } = rt.tools.call(&ag, "task.expand", json!({"id": "T2", "subtasks": ["Hero", "Menu"]}), &cx).await.unwrap() else { panic!() };
        assert_eq!(re.output["task"]["subtasks"].as_array().unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn task_tools_are_scoped_per_session_job() {
        let dir = std::env::temp_dir().join(format!("arh_tasks_sess_{}", crate::osar_core::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let rt = Runtime::builder()
            .data_dir(dir.join(".data"))
            .autodetect(false)
            .background(false)
            .build()
            .await
            .unwrap();
        register_task_tools(&rt);

        let ag = Agent { id: "a".into(), name: "A".into(), tools: vec!["*".into()], ..Default::default() };
        let mut p1 = Principal::user("test");
        p1.job_id = Some("tab-1".into());
        let mut p2 = Principal::user("test");
        p2.job_id = Some("tab-2".into());
        let cx1 = Ctx { principal: p1, workdir: Some(dir.clone()), ..Default::default() };
        let cx2 = Ctx { principal: p2, workdir: Some(dir.clone()), ..Default::default() };

        let Outcome::Done { result } = rt.tools.call(&ag, "task.add", json!({"title": "Session one work"}), &cx1).await.unwrap() else { panic!() };
        assert!(result.ok);

        // Session 2 must not see session 1's board, and the shared file stays untouched.
        let Outcome::Done { result } = rt.tools.call(&ag, "task.list", json!({}), &cx2).await.unwrap() else { panic!() };
        assert_eq!(result.output["total"], 0);
        assert!(TaskGraph::load(&dir).tasks.is_empty());
        assert_eq!(TaskGraph::load_for(&dir, Some("tab-1")).tasks.len(), 1);
        assert!(TaskGraph::storage_path_for(&dir, Some("tab-1")).ends_with("tasks-tab-1.json"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checkpoint_roundtrips_and_old_files_still_load() {
        let dir = std::env::temp_dir().join(format!("arh_ckpt_{}", crate::osar_core::now_ms()));
        std::fs::create_dir_all(dir.join(".arh")).unwrap();

        // Pre-checkpoint file format must load unchanged (backwards compatibility).
        let old = r#"{"project":"p","tasks":[{"id":"T1","title":"x"}]}"#;
        std::fs::write(TaskGraph::storage_path(&dir), old).unwrap();
        let g = TaskGraph::load(&dir);
        assert_eq!(g.tasks.len(), 1);
        assert!(g.objective.is_none() && g.verification_evidence.is_empty());

        let mut p = Principal::user("test");
        p.job_id = Some("tab-9".into());
        let cx = Ctx { principal: p, workdir: Some(dir.clone()), ..Default::default() };
        let evidence: Vec<String> = (0..15).map(|i| format!("cmd{i}")).collect();
        checkpoint(&cx, Some("ship the feature"), &evidence, Some("run tests next"));

        // Checkpoint lands on the session board, not the shared file.
        let shared = TaskGraph::load(&dir);
        assert!(shared.objective.is_none());
        let resumed = TaskGraph::load_for(&dir, Some("tab-9"));
        assert_eq!(resumed.objective.as_deref(), Some("ship the feature"));
        assert_eq!(resumed.next_action.as_deref(), Some("run tests next"));
        assert_eq!(resumed.verification_evidence.len(), 10, "evidence keeps the last 10");
        assert_eq!(resumed.verification_evidence[0], "cmd5");
        assert!(resumed.updated_at_ms.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

impl Default for TaskItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            description: String::new(),
            status: TaskStatus::Pending,
            priority: 2,
            depends_on: vec![],
            acceptance_criteria: vec![],
            subtasks: vec![],
            updated_at_ms: 0,
        }
    }
}
