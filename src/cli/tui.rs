//! Full-screen interactive terminal UI for ARH (`arh`).
//!
//! Combines the cleanest ergonomics of **Claude Code**, **OpenCode**, **DeepSeek Harness**,
//! **Qwen Code**, **harnss**, **prismantis**, **claude-skins**, and **claude-task-master**:
//!
//! - **Minimal Default View (`LayoutMode::Minimal`)**: pixel-art Musaid mascot + `Musaid / Your AI Co-worker`
//!   + 4 Workspace View modes (`Live` · `Table` · `Board` · `Gallery`, `Alt+1..4` / `/view`),
//!   borderless `Needs input` / `Recent` landing, horizontal-rule composer with coral-pink left bar
//!   and `FreeHand` badge strip, zero sidebars by default.
//! - **Studio Mode (`Ctrl+B` / `/layout studio`)**: Multi-Session Tab Bar (`Ctrl+T`, `Ctrl+Tab`, `Ctrl+W`, `/tab`)
//!   + Right Inspector Sidebar (Context Gauge, FreeHand Meter, Task Master DAG, RRSI Skills & Probes).
//! - **Live Skin Engine & Calm Mode (`Ctrl+K` / `/skin`, `/calm`)**: 11 curated palettes (`arh-noir` default),
//!   live-preview picker modal, global & `.arh/theme.json` project pinning, AI `/skin create <vibe>`,
//!   and Calm Mode (no spinner motion + folded read-only tool rows).
//! - **Rich Terminal Renderer**: Pure-Rust Markdown tables, syntax-highlighted code blocks,
//!   automatic `code.edit` inline diff cards, Unicode Mermaid diagrams, `/copy`, and `/demo`.
//! - **Task Master DAG Engine**: `.arh/tasks.json` dependency graph, `/tasks`, `/prd <file|brief>`, `/next`.
use crate::render;
use crate::provider_wizard::{self as pw, Action as WizAction, AuthMethod, ConnInfo, ProviderEntry, Step as WizStep, Wizard};
use crate::theme::{self, ThemePalette, ThemePrefs};
use arh::arh_harness::{
    detect_open_world_probes, estimate_tokens, prune_working_messages, run_optimization_cycle,
    Harness, HarnessMode, LoopConfig, TaskGraph, TaskItem, TaskStatus, ToolHook,
    WorkspaceSnapshot, WorktreeHandle, WorktreeManager,
};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use arh::osar_core::{Agent, Ctx, LlmRequest, Message, Principal, Risk, Role, ToolResult};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Gauge, List, ListItem, Paragraph, Wrap},
    Frame, Terminal,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

const SPINNER: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Slash-command catalog powering both `/help` and the live `/` autocomplete menu.
pub const SLASH_COMMANDS: &[(&str, &str)] = &[
    ("/help", "Show all slash commands and keyboard shortcuts"),
    ("/goal", "Autonomous goal-driven mode until all probes & criteria pass (/goal <objective>)"),
    ("/grill-me", "Interactive interview mode to align requirements before coding (/grill-me <topic>)"),
    ("/boost", "Deep thinking, multi-angle critique & rigorous verification (/boost <task>)"),
    ("/learn", "Persist a rule or correction into ARH.md & memory (/learn <rule>)"),
    ("/schedule", "Schedule a timer or recurring task (/schedule [every] 5m <prompt> | list | clear)"),
    ("/teamwork", "Spawn parallel Architect/Builder/Reviewer tabs in isolated git worktrees (/teamwork <goal>)"),
    ("/worktree", "Manage isolated git worktrees (/worktree [list|diff|merge <name>|clean <name>])"),
    ("/optimize", "Run closed-loop RRSI + SkillOpt self-improvement cycle (/optimize [dry-run])"),
    ("/view", "Switch workspace view (/view live|table|board|gallery · Alt+1..4)"),
    ("/layout", "Switch layout mode (/layout minimal|studio · Ctrl+B)"),
    ("/skin", "Open live theme picker (Ctrl+K), /skin <name>, /skin pin, /skin create <vibe>"),
    ("/calm", "Toggle Calm Mode (static indicators + fold read-only tools)"),
    ("/tasks", "Inspect or update .arh/tasks.json (/tasks [add|done|start|block|reset])"),
    ("/prd", "Decompose a PRD file or brief into .arh/tasks.json (/prd <file|brief>)"),
    ("/next", "Start the next unblocked task from .arh/tasks.json"),
    ("/tab", "Manage session tabs (/tab [new|next|close|<name>] · Ctrl+T / Ctrl+Tab)"),
    ("/copy", "Copy last reply or fenced code block to clipboard (/copy [last|code])"),
    ("/search", "Search across open tabs and saved sessions (/search <query>)"),
    ("/demo", "Preview rich tables, Rust highlighting, diffs, and Mermaid (zero-LLM)"),
    ("/init", "Scan workspace and generate starter ARH.md / AGENTS.md guide"),
    ("/compact", "Compact/prune bulky working context (/compact [focus note])"),
    ("/compress", "Alias for /compact (Qwen Code style)"),
    ("/context", "Inspect token usage breakdown across current context window"),
    ("/cost", "Show session tokens, cache hit %, USD/AED spend & latency"),
    ("/stats", "Alias for /cost"),
    ("/plan", "Toggle Read-Only Plan Mode (blocks writes/shell until turned off)"),
    ("/undo", "Undo last user+assistant turn (restore with /redo)"),
    ("/redo", "Re-apply the last undone turn"),
    ("/diff", "Show git diff --stat and modified file preview in workspace"),
    ("/review", "Run an automated code review over current workspace diff"),
    ("/btw", "Ask a side question without polluting main session history"),
    ("/sessions", "Manage saved sessions: /sessions [save|resume|delete <tag>]"),
    ("/home", "Open Home — recent conversations (Ctrl+Left)"),
    ("/editor", "Edit the current prompt in $VISUAL/$EDITOR (notepad/vi fallback)"),
    ("/refs", "List named references (attach with @alias; .arh/references.json)"),
    ("/chat", "Alias for /sessions (Qwen Code checkpointing)"),
    ("/export", "Export current conversation to Markdown (/export [path])"),
    ("/provider", "Connect a provider: pick it, then API key / subscription login / local (/provider [id])"),
    ("/models", "Switch model across connected providers only (Ctrl+P · /models [search])"),
    ("/model", "Show active model, or set it directly (/model <model-id>)"),
    ("/mode", "Switch FreeHand scaffolding mode (/mode auto|freehand|structured)"),
    ("/sandbox", "Switch workspace execution backend (/sandbox [host|docker|opensandbox] [image])"),
    ("/tools", "List all registered OSAR/ARH tools and risk levels"),
    ("/mcp", "Inspect connected MCP servers and tools"),
    ("/agents", "List configured OSAR agents and roles"),
    ("/skills", "List RRSI-governed SkillStore skills & token budgets"),
    ("/probes", "Show Harness² open-world verification probes in workspace"),
    ("/memory", "Inspect profile, search (/memory <q>), or add (/memory add <text>)"),
    ("/bench", "Run ARH's live 5-pillar architectural ablation benchmark"),
    ("/approve", "Approve next pending policy-gated tool (Ctrl+Y)"),
    ("/deny", "Deny next pending policy-gated tool (Ctrl+N)"),
    ("/panel", "Toggle Studio layout & right inspector (Ctrl+B)"),
    ("/clear", "Clear conversation and reset session context (/new, /reset)"),
    ("/quit", "Exit ARH terminal UI (/exit, Ctrl+C)"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    Minimal,
    Studio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceView {
    Live,
    Table,
    Board,
    Gallery,
}

impl WorkspaceView {
    pub fn label(self) -> &'static str {
        match self {
            WorkspaceView::Live => "Live",
            WorkspaceView::Table => "Table",
            WorkspaceView::Board => "Board",
            WorkspaceView::Gallery => "Gallery",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "live" | "1" | "chat" | "feed" => Some(WorkspaceView::Live),
            "table" | "2" => Some(WorkspaceView::Table),
            "board" | "3" | "kanban" => Some(WorkspaceView::Board),
            "gallery" | "4" | "cards" => Some(WorkspaceView::Gallery),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum FeedEntry {
    User(String),
    Assistant(String),
    Thinking(String),
    Tool {
        name: String,
        label: String,
        status: String,
        #[serde(default)]
        is_read: bool,
    },
    Diff {
        title: String,
        diff: String,
    },
    System(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedSession {
    tag: String,
    saved_at_ms: i64,
    provider: String,
    model: String,
    history: Vec<Message>,
    feed: Vec<FeedEntry>,
}

#[derive(Debug, Clone)]
enum UiEvent {
    /// A chat-loop approval was decided; `follow_up` goes back to the agent so it continues.
    ApprovalResolved {
        tab_id: usize,
        msg: String,
        follow_up: String,
    },
    ThinkPhase {
        tab_id: usize,
        phase: String,
    },
    ThinkText {
        tab_id: usize,
        text: String,
    },
    ToolStart {
        tab_id: usize,
        name: String,
        label: String,
        is_read: bool,
    },
    ToolDone {
        tab_id: usize,
        name: String,
        status: String,
    },
    ToolDiff {
        tab_id: usize,
        path: String,
        diff: String,
    },
    Chunk {
        tab_id: usize,
        chunk: String,
    },
    ApprovalNeeded {
        id: String,
        tool: String,
        reason: String,
    },
    TurnDone {
        tab_id: usize,
        text: String,
        model: String,
        turns: usize,
        tools: usize,
        parallel: usize,
        pruned: usize,
        cache_pct: f64,
        cost_usd: Option<f64>,
        elapsed_ms: u64,
        ctx_tokens: u64,
        detached: bool,
    },
    Error {
        tab_id: usize,
        err: String,
    },
    SystemNotice {
        tab_id: usize,
        msg: String,
    },
    UndoSnapshotReady {
        tab_id: usize,
        snapshot: WorkspaceSnapshot,
    },
    SummaryReady {
        tab_id: usize,
        text: String,
    },
    CustomSkinCreated {
        tab_id: usize,
        palette: ThemePalette,
    },
    ScheduledTrigger {
        tab_id: usize,
        label: String,
        prompt: String,
    },
    /// Live model list for one connected provider (for the `/models` picker).
    WizardModels {
        provider: String,
        result: Result<Vec<String>, String>,
    },
}

struct TuiToolHook {
    tab_id: usize,
    tx: mpsc::UnboundedSender<UiEvent>,
}

impl ToolHook for TuiToolHook {
    fn tool_label(&self, name: &str, args: &Value) -> String {
        let pick = |k: &str| args[k].as_str().unwrap_or("");
        match name {
            "code.read" => format!("code.read {}", pick("path")),
            "code.edit" => format!("code.edit {}", pick("path")),
            "code.search" => format!("code.search \"{}\"", pick("query")),
            "code.glob" => format!("code.glob \"{}\"", pick("filter")),
            "shell.exec" => {
                let c: String = pick("command").chars().take(54).collect();
                format!("shell.exec `{c}`")
            }
            "code.exec" => "code.exec (Boa JS/TS sandbox)".into(),
            "scratchpad.edit" => format!("scratchpad.edit ({})", pick("mode")),
            "context.prune" => "context.prune (FreeHand)".into(),
            "task.list" => "task.list (.arh/tasks.json)".into(),
            "task.next" => "task.next (.arh/tasks.json)".into(),
            "task.add" => format!("task.add \"{}\"", pick("title")),
            "task.set_status" => format!("task.set_status {} -> {}", pick("id"), pick("status")),
            "task.expand" => format!("task.expand {}", pick("id")),
            _ => name.to_string(),
        }
    }

    fn on_tool_done(&self, name: &str, args: &Value, result: &ToolResult) {
        if name == "code.edit" && result.ok {
            if let Some(diff) = result.output["diff"].as_str() {
                if !diff.trim().is_empty() {
                    let path = args["path"].as_str().unwrap_or("edit").to_string();
                    let _ = self.tx.send(UiEvent::ToolDiff {
                        tab_id: self.tab_id,
                        path,
                        diff: diff.to_string(),
                    });
                }
            }
        }
    }

    fn on_approval_needed(&self, name: &str, approval_id: &str, reason: &str) {
        let _ = self.tx.send(UiEvent::ApprovalNeeded {
            id: approval_id.to_string(),
            tool: name.to_string(),
            reason: reason.to_string(),
        });
    }

    fn on_staged(&self, name: &str, approval_id: &str, tool: &str) {
        let _ = self.tx.send(UiEvent::ApprovalNeeded {
            id: approval_id.to_string(),
            tool: format!("{name} -> {tool}"),
            reason: "Staged by Code Mode sandbox".into(),
        });
    }
}

#[derive(Debug, Default, Clone)]
struct SessionMeter {
    turns: usize,
    tool_calls: usize,
    parallel_batches: usize,
    pruned_count: usize,
    ctx_tokens: u64,
    cache_pct: f64,
    cost_usd: f64,
    last_ms: u64,
}

#[derive(Debug, Clone)]
struct PendingApproval {
    id: String,
    tool: String,
    reason: String,
}

#[derive(Clone)]
struct UndoSnapshot {
    history: Vec<Message>,
    feed: Vec<FeedEntry>,
    snapshot: Option<WorkspaceSnapshot>,
}

/// Cheap invalidation keys for the live-view render caches — re-parsing markdown every frame is too slow.
#[derive(PartialEq)]
struct FeedKey {
    feed_len: usize,
    sig: u64,
    calm: bool,
    width: u16,
    theme: String,
    anim: usize,
}

#[derive(PartialEq)]
struct StreamKey {
    bucket: usize,
    len: usize,
    width: u16,
    theme: String,
}

struct SessionTab {
    id: usize,
    title: String,
    provider: String,
    model: String,
    mode: HarnessMode,
    plan_mode: bool,
    workdir: PathBuf,
    worktree: Option<WorktreeHandle>,
    history: Vec<Message>,
    feed: Vec<FeedEntry>,
    undo_stack: Vec<UndoSnapshot>,
    redo_stack: Vec<UndoSnapshot>,
    meter: SessionMeter,
    busy: bool,
    status_phase: String,
    streaming_buf: String,
    scroll_from_bottom: u16,
    last_assistant_text: String,
    /// Stable auto-checkpoint tag for Home → Recent (unique per tab creation).
    session_tag: String,
    /// Prompt typed while busy — auto-sends when the turn finishes (opencode-style queue).
    queued_prompt: Option<String>,
    /// Background compaction: summary written ahead of time, applied at the threshold.
    held_summary: Option<String>,
    summary_pending: bool,
    /// Agent-created or user-started board: dispatches get the work-the-board instruction.
    board_active: bool,
    graph_cache: Option<TaskGraph>,
    feed_cache: Option<(FeedKey, Vec<Line<'static>>)>,
    stream_cache: Option<(StreamKey, Vec<Line<'static>>)>,
}

impl SessionTab {
    fn new(
        id: usize,
        title: String,
        provider: String,
        model: String,
        mode: HarnessMode,
        workdir: PathBuf,
    ) -> Self {
        Self {
            id,
            title,
            provider,
            model,
            mode,
            plan_mode: false,
            workdir,
            worktree: None,
            history: vec![],
            feed: vec![],
            undo_stack: vec![],
            redo_stack: vec![],
            meter: SessionMeter::default(),
            busy: false,
            status_phase: "Ready".into(),
            streaming_buf: String::new(),
            scroll_from_bottom: 0,
            last_assistant_text: String::new(),
            session_tag: format!("s{}-{}", arh::osar_core::now_ms(), id),
            queued_prompt: None,
            held_summary: None,
            summary_pending: false,
            board_active: false,
            graph_cache: None,
            feed_cache: None,
            stream_cache: None,
        }
    }
}

/// Word/Windows-grade single-line text editor with `Shift+Arrow` char selection,
/// `Ctrl+Shift+Arrow` word selection, `Ctrl+A/C/X/V/Z/Y`, and mouse click-and-drag selection.
#[derive(Debug, Default, Clone)]
pub struct InputBuffer {
    pub text: String,
    pub cursor: usize,
    pub sel_anchor: Option<usize>,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
}

impl InputBuffer {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.sel_anchor?;
        if a == self.cursor {
            None
        } else {
            Some((a.min(self.cursor), a.max(self.cursor)))
        }
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (s, e) = self.selection()?;
        Some(&self.text[s..e])
    }

    pub fn clear_selection(&mut self) {
        self.sel_anchor = None;
    }

    pub fn set_text(&mut self, value: String) {
        self.save_undo();
        self.text = value;
        self.cursor = self.text.len();
        self.sel_anchor = None;
    }

    pub fn clear(&mut self) {
        if !self.text.is_empty() {
            self.save_undo();
        }
        self.text.clear();
        self.cursor = 0;
        self.sel_anchor = None;
    }

    pub fn select_all(&mut self) {
        if !self.text.is_empty() {
            self.sel_anchor = Some(0);
            self.cursor = self.text.len();
        }
    }

    fn save_undo(&mut self) {
        let snap = (self.text.clone(), self.cursor);
        if self.undo_stack.last() != Some(&snap) {
            self.undo_stack.push(snap);
            if self.undo_stack.len() > 100 {
                self.undo_stack.remove(0);
            }
        }
        self.redo_stack.clear();
    }

    fn delete_selection_raw(&mut self) -> bool {
        if let Some((s, e)) = self.selection() {
            self.text.drain(s..e);
            self.cursor = s;
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn insert_char(&mut self, c: char) {
        self.save_undo();
        self.delete_selection_raw();
        self.text.insert(self.cursor, c);
        self.cursor += c.len_utf8();
    }

    pub fn insert_str(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.save_undo();
        self.delete_selection_raw();
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    pub fn backspace(&mut self) {
        if self.selection().is_some() {
            self.save_undo();
            self.delete_selection_raw();
            return;
        }
        if self.cursor > 0 {
            self.save_undo();
            let prev = prev_char_boundary(&self.text, self.cursor);
            self.text.drain(prev..self.cursor);
            self.cursor = prev;
        }
    }

    pub fn delete_forward(&mut self) {
        if self.selection().is_some() {
            self.save_undo();
            self.delete_selection_raw();
            return;
        }
        if self.cursor < self.text.len() {
            self.save_undo();
            let next = next_char_boundary(&self.text, self.cursor);
            self.text.drain(self.cursor..next);
        }
    }

    pub fn move_to(&mut self, pos: usize, extend: bool) {
        let clamped = pos.min(self.text.len());
        if extend {
            if self.sel_anchor.is_none() {
                self.sel_anchor = Some(self.cursor);
            }
            self.cursor = clamped;
            if self.sel_anchor == Some(self.cursor) {
                self.sel_anchor = None;
            }
        } else {
            self.cursor = clamped;
            self.sel_anchor = None;
        }
    }

    pub fn move_left(&mut self, extend: bool, by_word: bool) {
        if !extend {
            if let Some((s, _)) = self.selection() {
                self.cursor = s;
                self.sel_anchor = None;
                return;
            }
        }
        let target = if by_word {
            prev_word_boundary(&self.text, self.cursor)
        } else {
            prev_char_boundary(&self.text, self.cursor)
        };
        self.move_to(target, extend);
    }

    pub fn move_right(&mut self, extend: bool, by_word: bool) {
        if !extend {
            if let Some((_, e)) = self.selection() {
                self.cursor = e;
                self.sel_anchor = None;
                return;
            }
        }
        let target = if by_word {
            next_word_boundary(&self.text, self.cursor)
        } else {
            next_char_boundary(&self.text, self.cursor)
        };
        self.move_to(target, extend);
    }

    pub fn move_home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        let end = self.text.len();
        self.move_to(end, extend);
    }

    pub fn cut(&mut self) -> Option<String> {
        if let Some(sel) = self.selected_text().map(str::to_string) {
            self.save_undo();
            self.delete_selection_raw();
            return Some(sel);
        }
        if !self.text.is_empty() {
            self.save_undo();
            let all = std::mem::take(&mut self.text);
            self.cursor = 0;
            self.sel_anchor = None;
            return Some(all);
        }
        None
    }

    pub fn undo(&mut self) -> bool {
        if let Some((prev_text, prev_cursor)) = self.undo_stack.pop() {
            self.redo_stack.push((self.text.clone(), self.cursor));
            self.text = prev_text;
            self.cursor = prev_cursor.min(self.text.len());
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some((next_text, next_cursor)) = self.redo_stack.pop() {
            self.undo_stack.push((self.text.clone(), self.cursor));
            self.text = next_text;
            self.cursor = next_cursor.min(self.text.len());
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn set_from_char_col(&mut self, char_col: usize, extend: bool) {
        let byte_idx = self
            .text
            .char_indices()
            .nth(char_col)
            .map(|(i, _)| i)
            .unwrap_or(self.text.len());
        self.move_to(byte_idx, extend);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScreenSelection {
    anchor: (u16, u16),
    focus: (u16, u16),
    dragging: bool,
}

impl ScreenSelection {
    fn normalized(&self) -> ((u16, u16), (u16, u16)) {
        let a = (self.anchor.1, self.anchor.0);
        let b = (self.focus.1, self.focus.0);
        if a <= b {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    fn is_non_empty(&self) -> bool {
        self.anchor != self.focus
    }
}

#[derive(Debug, Default, Clone)]
struct ScreenSnapshot {
    rows: Vec<String>,
}

impl ScreenSnapshot {
    fn extract_selection(&self, sel: &ScreenSelection) -> String {
        if !sel.is_non_empty() || self.rows.is_empty() {
            return String::new();
        }
        let ((c1, r1), (c2, r2)) = sel.normalized();
        let mut out = Vec::new();
        for r in r1..=r2 {
            let Some(line) = self.rows.get(r as usize) else {
                continue;
            };
            let chars: Vec<char> = line.chars().collect();
            let start = if r == r1 { (c1 as usize).min(chars.len()) } else { 0 };
            let end = if r == r2 {
                ((c2 as usize) + 1).min(chars.len())
            } else {
                chars.len()
            };
            if start <= end {
                let slice: String = chars[start..end].iter().collect();
                out.push(slice.trim_end().to_string());
            }
        }
        out.join("\n").trim().to_string()
    }
}

struct ScheduledJob {
    id: usize,
    label: String,
    prompt: String,
    handle: tokio::task::JoinHandle<()>,
}

struct TuiApp {
    harness: Arc<Harness>,
    workdir: PathBuf,
    user: String,
    tabs: Vec<SessionTab>,
    active_tab: usize,
    next_tab_id: usize,
    layout: LayoutMode,
    view: WorkspaceView,
    prefs: ThemePrefs,
    theme: ThemePalette,
    editor: InputBuffer,
    prompt_history: Vec<String>,
    prompt_hist_idx: Option<usize>,
    /// Highlighted row in the Recent chats list (landing / Table / Board / Gallery).
    recent_sel: Option<usize>,
    slash_cursor: usize,
    at_file_cursor: usize,
    workspace_files: Vec<(String, usize)>,
    tick: usize,
    toast: Option<(String, usize)>,
    composer_area: Rect,
    composer_cap: usize,
    composer_scroll: usize,
    composer_input_lines: u16,
    hero_icons_row: Option<u16>,
    composer_dragging: bool,
    screen_sel: Option<ScreenSelection>,
    screen_snap: ScreenSnapshot,
    schedules: Vec<ScheduledJob>,
    next_schedule_id: usize,
    pending_approvals: Vec<PendingApproval>,
    /// `/provider` connect flow or `/models` switcher, when open.
    wizard: Option<Wizard>,
    skin_picker_open: bool,
    skin_list: Vec<ThemePalette>,
    skin_cursor: usize,
    skin_before_modal: Option<ThemePalette>,
    home_open: bool,
    home_cursor: usize,
    home_items: Vec<SavedSession>,
    sessions_cache: Option<Vec<SavedSession>>,
    last_closed: Option<SessionTab>,
    recent_models: Vec<(String, String)>,
    composer_line_starts: Vec<usize>,
    should_quit: bool,
    tx: mpsc::UnboundedSender<UiEvent>,
    rx: mpsc::UnboundedReceiver<UiEvent>,
}

impl TuiApp {
    fn new(
        harness: Arc<Harness>,
        workdir: PathBuf,
        user: String,
        provider: Option<String>,
        model: Option<String>,
        mode: HarnessMode,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let providers: Vec<(String, String, String)> = harness
            .rt
            .llm
            .list()
            .into_iter()
            .map(|p| (p.id, p.kind, p.default_model))
            .collect();
        let saved_provider = harness
            .rt
            .store
            .setting("selected_provider")
            .filter(|id| harness.rt.llm.has(id));
        let saved_model = harness.rt.store.setting("selected_model");

        // No hardcoded default provider or model: use only what the user explicitly passed or saved.
        let active_provider = provider.or(saved_provider).unwrap_or_default();
        let active_model = model
            .or(saved_model)
            .unwrap_or_else(|| {
                providers
                    .iter()
                    .find(|p| !active_provider.is_empty() && p.0 == active_provider)
                    .map(|p| p.2.clone())
                    .unwrap_or_default()
            });
        let needs_initial_pick = active_provider.is_empty();
        let nothing_connected = providers.is_empty();

        let prefs = theme::load_prefs(&harness.data_dir, &workdir);
        let active_theme = theme::find_theme(&harness.data_dir, &prefs.skin);
        let tab1 = SessionTab::new(1, "main".into(), active_provider, active_model, mode, workdir.clone());
        let workspace_files = index_workspace_files(&workdir, 800);

        let mut app = Self {
            harness,
            workdir,
            user,
            tabs: vec![tab1],
            active_tab: 0,
            next_tab_id: 2,
            layout: LayoutMode::Minimal,
            view: WorkspaceView::Live,
            prefs,
            theme: active_theme,
            editor: InputBuffer::default(),
            prompt_history: vec![],
            prompt_hist_idx: None,
            recent_sel: None,
            slash_cursor: 0,
            at_file_cursor: 0,
            workspace_files,
            tick: 0,
            toast: None,
            composer_area: Rect::default(),
            composer_cap: 8,
            composer_scroll: 0,
            composer_input_lines: 1,
            hero_icons_row: None,
            composer_dragging: false,
            screen_sel: None,
            screen_snap: ScreenSnapshot::default(),
            schedules: vec![],
            next_schedule_id: 1,
            pending_approvals: vec![],
            wizard: None,
            skin_picker_open: false,
            skin_list: vec![],
            skin_cursor: 0,
            skin_before_modal: None,
            home_open: false,
            home_cursor: 0,
            home_items: vec![],
            sessions_cache: None,
            last_closed: None,
            recent_models: vec![],
            composer_line_starts: vec![0],
            should_quit: false,
            tx,
            rx,
        };
        app.refresh_system_message("");
        if needs_initial_pick {
            // First run: nothing connected -> connect flow; otherwise just pick a model.
            if nothing_connected {
                app.open_provider_wizard(None);
            } else {
                app.open_models_wizard(None, "");
            }
        }
        app
    }

    fn tab(&self) -> &SessionTab {
        &self.tabs[self.active_tab]
    }

    fn tab_mut(&mut self) -> &mut SessionTab {
        &mut self.tabs[self.active_tab]
    }

    /// Working-context budget (tokens) for a provider/model: the model's real window, capped by
    /// `ARH_WORKING_CONTEXT` (default 200K) so 1M-token models don't run every turn at full size.
    fn ctx_budget_for(&self, provider: &str, model: &str) -> usize {
        let agent = Agent { provider: provider.to_string(), model: model.to_string(), ..Default::default() };
        arh::arh_harness::context::working_context_budget(self.harness.rt.llm.context_tokens(&agent))
    }

    fn ctx_budget(&self) -> usize {
        let t = self.tab();
        self.ctx_budget_for(&t.provider, &t.model)
    }

    fn tab_by_id_mut(&mut self, id: usize) -> Option<&mut SessionTab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn tab_session(&self) -> String {
        format!("tab-{}", self.tab().id)
    }

    /// Global char index under a wrapped-composer screen position.
    fn composer_char_index(&self, col: u16, row: u16) -> usize {
        let line = row.saturating_sub(self.composer_area.y + 1) as usize + self.composer_scroll;
        let c = col.saturating_sub(self.composer_area.x + 4) as usize;
        self.composer_line_starts.get(line).copied().unwrap_or(line * self.composer_cap) + c
    }

    /// Cached per-session task graph; invalidated on background events and Enter commands.
    fn tab_graph(&mut self) -> TaskGraph {
        let sess = self.tab_session();
        let tab = self.tab_mut();
        if tab.graph_cache.is_none() {
            tab.graph_cache = Some(TaskGraph::load_for(&tab.workdir, Some(&sess)));
        }
        tab.graph_cache.clone().unwrap()
    }

    fn save_tab_graph(&mut self, g: &TaskGraph) {
        let sess = self.tab_session();
        let _ = g.save_for(&self.tab().workdir, Some(&sess));
        self.tab_mut().graph_cache = Some(g.clone());
    }

    /// Saved sessions are read from disk only when invalidated (turn end, commands, Home open).
    fn sessions_cached(&mut self) -> Vec<SavedSession> {
        if self.sessions_cache.is_none() {
            self.sessions_cache = Some(self.list_saved_sessions());
        }
        self.sessions_cache.clone().unwrap()
    }

    fn open_home(&mut self) {
        self.home_items = self.list_saved_sessions();
        self.sessions_cache = Some(self.home_items.clone());
        self.home_cursor = 0;
        self.home_open = true;
    }

    fn resume_session_new_tab(&mut self, snap: SavedSession) {
        self.new_tab(Some(snap.tag.clone()));
        {
            let tab = self.tab_mut();
            tab.provider = snap.provider;
            tab.model = snap.model;
            tab.history = snap.history;
            tab.feed = snap.feed;
            tab.session_tag = snap.tag.clone();
            tab.meter.ctx_tokens = estimate_tokens(&tab.history);
        }
        self.view = WorkspaceView::Live;
        let n = self.tab().history.len();
        self.push_system(format!("Resumed session `{}` ({n} messages) in a new tab.", snap.tag));
    }

    /// How many recent chats every view lists (and the selection can reach).
    const RECENT_N: usize = 8;

    /// The Recent chats list is on screen (landing, or a non-Live view) and the composer is empty.
    fn recent_pickable(&self) -> bool {
        !self.tab().busy && self.editor.is_empty() && (self.view != WorkspaceView::Live || self.tab().feed.is_empty())
    }

    /// Open a recent chat to read and continue it: in this tab while it is still empty, else in a new tab.
    fn open_recent(&mut self, idx: usize) {
        self.recent_sel = None;
        let Some(snap) = self.sessions_cached().into_iter().take(Self::RECENT_N).nth(idx) else {
            return;
        };
        // An untouched tab (landing screen: empty feed, only the system prompt in history) is reused.
        if !self.tab().feed.is_empty() || self.tab().busy {
            self.resume_session_new_tab(snap);
            return;
        }
        let tag = snap.tag.clone();
        {
            let tab = self.tab_mut();
            tab.title = snap.tag.clone();
            tab.session_tag = snap.tag.clone();
            tab.provider = snap.provider;
            tab.model = snap.model;
            tab.history = snap.history;
            tab.feed = snap.feed;
            tab.scroll_from_bottom = 0;
            tab.meter.ctx_tokens = estimate_tokens(&tab.history);
        }
        self.view = WorkspaceView::Live;
        self.refresh_system_message("");
        let n = self.tab().history.len();
        self.push_system(format!("Opened `{tag}` ({n} messages). Type below to continue this chat."));
    }

    /// Marker + tag style for a Recent row (highlighted when selected).
    fn recent_marker(&self, i: usize) -> (Span<'static>, Style) {
        if self.recent_sel == Some(i) {
            (
                Span::styled("  ▸ ", Style::default().fg(self.theme.accent.color()).add_modifier(Modifier::BOLD)),
                Style::default().fg(self.theme.accent_fg.color()).bg(self.theme.accent.color()).add_modifier(Modifier::BOLD),
            )
        } else {
            (
                Span::styled("  · ", Style::default().fg(self.theme.muted.color())),
                Style::default().fg(self.theme.fg.color()).add_modifier(Modifier::BOLD),
            )
        }
    }

    /// Hint under every Recent list.
    fn recent_hint(&self) -> Line<'static> {
        let t = if self.recent_sel.is_some() {
            "    ↑↓ move · Enter open & continue · Esc back to typing"
        } else {
            "    ↓ select a chat · Enter open · Ctrl+← all chats"
        };
        Line::from(Span::styled(t, Style::default().fg(self.theme.muted.color())))
    }

    /// Recent chats as table rows (Table view, and Board column), with selection highlight.
    fn recent_rows(&mut self, width: usize) -> Vec<Line<'static>> {
        let sessions = self.sessions_cached();
        let mut lines = vec![Line::from(Span::styled(
            "  Recent chats",
            Style::default().fg(self.theme.muted.color()).add_modifier(Modifier::BOLD),
        ))];
        if sessions.is_empty() {
            lines.push(Line::from(Span::styled(
                "    No chats yet. They save automatically after every reply.",
                Style::default().fg(self.theme.muted.color()),
            )));
            return lines;
        }
        for (i, s) in sessions.iter().take(Self::RECENT_N).enumerate() {
            let preview = s
                .feed
                .iter()
                .rev()
                .find_map(|e| match e {
                    FeedEntry::User(u) => Some(u.replace('\n', " ")),
                    _ => None,
                })
                .unwrap_or_default();
            let meta = format!("{} msgs · {}", s.history.len(), format_age(s.saved_at_ms));
            let room = width.saturating_sub(4 + 21 + meta.chars().count() + 3);
            let (marker, tag_style) = self.recent_marker(i);
            lines.push(Line::from(vec![
                marker,
                Span::styled(format!("{:<20}", s.tag.chars().take(20).collect::<String>()), tag_style),
                Span::raw(" "),
                Span::styled(preview.chars().take(room).collect::<String>(), Style::default().fg(self.theme.muted.color())),
                Span::styled(format!("  {meta}"), Style::default().fg(self.theme.border.color())),
            ]));
        }
        lines.push(self.recent_hint());
        lines
    }

    fn current_agent(&self) -> (Agent, bool) {
        let t = self.tab();
        let agent = Agent {
            id: "arh-cli".into(),
            name: "ARH".into(),
            provider: t.provider.clone(),
            model: t.model.clone(),
            tools: vec!["*".into()],
            ..Default::default()
        };
        let native = self.harness.rt.llm.agent_caps(&agent).native_tools;
        (agent, native)
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), self.tick.wrapping_add(60)));
    }

    fn filtered_slash_commands(&self) -> Vec<(&'static str, &'static str)> {
        if !self.editor.text.starts_with('/') || self.editor.text.contains(' ') {
            return vec![];
        }
        let q = self.editor.text.to_lowercase();
        SLASH_COMMANDS
            .iter()
            .copied()
            .filter(|(cmd, _)| cmd.starts_with(&q))
            .collect()
    }

    fn refresh_system_message(&mut self, query: &str) {
        let (agent, _) = self.current_agent();
        let mode = self.tab().mode;
        let plan_mode = self.tab().plan_mode;
        let mut sys = self
            .harness
            .build_system_prompt(query, &agent, Some(&self.workdir), mode);
        for fname in ["ARH.md", "AGENTS.md", "CLAUDE.md"] {
            let p = self.workdir.join(fname);
            if p.is_file() {
                if let Ok(body) = std::fs::read_to_string(&p) {
                    let cut: String = body.chars().take(4000).collect();
                    sys.push_str(&format!("\n\nProject Instructions ({fname}):\n{cut}"));
                    break;
                }
            }
        }
        if plan_mode {
            sys.push_str("\n\n[PLAN MODE ACTIVE]: You are in read-only planning mode. Inspect the workspace and output a concrete, step-by-step plan without mutating files or running write/external commands.");
        }
        let refs = load_references(&self.workdir);
        if !refs.is_empty() {
            sys.push_str("\n\nNamed references (the user can attach them with @alias; inspect paths with your tools):");
            for (a, p, d) in &refs {
                sys.push_str(&format!("\n- @{a} → {p}{}", if d.is_empty() { String::new() } else { format!(" — {d}") }));
            }
        }
        let tab = self.tab_mut();
        if let Some(first) = tab.history.first_mut() {
            *first = Message::system(sys);
        } else {
            tab.history.push(Message::system(sys));
        }
        tab.meter.ctx_tokens = estimate_tokens(&tab.history);
    }

    fn push_system(&mut self, msg: impl Into<String>) {
        let tab = self.tab_mut();
        tab.feed.push(FeedEntry::System(msg.into()));
        tab.scroll_from_bottom = 0;
    }

    fn active_at_query(&self) -> Option<(usize, String)> {
        active_at_token(&self.editor.text, self.editor.cursor)
    }

    fn filtered_at_files(&self) -> Vec<(String, usize)> {
        let Some((_, query)) = self.active_at_query() else {
            return vec![];
        };
        fuzzy_match_files(&self.workspace_files, &query, 10)
    }

    fn complete_at_file(&mut self, rel_path: &str) {
        if let Some((start, _)) = self.active_at_query() {
            let end = self.editor.cursor;
            let replacement = format!("@{rel_path} ");
            self.editor.text.replace_range(start..end, &replacement);
            self.editor.cursor = start + replacement.len();
            self.editor.clear_selection();
            self.at_file_cursor = 0;
        }
    }

    fn save_undo_point(&mut self) {
        let wd = self.tab().workdir.clone();
        let tab_id = self.tab().id;
        let tx = self.tx.clone();
        {
            let tab = self.tab_mut();
            tab.undo_stack.push(UndoSnapshot {
                history: tab.history.clone(),
                feed: tab.feed.clone(),
                snapshot: None,
            });
            if tab.undo_stack.len() > 20 {
                tab.undo_stack.remove(0);
            }
            tab.redo_stack.clear();
        }
        // Workspace capture (git shadow index / file copy) is slow on big repos — never block
        // the UI thread on it; attach the snapshot to the undo point when it lands.
        tokio::spawn(async move {
            if let Ok(Ok(snap)) = tokio::task::spawn_blocking(move || WorkspaceSnapshot::capture(&wd)).await {
                let _ = tx.send(UiEvent::UndoSnapshotReady { tab_id, snapshot: snap });
            }
        });
    }

    fn new_tab(&mut self, custom_title: Option<String>) {
        let wd = self.workdir.clone();
        self.new_tab_with_worktree(custom_title, wd, None);
    }

    fn new_tab_with_worktree(
        &mut self,
        custom_title: Option<String>,
        workdir: PathBuf,
        worktree: Option<WorktreeHandle>,
    ) {
        let (provider, model, mode) = {
            let cur = self.tab();
            (cur.provider.clone(), cur.model.clone(), cur.mode)
        };
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = custom_title
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("tab-{id}"));
        let mut tab = SessionTab::new(id, title, provider, model, mode, workdir);
        tab.worktree = worktree;
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.refresh_system_message("");
        if self.tabs.len() > 1 {
            self.layout = LayoutMode::Studio;
        }
    }

    fn close_active_tab(&mut self) {
        if self.tabs.len() <= 1 {
            self.push_system("Cannot close the last remaining session tab.");
            return;
        }
        let closed = self.tabs.remove(self.active_tab);
        self.last_closed = Some(closed);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
    }

    fn reopen_closed_tab(&mut self) {
        if let Some(tab) = self.last_closed.take() {
            self.tabs.push(tab);
            self.active_tab = self.tabs.len() - 1;
            self.push_system("Reopened the last closed session tab (Ctrl+Shift+T).");
        } else {
            self.push_system("No recently closed tab.");
        }
    }

    /// F2 cycles recently used models (opencode-style).
    fn cycle_recent_model(&mut self) {
        if self.recent_models.is_empty() {
            self.push_system("No recent models yet — pick one with /models (Ctrl+P).");
            return;
        }
        let cur = (self.tab().provider.clone(), self.tab().model.clone());
        let start = self.recent_models.iter().position(|m| *m == cur).map(|i| i + 1).unwrap_or(0);
        for k in 0..self.recent_models.len() {
            let idx = (start + k) % self.recent_models.len();
            let (p, m) = self.recent_models[idx].clone();
            if (p.clone(), m.clone()) != cur && self.harness.rt.llm.has(&p) {
                {
                    let tab = self.tab_mut();
                    tab.provider = p.clone();
                    tab.model = m.clone();
                }
                self.persist_selection(&p, &m);
                self.push_system(format!("Model: {p} / {m} (F2 cycles recent)"));
                return;
            }
        }
        self.push_system("Only one recent model available.");
    }

    /// Edit the current prompt in $VISUAL/$EDITOR (notepad/vi fallback), opencode-style.
    fn open_external_editor(&mut self) {
        let editor = std::env::var("VISUAL")
            .or_else(|_| std::env::var("EDITOR"))
            .unwrap_or_else(|_| if cfg!(windows) { "notepad".into() } else { "vi".into() });
        let path = std::env::temp_dir().join(format!("arh-prompt-{}.md", arh::osar_core::now_ms()));
        if std::fs::write(&path, &self.editor.text).is_err() {
            self.push_system("Could not write the temp prompt file.");
            return;
        }
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        let status = Command::new(&editor).arg(&path).status();
        let _ = execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture);
        let _ = enable_raw_mode();
        match status {
            Ok(s) if s.success() => {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    self.editor.set_text(text.trim_end().to_string());
                    self.push_system("Prompt loaded from editor — press Enter to send.");
                }
            }
            _ => self.push_system(format!("Editor `{editor}` failed to launch.")),
        }
        let _ = std::fs::remove_file(&path);
    }

    fn next_tab(&mut self) {
        if self.tabs.len() > 1 {
            self.active_tab = (self.active_tab + 1) % self.tabs.len();
        }
    }

    fn persist_selection(&mut self, provider: &str, model: &str) {
        if !provider.is_empty() {
            let _ = self.harness.rt.store.set_setting("selected_provider", provider);
            let _ = self.harness.rt.store.set_setting("default_provider", provider);
        }
        let _ = self.harness.rt.store.set_setting("selected_model", model);
        if !model.is_empty() {
            let entry = (provider.to_string(), model.to_string());
            self.recent_models.retain(|m| *m != entry);
            self.recent_models.insert(0, entry);
            self.recent_models.truncate(8);
        }
    }

    // ------------------------------------------------------------------ /provider + /models
    fn conn_infos(&self) -> Vec<ConnInfo> {
        self.harness
            .rt
            .llm
            .list()
            .into_iter()
            .map(|c| ConnInfo { id: c.id, preset: c.preset, cli_tool: c.cli_tool, default_model: c.default_model })
            .collect()
    }

    /// `/provider [id]`: connect flow. With an id, jumps straight to that provider's sign-in methods.
    fn open_provider_wizard(&mut self, jump: Option<&str>) {
        self.skin_picker_open = false;
        let mut w = Wizard::providers(pw::build_catalog(&self.conn_infos()));
        match jump.map(str::trim).filter(|q| !q.is_empty()) {
            Some(q) => match w.find_provider(q) {
                Some(entry) => {
                    self.wizard = Some(w);
                    self.wizard_choose_provider(entry, true);
                }
                None => {
                    w.filter = q.to_string();
                    w.message = Some((format!("No provider named `{q}`; showing search results."), false));
                    self.wizard = Some(w);
                }
            },
            None => self.wizard = Some(w),
        }
    }

    /// `/models [search]`: models from connected providers only, each list fetched live.
    fn open_models_wizard(&mut self, scope: Option<String>, filter: &str) {
        self.skin_picker_open = false;
        let conn = self.conn_infos();
        if conn.is_empty() {
            self.open_provider_wizard(None);
            if let Some(w) = &mut self.wizard {
                w.message = Some(("No providers connected yet. Pick one to connect first.".into(), false));
            }
            return;
        }
        let mut w = Wizard::models(pw::build_catalog(&conn), &conn, scope);
        w.filter = filter.trim().to_string();
        let (p, m) = (self.tab().provider.clone(), self.tab().model.clone());
        w.focus_model(&p, &m);
        // Slow CLIs (Antigravity cold-starts in ~12s) show their last known list immediately.
        for c in &conn {
            if let Some(cached) = self
                .harness
                .rt
                .store
                .setting(&format!("models_cache:{}", c.id))
                .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            {
                w.seed_models(&c.id, cached);
            }
        }
        self.wizard = Some(w);
        for c in conn {
            let rt = self.harness.rt.clone();
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let result: Result<Vec<String>, String> = rt
                    .llm
                    .models(&c.id)
                    .await
                    .map(|v| v.into_iter().map(|m| m.id).collect())
                    .map_err(|e| e.to_string());
                if let Ok(list) = &result {
                    if list.len() > 1 {
                        if let Ok(js) = serde_json::to_string(list) {
                            let _ = rt.store.set_setting(&format!("models_cache:{}", c.id), &js);
                        }
                    }
                }
                let _ = tx.send(UiEvent::WizardModels { provider: c.id, result });
            });
        }
    }

    /// Show the sign-in methods for `entry`. With `auto`, a provider that has exactly one
    /// non-destructive method (local Ollama, key-only Groq…) skips the menu.
    fn wizard_choose_provider(&mut self, entry: ProviderEntry, auto: bool) {
        let methods = pw::methods_for(&entry, &|v| std::env::var(v).is_ok_and(|s| !s.is_empty()));
        let single = methods.len() == 1 && methods[0] != AuthMethod::Disconnect;
        if single && !auto {
            // Backing out of the only method returns to the provider list instead of looping.
            if let Some(w) = &mut self.wizard {
                w.message = None;
                w.step = WizStep::Providers { cursor: 0 };
            }
            return;
        }
        let first = methods[0].clone();
        if let Some(w) = &mut self.wizard {
            w.message = None;
            w.step = WizStep::Methods { entry: entry.clone(), methods, cursor: 0 };
        }
        if single {
            self.wizard_apply_method(entry, first);
        }
    }

    fn wizard_error(&mut self, msg: impl Into<String>) {
        if let Some(w) = &mut self.wizard {
            w.message = Some((msg.into(), true));
        }
    }

    fn wizard_apply_method(&mut self, entry: ProviderEntry, method: AuthMethod) {
        use arh::osar_llm::ProviderConfig;
        match method {
            AuthMethod::ApiKey => {
                if let Some(w) = &mut self.wizard {
                    w.message = None;
                    w.step = WizStep::KeyInput { entry, input: String::new() };
                }
            }
            AuthMethod::EnvKey(_) | AuthMethod::Local => {
                let cfg = ProviderConfig { id: entry.key.clone(), preset: entry.key.clone(), ..Default::default() };
                match self.harness.rt.llm.add_provider(cfg, None) {
                    Ok(()) => self.wizard_connected(&entry.key, None),
                    Err(e) => self.wizard_error(format!("Could not connect {}: {e}", entry.label)),
                }
            }
            AuthMethod::Cli(i) => {
                let t = &pw::CLI_TOOLS[i];
                if arh::osar_llm::adapters::which(t.bin).is_none() {
                    self.wizard_error(format!(
                        "`{}` is not on PATH. Install {}, sign in with `{}`, then try again.",
                        t.bin,
                        t.name,
                        t.login.join(" ")
                    ));
                    return;
                }
                let cfg = ProviderConfig {
                    id: format!("cli:{}", t.tool),
                    kind: "cli".into(),
                    preset: "cli".into(),
                    cli_tool: t.tool.into(),
                    default_model: t.default_model.into(),
                    ..Default::default()
                };
                let id = cfg.id.clone();
                match self.harness.rt.llm.add_provider(cfg, None) {
                    Ok(()) => self.wizard_connected(&id, Some(i)),
                    Err(e) => self.wizard_error(format!("Could not connect {}: {e}", t.name)),
                }
            }
            AuthMethod::Disconnect => {
                let mut removed = vec![];
                for id in entry.connected.iter().filter(|id| !id.starts_with("cli:")) {
                    match self.harness.rt.llm.remove_provider(id) {
                        Ok(()) => removed.push(id.clone()),
                        Err(e) => {
                            self.wizard_error(format!("Could not remove {id}: {e}"));
                            return;
                        }
                    }
                }
                for tab in self.tabs.iter_mut() {
                    if removed.contains(&tab.provider) {
                        tab.provider.clear();
                        tab.model.clear();
                    }
                }
                let saved = self.harness.rt.store.setting("selected_provider").unwrap_or_default();
                if removed.contains(&saved) {
                    for k in ["selected_provider", "default_provider", "selected_model"] {
                        let _ = self.harness.rt.store.set_setting(k, "");
                    }
                }
                self.push_system(format!("Disconnected {} ({}); key removed from keychain.", entry.label, removed.join(", ")));
                self.open_provider_wizard(None);
                if let Some(w) = &mut self.wizard {
                    w.message = Some((format!("Disconnected {}.", entry.label), false));
                }
            }
        }
    }

    fn wizard_submit_key(&mut self, entry: ProviderEntry, key: String) {
        if key.chars().count() < 8 || key.contains(char::is_whitespace) {
            self.wizard_error("That doesn't look like a complete API key.");
            return;
        }
        let cfg = arh::osar_llm::ProviderConfig { id: entry.key.clone(), preset: entry.key.clone(), ..Default::default() };
        match self.harness.rt.llm.add_provider(cfg, Some(&key)) {
            Ok(()) => self.wizard_connected(&entry.key, None),
            Err(e) => self.wizard_error(format!("Could not save key: {e}")),
        }
    }

    /// After any successful connect: jump to `/models` scoped to the new provider (opencode-style).
    fn wizard_connected(&mut self, id: &str, login: Option<usize>) {
        let label = self
            .harness
            .rt
            .llm
            .get(id)
            .map(|(_, c)| pw::config_label(&c.id, &c.preset, &c.cli_tool))
            .unwrap_or_else(|| id.to_string());
        self.push_system(format!("Connected {label}. Pick a model now, or later with /models (Ctrl+P)."));
        self.open_models_wizard(Some(id.to_string()), "");
        if let Some(w) = &mut self.wizard {
            w.login_hint = login;
            w.message = Some((
                match login {
                    Some(i) => format!(
                        "✓ {label} connected via your existing {} login. Not signed in? Ctrl+L opens `{}`.",
                        pw::CLI_TOOLS[i].name,
                        pw::CLI_TOOLS[i].login.join(" ")
                    ),
                    None => format!("✓ {label} connected. Fetching its models…"),
                },
                false,
            ));
        }
    }

    fn wizard_launch_login(&mut self, i: usize) {
        let t = &pw::CLI_TOOLS[i];
        #[cfg(windows)]
        let spawned = Command::new("cmd")
            .args(["/C", "start", "", "cmd", "/K"])
            .args(t.login)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ());
        #[cfg(not(windows))]
        let spawned: io::Result<()> = Err(io::Error::other("no terminal launcher"));
        let msg = match spawned {
            Ok(()) => format!("Opened `{}` in a new window. Finish signing in there, then pick a model.", t.login.join(" ")),
            Err(_) => format!("Run `{}` in another terminal, then pick a model.", t.login.join(" ")),
        };
        if let Some(w) = &mut self.wizard {
            w.message = Some((msg, false));
        }
    }

    fn wizard_select_model(&mut self, provider: String, model: String) {
        {
            let tab = self.tab_mut();
            tab.provider = provider.clone();
            tab.model = model.clone();
        }
        self.persist_selection(&provider, &model);
        self.refresh_system_message("");
        let label = self
            .harness
            .rt
            .llm
            .get(&provider)
            .map(|(_, c)| pw::config_label(&c.id, &c.preset, &c.cli_tool))
            .unwrap_or_else(|| provider.clone());
        self.push_system(format!("Model → {model} via {label}"));
        self.wizard = None;
    }

    /// All keys go to the open wizard (it owns text input, so Ctrl+V pastes into it).
    fn handle_wizard_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V')) {
            match paste_from_clipboard() {
                Ok(s) => {
                    if let Some(w) = &mut self.wizard {
                        w.paste(&s);
                    }
                }
                Err(e) => self.wizard_error(format!("Paste failed: {e}")),
            }
            return;
        }
        if ctrl && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C') | KeyCode::Char('p') | KeyCode::Char('P')) {
            self.wizard = None;
            return;
        }
        let Some(w) = self.wizard.as_mut() else { return };
        match w.on_key(key) {
            WizAction::None => {}
            WizAction::Close => self.wizard = None,
            WizAction::ChooseProvider(e) => self.wizard_choose_provider(e, true),
            WizAction::BackToMethods(e) => self.wizard_choose_provider(e, false),
            WizAction::PickMethod(e, m) => self.wizard_apply_method(e, m),
            WizAction::SubmitKey(e, k) => self.wizard_submit_key(e, k),
            WizAction::SelectModel(p, m) => self.wizard_select_model(p, m),
            WizAction::LaunchLogin(i) => self.wizard_launch_login(i),
            WizAction::OpenConnect => self.open_provider_wizard(None),
        }
    }

    fn dispatch_prompt(&mut self, mut prompt: String, detached: bool) {
        if self.tab().provider.trim().is_empty() {
            self.open_models_wizard(None, "");
            self.set_toast("Pick a model first (/models), or connect one with /provider");
            return;
        }
        self.view = WorkspaceView::Live;
        if self.tab().board_active && !detached && !self.tab().plan_mode {
            prompt.push_str(
                "\n\n[SESSION TASK BOARD ACTIVE] Work this session's board end-to-end: loop `task.next` → execute → verify with local probes → `task.set_status` done, until no unblocked tasks remain. Then give a concise completion summary.",
            );
        }
        let tab_workdir = self.tab().workdir.clone();
        let expanded_prompt = expand_at_file_mentions(&tab_workdir, &prompt);
        if !detached {
            self.save_undo_point();
            self.tab_mut().feed.push(FeedEntry::User(prompt.clone()));
            self.refresh_system_message(&prompt);
            self.tab_mut().history.push(Message::user(&expanded_prompt));
        } else {
            self.tab_mut()
                .feed
                .push(FeedEntry::User(format!("[/btw] {prompt}")));
        }

        let (agent, native) = self.current_agent();
        let tab_id = self.tab().id;
        let plan_mode = self.tab().plan_mode;
        let messages = if detached {
            let sys = self
                .tab()
                .history
                .first()
                .cloned()
                .unwrap_or_else(|| Message::system("You are ARH."));
            vec![sys, Message::user(&expanded_prompt)]
        } else {
            self.tab().history.clone()
        };

        // Same profile as the system prompt (FreeHand lean / core / full). Read-only modes need the
        // read tools even when the lean profile would only offer the shell, so they pick from all.
        let tools = if plan_mode || detached {
            let mut t = self.harness.rt.tools.specs();
            t.retain(|t| t.risk == Risk::Read);
            t
        } else {
            // "hi"/"thanks" -> no tool schemas this turn (minimal cost); work -> full profile.
            let mut t = self.harness.tools_for_message(&agent, self.tab().mode, &prompt, &self.tab().history);
            // The board instruction tells the model to loop `task.next`: it must have those tools.
            if self.tab().board_active && !t.is_empty() {
                for s in self.harness.task_tools() {
                    if !t.iter().any(|x| x.name == s.name) {
                        t.push(s);
                    }
                }
                t.sort_by(|a, b| a.name.cmp(&b.name));
            }
            t
        };
        let read_tool_names: std::collections::HashSet<String> = tools
            .iter()
            .filter(|t| t.risk == Risk::Read)
            .map(|t| t.name.clone())
            .collect();

        let req = LlmRequest {
            messages,
            cache_system: true,
            max_tokens: None,
            timeout_secs: Some(900),
            ..Default::default()
        };
        let mut principal = Principal::user(&self.user);
        principal.job_id = Some(format!("tab-{tab_id}"));
        let cx = Ctx {
            principal,
            workdir: Some(tab_workdir),
            ..Default::default()
        };
        let cfg = LoopConfig {
            tools,
            granted_patterns: vec!["*".into()],
            native_tools: native,
            ..Default::default()
        };

        {
            let tab = self.tab_mut();
            tab.busy = true;
            tab.status_phase = if detached {
                "Answering /btw side question…".into()
            } else if plan_mode {
                "Planning (read-only)…".into()
            } else {
                "Thinking…".into()
            };
            tab.streaming_buf.clear();
        }

        let harness = self.harness.clone();
        let mem_prompt = prompt.clone();
        let tx = self.tx.clone();
        let tx_think = self.tx.clone();
        let tx_chunk = self.tx.clone();
        let tx_hook = self.tx.clone();

        tokio::spawn(async move {
            let hook = TuiToolHook {
                tab_id,
                tx: tx_hook,
            };
            let on_think = move |msg: String, kind: &str| match kind {
                "phase" => {
                    let _ = tx_think.send(UiEvent::ThinkPhase { tab_id, phase: msg });
                }
                "text" => {
                    let _ = tx_think.send(UiEvent::ThinkText { tab_id, text: msg });
                }
                "tool" => {
                    if let Ok(v) = serde_json::from_str::<Value>(&msg) {
                        let name = v["name"].as_str().unwrap_or("").to_string();
                        let is_read = read_tool_names.contains(&name);
                        let _ = tx_think.send(UiEvent::ToolStart {
                            tab_id,
                            name,
                            label: v["label"].as_str().unwrap_or(&msg).into(),
                            is_read,
                        });
                    }
                }
                "tool_done" => {
                    if let Ok(v) = serde_json::from_str::<Value>(&msg) {
                        let _ = tx_think.send(UiEvent::ToolDone {
                            tab_id,
                            name: v["name"].as_str().unwrap_or("").into(),
                            status: v["status"].as_str().unwrap_or("done").into(),
                        });
                    }
                }
                _ => {}
            };
            let on_chunk = move |chunk: String| {
                let _ = tx_chunk.send(UiEvent::Chunk { tab_id, chunk });
            };

            match harness.run_with_memory(&mem_prompt, &agent, &cx, req, cfg, &hook, &on_think, &on_chunk).await {
                Ok(res) => {
                    let _ = tx.send(UiEvent::TurnDone {
                        tab_id,
                        text: res.response.text,
                        model: res.response.model,
                        turns: res.turns_used,
                        tools: res.tool_calls_made,
                        parallel: res.parallel_batches,
                        pruned: res.pruned_count,
                        cache_pct: res.cache_hit_ratio * 100.0,
                        cost_usd: res.cost_usd,
                        elapsed_ms: res.elapsed_ms,
                        ctx_tokens: res.response.usage.input_tokens,
                        detached,
                    });
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Error {
                        tab_id,
                        err: e.to_string(),
                    });
                }
            }
        });
    }

    fn handle_submit(&mut self) {
        let matches = self.filtered_slash_commands();
        if !matches.is_empty() && !matches.iter().any(|(c, _)| *c == self.editor.text.as_str()) {
            let picked = matches[self.slash_cursor.min(matches.len() - 1)].0;
            self.editor.set_text(picked.to_string());
        }

        let text = self.editor.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        if self.tab().busy {
            // opencode-style queue: the prompt auto-sends when the running turn finishes.
            self.tab_mut().queued_prompt = Some(text);
            self.editor.clear();
            self.set_toast("Queued — sends when the current turn finishes");
            return;
        }
        self.editor.clear();
        self.slash_cursor = 0;
        self.prompt_hist_idx = None;
        self.screen_sel = None;
        if self.prompt_history.last().map(|s| s.as_str()) != Some(text.as_str()) {
            self.prompt_history.push(text.clone());
        }
        self.tab_mut().scroll_from_bottom = 0;

        if text.starts_with('/') {
            self.handle_slash_command(&text);
            return;
        }

        self.dispatch_prompt(text, false);
    }

    fn sessions_dir(&self) -> PathBuf {
        let d = self.harness.data_dir.join("sessions");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn list_saved_sessions(&self) -> Vec<SavedSession> {
        let dir = self.sessions_dir();
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                if e.path().extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(raw) = std::fs::read_to_string(e.path()) {
                        if let Ok(s) = serde_json::from_str::<SavedSession>(&raw) {
                            out.push(s);
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| b.saved_at_ms.cmp(&a.saved_at_ms));
        out
    }

    fn handle_slash_command(&mut self, raw: &str) {
        let mut parts = raw.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("").to_lowercase();
        let arg = parts.next().unwrap_or("").trim();
        let tab_id = self.tab().id;

        match cmd.as_str() {
            "/quit" | "/exit" => self.should_quit = true,
            "/goal" => {
                if arg.is_empty() {
                    self.push_system("Usage: /goal <objective> — autonomous goal-driven mode until verified by probes.");
                    return;
                }
                let prompt = format!(
                    "[GOAL MODE — AUTONOMOUS UNTIL VERIFIED]\n\
                     Objective: {arg}\n\n\
                     Instructions:\n\
                     1. Decompose the objective into concrete tasks in `.arh/tasks.json` (via `task.add` / `task.list`) if multiple steps are needed.\n\
                     2. Execute methodically, batching read/search operations with `code.exec` where helpful.\n\
                     3. Do NOT stop early — run real local verification probes (`shell.exec`) and fix every error until every criterion passes.\n\
                     4. Mark completed tasks done via `task.set_status` and report concise proof of completion."
                );
                self.dispatch_prompt(prompt, false);
            }
            "/grill-me" => {
                if arg.is_empty() {
                    self.push_system("Usage: /grill-me <idea or feature> — interactive interview to align design before coding.");
                    return;
                }
                let prompt = format!(
                    "[GRILL-ME INTERVIEW MODE]\n\
                     Topic: {arg}\n\n\
                     Do NOT write code or modify files yet. Act as a sharp principal architect conducting an interactive design interview:\n\
                     - Inspect any relevant workspace files first (read-only) so you never ask obvious questions.\n\
                     - Ask 1 to 3 crisp, high-leverage design questions (with a recommended default for each) covering scope, edge cases, data model, or UX trade-offs.\n\
                     - Keep it concise and wait for my answers before proposing the final plan."
                );
                self.dispatch_prompt(prompt, false);
            }
            "/boost" => {
                if arg.is_empty() {
                    self.push_system("Usage: /boost <complex task> — deep thinking, multi-angle review & rigorous verification.");
                    return;
                }
                let prompt = format!(
                    "[BOOST MODE — DEEP ARCHITECTURE & RIGOROUS VERIFICATION]\n\
                     Task: {arg}\n\n\
                     Apply maximum engineering rigor:\n\
                     1. Think through 2+ architectural approaches, trade-offs, security boundaries, and failure modes before editing.\n\
                     2. Inspect all call sites and contracts before making surgical changes.\n\
                     3. Add thorough unit/integration tests covering edge cases.\n\
                     4. Run full workspace tests/build probes and double-check every diff line before finishing."
                );
                self.dispatch_prompt(prompt, false);
            }
            "/learn" => {
                if arg.is_empty() {
                    self.push_system("Usage: /learn <rule, preference, or correction> — persists into ARH.md & local memory.");
                    return;
                }
                let rule = arg.to_string();
                let arh_md = self.workdir.join("ARH.md");
                let existing = std::fs::read_to_string(&arh_md).unwrap_or_else(|_| {
                    "# ARH.md — Project Instructions\n\n## Learned Rules\n".to_string()
                });
                let updated = if existing.contains("## Learned Rules") {
                    format!("{}\n- {}\n", existing.trim_end(), rule)
                } else {
                    format!("{}\n\n## Learned Rules\n- {}\n", existing.trim_end(), rule)
                };
                match std::fs::write(&arh_md, updated) {
                    Ok(_) => {
                        self.refresh_system_message("");
                        let mem = self.harness.mem.clone();
                        let tx = self.tx.clone();
                        let rule_clone = rule.clone();
                        tokio::spawn(async move {
                            let _ = mem
                                .add(
                                    "local",
                                    arh::arh_memory::Kind::Preference,
                                    &rule_clone,
                                    arh::arh_memory::AddOpts::default(),
                                )
                                .await;
                            let _ = tx.send(UiEvent::SystemNotice {
                                tab_id,
                                msg: format!("Learned and persisted into ARH.md + local memory:\n• {rule_clone}"),
                            });
                        });
                    }
                    Err(e) => self.push_system(format!("Failed to update ARH.md: {e}")),
                }
            }
            "/schedule" => self.handle_schedule_command(arg),
            "/teamwork" => {
                if arg.is_empty() {
                    self.push_system("Usage: /teamwork <objective> — spawns Architect, Builder, and Reviewer tabs in Studio Mode.");
                    return;
                }
                self.layout = LayoutMode::Studio;
                let roles = [
                    (
                        "architect",
                        format!(
                            "[TEAMWORK — ARCHITECT] Objective: {arg}\n\
                             Inspect the workspace, map dependencies/risks, and write a crisp file-by-file blueprint + tasks into `.arh/tasks.json`."
                        ),
                    ),
                    (
                        "builder",
                        format!(
                            "[TEAMWORK — BUILDER] Objective: {arg}\n\
                             Focus on clean implementation and unit tests for the core deliverable. Verify with local build/test probes."
                        ),
                    ),
                    (
                        "reviewer",
                        format!(
                            "[TEAMWORK — REVIEWER] Objective: {arg}\n\
                             Audit architecture, security, edge cases, and regressions across the workspace; report concrete findings."
                        ),
                    ),
                ];
                let mut isolated_count = 0usize;
                for (name, prompt) in roles {
                    let wt = WorktreeManager::create(&self.workdir, name).ok();
                    let (tab_wd, wt_opt) = match wt {
                        Some(h) if h.isolated => {
                            isolated_count += 1;
                            (h.path.clone(), Some(h))
                        }
                        _ => (self.workdir.clone(), None),
                    };
                    self.new_tab_with_worktree(Some(name.into()), tab_wd, wt_opt);
                    self.dispatch_prompt(prompt, false);
                }
                self.set_toast(if isolated_count > 0 {
                    format!("Spawned 3 Teamwork tabs ({isolated_count} isolated git worktrees)")
                } else {
                    "Spawned 3 Teamwork tabs (Ctrl+Tab to cycle)".into()
                });
            }
            "/worktree" => {
                let mut sub = arg.splitn(2, ' ');
                let action = sub.next().unwrap_or("").to_lowercase();
                let target = sub.next().unwrap_or("").trim();
                match action.as_str() {
                    "" | "list" => {
                        let list = WorktreeManager::list(&self.workdir);
                        if list.is_empty() {
                            self.push_system("No isolated ARH worktrees active. Run `/teamwork <objective>` in a git repo.");
                        } else {
                            let lines: Vec<String> = list
                                .iter()
                                .map(|w| format!("• {} [{}] -> {}", w.name, w.branch, w.path.display()))
                                .collect();
                            self.push_system(format!("Active Git Worktrees ({}):\n{}", list.len(), lines.join("\n")));
                        }
                    }
                    "diff" => {
                        let list = WorktreeManager::list(&self.workdir);
                        let matched: Vec<_> = list
                            .into_iter()
                            .filter(|w| target.is_empty() || w.name.eq_ignore_ascii_case(target))
                            .collect();
                        if matched.is_empty() {
                            self.push_system("No matching worktree found.");
                        } else {
                            let mut out = String::new();
                            for w in matched {
                                if let Ok(s) = WorktreeManager::diff_stat(&w) {
                                    out.push_str(&s);
                                    out.push('\n');
                                }
                            }
                            self.push_system(out.trim().to_string());
                        }
                    }
                    "merge" => {
                        let list = WorktreeManager::list(&self.workdir);
                        if let Some(w) = list.into_iter().find(|w| w.name.eq_ignore_ascii_case(target)) {
                            match WorktreeManager::merge_into_current(&self.workdir, &w) {
                                Ok(msg) => self.push_system(msg),
                                Err(e) => self.push_system(format!("Worktree merge failed: {e}")),
                            }
                        } else {
                            self.push_system("Usage: /worktree merge <name>");
                        }
                    }
                    "clean" | "rm" => {
                        let list = WorktreeManager::list(&self.workdir);
                        let targets: Vec<_> = list
                            .into_iter()
                            .filter(|w| target.is_empty() || target == "all" || w.name.eq_ignore_ascii_case(target))
                            .collect();
                        let n = targets.len();
                        for w in targets {
                            let _ = WorktreeManager::cleanup(&self.workdir, &w);
                        }
                        self.push_system(format!("Cleaned up {n} worktree(s)."));
                    }
                    _ => self.push_system("Usage: /worktree [list|diff [name]|merge <name>|clean [name|all]]"),
                }
            }
            "/optimize" => {
                let dry = arg.contains("dry");
                let rep = run_optimization_cycle(&self.harness, dry);
                self.push_system(format!(
                    "ARH Closed-Loop Optimizer (RRSI + SkillOpt):\n\
                     • Jobs scanned: {}  ·  Failures analyzed: {}\n\
                     • Proposed edits: {}  ·  Critic passed: {}\n\
                     • Outcome: {}",
                    rep.jobs_scanned, rep.failures_analyzed, rep.proposed_edits, rep.critic_passed, rep.summary
                ));
            }
            "/view" => {
                if arg.is_empty() {
                    self.view = match self.view {
                        WorkspaceView::Live => WorkspaceView::Table,
                        WorkspaceView::Table => WorkspaceView::Board,
                        WorkspaceView::Board => WorkspaceView::Gallery,
                        WorkspaceView::Gallery => WorkspaceView::Live,
                    };
                } else if let Some(v) = WorkspaceView::parse(arg) {
                    self.view = v;
                } else {
                    self.push_system("Usage: /view live|table|board|gallery (or press Alt+1..4)");
                }
            }
            "/layout" | "/panel" | "/sidebar" => {
                self.layout = match arg.to_lowercase().as_str() {
                    "minimal" | "min" | "clean" => LayoutMode::Minimal,
                    "studio" | "full" => LayoutMode::Studio,
                    _ => match self.layout {
                        LayoutMode::Minimal => LayoutMode::Studio,
                        LayoutMode::Studio => LayoutMode::Minimal,
                    },
                };
            }
            "/calm" => {
                self.prefs.calm_mode = !self.prefs.calm_mode;
                let _ = theme::save_global_prefs(&self.harness.data_dir, &self.prefs);
                self.push_system(if self.prefs.calm_mode {
                    "Calm Mode ON — motion disabled and completed read-only tools folded."
                } else {
                    "Calm Mode OFF — standard live spinners and full tool rows restored."
                });
            }
            "/skin" | "/theme" => {
                if arg.is_empty() {
                    self.open_skin_picker();
                } else if arg.eq_ignore_ascii_case("calm") {
                    self.prefs.calm_mode = !self.prefs.calm_mode;
                    let _ = theme::save_global_prefs(&self.harness.data_dir, &self.prefs);
                    self.push_system(format!(
                        "Calm Mode {}.",
                        if self.prefs.calm_mode { "ON" } else { "OFF" }
                    ));
                } else if let Some(rest) = arg.strip_prefix("pin") {
                    let target = rest.trim();
                    if !target.is_empty() {
                        let pal = theme::find_theme(&self.harness.data_dir, target);
                        self.prefs.skin = pal.name.clone();
                        self.theme = pal;
                    }
                    match theme::pin_project_prefs(&self.workdir, &self.prefs) {
                        Ok(p) => self.push_system(format!(
                            "Pinned skin `{}` to project ({}).",
                            self.theme.name,
                            p.display()
                        )),
                        Err(e) => self.push_system(format!("Pin failed: {e}")),
                    }
                } else if let Some(vibe) = arg.strip_prefix("create ") {
                    self.spawn_custom_skin_generator(vibe.trim().to_string());
                } else {
                    let pal = theme::find_theme(&self.harness.data_dir, arg);
                    self.prefs.skin = pal.name.clone();
                    self.theme = pal;
                    let _ = theme::save_global_prefs(&self.harness.data_dir, &self.prefs);
                    self.push_system(format!("Activated skin `{}`.", self.theme.name));
                }
            }
            "/tasks" => self.handle_tasks_command(arg),
            "/prd" => {
                if arg.is_empty() {
                    self.push_system("Usage: /prd <path/to/prd.md OR brief description>");
                } else {
                    self.spawn_prd_decomposition(arg.to_string());
                }
            }
            "/next" => {
                let mut g = self.tab_graph();
                let Some(next) = g.next_unblocked().cloned() else {
                    self.push_system(
                        "No pending unblocked tasks on this session's board. Run `/prd <brief>` or `/tasks add <title>`.",
                    );
                    return;
                };
                let _ = g.set_status(&next.id, TaskStatus::InProgress);
                self.save_tab_graph(&g);
                self.tab_mut().board_active = true;
                let criteria = if next.acceptance_criteria.is_empty() {
                    String::new()
                } else {
                    format!(
                        "\nAcceptance criteria:\n{}",
                        next.acceptance_criteria
                            .iter()
                            .map(|c| format!("- {c}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                };
                let prompt = format!(
                    "Execute task {} — {} (priority P{}).\n{}{}\n\nWhen verified with local probes, mark it done via `task.set_status`.",
                    next.id, next.title, next.priority, next.description, criteria
                );
                self.dispatch_prompt(prompt, false);
            }
            "/tab" => {
                let mut sub = arg.splitn(2, ' ');
                let action = sub.next().unwrap_or("").to_lowercase();
                let rest = sub.next().unwrap_or("").trim();
                match action.as_str() {
                    "" | "new" => self.new_tab(if rest.is_empty() { None } else { Some(rest.into()) }),
                    "next" => self.next_tab(),
                    "close" | "rm" => self.close_active_tab(),
                    "rename" if !rest.is_empty() => {
                        self.tab_mut().title = rest.to_string();
                    }
                    _ => self.new_tab(Some(arg.to_string())),
                }
            }
            "/copy" => {
                let last = self.tab().last_assistant_text.clone();
                if last.is_empty() {
                    self.push_system("No assistant reply in this tab to copy yet.");
                    return;
                }
                let payload = if arg.eq_ignore_ascii_case("code") {
                    extract_last_code_block(&last).unwrap_or(last)
                } else {
                    last
                };
                match copy_to_clipboard(&payload) {
                    Ok(_) => self.push_system(format!(
                        "Copied {} chars to system clipboard.",
                        payload.len()
                    )),
                    Err(e) => self.push_system(format!("Clipboard copy failed: {e}")),
                }
            }
            "/search" => {
                if arg.is_empty() {
                    self.push_system("Usage: /search <query> (searches open tabs and saved sessions)");
                    return;
                }
                let q = arg.to_lowercase();
                let mut hits = Vec::new();
                for t in &self.tabs {
                    for entry in &t.feed {
                        let txt = feed_entry_text(entry);
                        if txt.to_lowercase().contains(&q) {
                            let snip: String = txt.replace('\n', " ").chars().take(78).collect();
                            hits.push(format!("• [tab:{}] {snip}", t.title));
                            break;
                        }
                    }
                }
                for s in self.list_saved_sessions() {
                    for entry in &s.feed {
                        let txt = feed_entry_text(entry);
                        if txt.to_lowercase().contains(&q) {
                            let snip: String = txt.replace('\n', " ").chars().take(78).collect();
                            hits.push(format!("• [session:{}] {snip}", s.tag));
                            break;
                        }
                    }
                }
                if hits.is_empty() {
                    self.push_system(format!("No matches for `{arg}` across open tabs or saved sessions."));
                } else {
                    self.push_system(format!(
                        "Search matches for `{arg}` ({}):\n{}",
                        hits.len(),
                        hits.join("\n")
                    ));
                }
            }
            "/demo" => {
                self.view = WorkspaceView::Live;
                let md = render::demo_markdown().to_string();
                let tab = self.tab_mut();
                tab.last_assistant_text = md.clone();
                tab.feed.push(FeedEntry::Assistant(md));
                tab.scroll_from_bottom = 0;
            }
            "/clear" | "/reset" | "/new" => {
                self.save_undo_point();
                {
                    let tab = self.tab_mut();
                    tab.history.clear();
                    tab.feed.clear();
                    tab.meter = SessionMeter::default();
                    tab.last_assistant_text.clear();
                }
                self.refresh_system_message("");
            }
            "/init" => {
                let target = self.workdir.join("ARH.md");
                let probes = detect_open_world_probes(&self.workdir);
                let probe_lines = if probes.is_empty() {
                    "- (none auto-detected — add build/test commands here)\n".to_string()
                } else {
                    probes
                        .iter()
                        .map(|(n, c)| format!("- **{n}**: `{c}`\n"))
                        .collect()
                };
                let body = format!(
                    "# ARH.md — Project Instructions\n\n\
                     Auto-generated by `arh /init`. ARH automatically loads this file at session start.\n\n\
                     ## Verification Probes\n{probe_lines}\n\
                     ## Coding Conventions\n\
                     - Read exact line ranges (`code.read`) before surgical edits (`code.edit`).\n\
                     - Batch 3+ read/filter calls in `code.exec` (Code Mode).\n\
                     - Verify changes with local probes before finishing.\n"
                );
                match std::fs::write(&target, body) {
                    Ok(_) => {
                        self.refresh_system_message("");
                        self.push_system(format!(
                            "Initialized {} and loaded into system context.",
                            target.display()
                        ));
                    }
                    Err(e) => self.push_system(format!("Failed to write {}: {e}", target.display())),
                }
            }
            "/compact" | "/compress" | "/summarize" => {
                let held = self.tab_mut().held_summary.take();
                let note = if arg.is_empty() { held.as_deref() } else { Some(arg) };
                let rep = {
                    let tab = self.tab_mut();
                    let r = prune_working_messages(&mut tab.history, 4, 400, note);
                    tab.meter.pruned_count += r.pruned_messages;
                    tab.meter.ctx_tokens = r.tokens_after;
                    r
                };
                let saved = rep.tokens_before.saturating_sub(rep.tokens_after);
                self.push_system(format!(
                    "Compacted working context: {} bulky message(s) pruned, {} -> {} est. tokens (saved ~{} tok).",
                    rep.pruned_messages, rep.tokens_before, rep.tokens_after, saved
                ));
            }
            "/context" => {
                let tab = self.tab();
                let sys_tok: u64 = tab
                    .history
                    .iter()
                    .filter(|m| m.role == Role::System)
                    .map(|m| (m.content.len() / 4) as u64)
                    .sum();
                let chat_tok: u64 = tab
                    .history
                    .iter()
                    .filter(|m| matches!(m.role, Role::User | Role::Assistant))
                    .map(|m| (m.content.len() / 4) as u64)
                    .sum();
                let tool_tok: u64 = tab
                    .history
                    .iter()
                    .filter(|m| m.role == Role::Tool)
                    .map(|m| (m.content.len() / 4) as u64)
                    .sum();
                let total = estimate_tokens(&tab.history);
                let budget = self.ctx_budget();
                let pct = (total as f64 / budget as f64 * 100.0).min(100.0);
                let pad_chars = std::fs::read_to_string(self.workdir.join(".arh_scratchpad.md"))
                    .map(|s| s.len())
                    .unwrap_or(0);
                let msg_count = tab.history.len();
                self.push_system(format!(
                    "Context Window Breakdown ({total} / {budget} est. tok · {pct:.1}%):\n\
                     • System + Skills + ARH.md: ~{sys_tok} tok\n\
                     • User & Assistant turns:   ~{chat_tok} tok ({msg_count} msgs)\n\
                     • Tool outputs in window:   ~{tool_tok} tok\n\
                     • FreeHand scratchpad file: {pad_chars} chars (.arh_scratchpad.md)\n\
                     Tip: run `/compact [focus]` to shed bulky tool outputs."
                ));
            }
            "/cost" | "/stats" | "/meter" => {
                let tab = self.tab();
                let aed = tab.meter.cost_usd * 3.6725;
                let msg = format!(
                    "Session Telemetry (FreeHand Meter — tab `{}`):\n\
                     • Provider / Model: {} / {}\n\
                     • Turns: {}  ·  Tool calls: {} ({} parallel batches)\n\
                     • Context tokens: ~{}  ·  Pruned messages: {}\n\
                     • Prompt cache hit rate: {:.1}%\n\
                     • Estimated cost: ${:.4} USD (AED {:.4})\n\
                     • Last turn latency: {}ms",
                    tab.title,
                    tab.provider,
                    if tab.model.is_empty() { "default" } else { &tab.model },
                    tab.meter.turns,
                    tab.meter.tool_calls,
                    tab.meter.parallel_batches,
                    tab.meter.ctx_tokens,
                    tab.meter.pruned_count,
                    tab.meter.cache_pct,
                    tab.meter.cost_usd,
                    aed,
                    tab.meter.last_ms
                );
                self.push_system(msg);
            }
            "/plan" => {
                let active = {
                    let tab = self.tab_mut();
                    tab.plan_mode = !tab.plan_mode;
                    tab.plan_mode
                };
                self.refresh_system_message("");
                self.push_system(if active {
                    "PLAN MODE ON — restricted to read-only inspection tools until you run `/plan` again."
                } else {
                    "PLAN MODE OFF — full coding, shell, and Code Mode tools restored."
                });
            }
            "/undo" | "/rewind" | "/restore" => {
                let wd = self.tab().workdir.clone();
                let popped = self.tab_mut().undo_stack.pop();
                if let Some(snap) = popped {
                    let redo_snap = WorkspaceSnapshot::capture(&wd).ok();
                    let restored_files = snap
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.restore(&wd).ok());
                    let reverted_prompt;
                    {
                        let tab = self.tab_mut();
                        // The undone prompt returns to the composer for editing (opencode-style).
                        reverted_prompt = tab.feed.iter().rev().find_map(|e| match e {
                            FeedEntry::User(u) => Some(u.clone()),
                            _ => None,
                        });
                        tab.redo_stack.push(UndoSnapshot {
                            history: tab.history.clone(),
                            feed: tab.feed.clone(),
                            snapshot: redo_snap,
                        });
                        tab.history = snap.history;
                        tab.feed = snap.feed;
                        tab.meter.ctx_tokens = estimate_tokens(&tab.history);
                    }
                    if let Some(p) = reverted_prompt {
                        self.editor.set_text(p);
                    }
                    // An undo is an implicit failure signal for active lessons (spec v2 §4.2).
                    {
                        let mut ls = arh::arh_harness::lessons::LessonStore::open(self.harness.data_dir.join("lessons.json"));
                        let ids: Vec<String> = ls.active().iter().map(|l| l.id.clone()).collect();
                        for id in ids {
                            ls.signal(&id, arh::arh_harness::lessons::Signal::ImplicitFailure);
                        }
                    }
                    let msg = match restored_files {
                        Some(n) => format!("Rewound turn + restored {n} workspace file(s). Your prompt is back in the composer — edit and resend, or `/redo` to restore."),
                        None => "Rewound to previous turn checkpoint. Your prompt is back in the composer — edit and resend, or `/redo` to restore.".into(),
                    };
                    self.push_system(msg);
                } else {
                    self.push_system("Nothing to undo.");
                }
            }
            "/redo" => {
                let wd = self.tab().workdir.clone();
                let popped = self.tab_mut().redo_stack.pop();
                if let Some(snap) = popped {
                    let undo_snap = WorkspaceSnapshot::capture(&wd).ok();
                    let restored_files = snap
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.restore(&wd).ok());
                    {
                        let tab = self.tab_mut();
                        tab.undo_stack.push(UndoSnapshot {
                            history: tab.history.clone(),
                            feed: tab.feed.clone(),
                            snapshot: undo_snap,
                        });
                        tab.history = snap.history;
                        tab.feed = snap.feed;
                        tab.meter.ctx_tokens = estimate_tokens(&tab.history);
                    }
                    let msg = match restored_files {
                        Some(n) => format!("Restored undone turn + {n} workspace file(s)."),
                        None => "Restored undone turn.".into(),
                    };
                    self.push_system(msg);
                } else {
                    self.push_system("Nothing to redo.");
                }
            }
            "/diff" => {
                let wd = self.workdir.clone();
                let tx = self.tx.clone();
                self.tab_mut().busy = true;
                self.tab_mut().status_phase = "Reading git diff…".into();
                tokio::spawn(async move {
                    let out = tokio::process::Command::new("git")
                        .args(["status", "-s"])
                        .current_dir(&wd)
                        .output()
                        .await;
                    let diff = tokio::process::Command::new("git")
                        .args(["diff", "--stat"])
                        .current_dir(&wd)
                        .output()
                        .await;
                    let msg = match (out, diff) {
                        (Ok(st), Ok(df)) => {
                            let s1 = String::from_utf8_lossy(&st.stdout);
                            let s2 = String::from_utf8_lossy(&df.stdout);
                            if s1.trim().is_empty() && s2.trim().is_empty() {
                                "Working tree clean (no uncommitted git changes).".into()
                            } else {
                                format!("Git status:\n{}\nDiff stat:\n{}", s1.trim(), s2.trim())
                            }
                        }
                        _ => "git not available in PATH or not a git repository.".into(),
                    };
                    let _ = tx.send(UiEvent::SystemNotice { tab_id, msg });
                });
            }
            "/review" | "/code-review" => {
                self.dispatch_prompt(
                    "Review all uncommitted changes in this workspace (run `git diff` via `shell.exec` or inspect modified files). Report concrete bugs, security risks, or regressions concisely.".into(),
                    false,
                );
            }
            "/btw" => {
                if arg.is_empty() {
                    self.push_system("Usage: /btw <quick side question> (answered without polluting session history)");
                } else {
                    self.dispatch_prompt(arg.to_string(), true);
                }
            }
            "/home" => self.open_home(),
            "/editor" => self.open_external_editor(),
            "/refs" => {
                let refs = load_references(&self.workdir);
                if refs.is_empty() {
                    self.push_system("No named references. Add .arh/references.json: {\"docs\": {\"path\": \"../docs\", \"description\": \"product docs\"}}");
                } else {
                    let list: Vec<String> = refs.iter().map(|(a, p, d)| format!("@{a} → {p}{}", if d.is_empty() { String::new() } else { format!(" — {d}") })).collect();
                    self.push_system(format!("Named references (attach with @alias):\n{}", list.join("\n")));
                }
            }
            "/sessions" | "/chat" | "/resume" => {
                let mut sub = arg.splitn(2, ' ');
                let action = sub.next().unwrap_or("").to_lowercase();
                let tag = sub.next().unwrap_or("").trim();
                let dir = self.sessions_dir();
                if cmd == "/resume" && !arg.is_empty() {
                    self.load_session_tag(arg);
                    return;
                }
                match action.as_str() {
                    "" | "list" => {
                        let list = self.list_saved_sessions();
                        if list.is_empty() {
                            self.push_system("No saved sessions yet. Save with `/sessions save <tag>`.");
                        } else {
                            let lines: Vec<String> = list
                                .iter()
                                .map(|s| format!("• {} ({} msgs · {})", s.tag, s.history.len(), format_age(s.saved_at_ms)))
                                .collect();
                            self.push_system(format!(
                                "Saved sessions ({}):\n{}\nUse `/sessions resume <tag>` or `/sessions delete <tag>`.",
                                list.len(),
                                lines.join("\n")
                            ));
                        }
                    }
                    "save" => {
                        let name = if tag.is_empty() { "latest" } else { tag };
                        let safe: String = name
                            .chars()
                            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                            .collect();
                        if safe.is_empty() {
                            self.push_system("Invalid session tag.");
                            return;
                        }
                        let tab = self.tab();
                        let snap = SavedSession {
                            tag: safe.clone(),
                            saved_at_ms: arh::osar_core::now_ms(),
                            provider: tab.provider.clone(),
                            model: tab.model.clone(),
                            history: tab.history.clone(),
                            feed: tab.feed.clone(),
                        };
                        let path = dir.join(format!("{safe}.json"));
                        match std::fs::write(&path, serde_json::to_string_pretty(&snap).unwrap()) {
                            Ok(_) => self.push_system(format!(
                                "Saved session checkpoint `{safe}` ({} msgs).",
                                snap.history.len()
                            )),
                            Err(e) => self.push_system(format!("Save failed: {e}")),
                        }
                    }
                    "resume" | "load" => {
                        let name = if tag.is_empty() { "latest" } else { tag };
                        self.load_session_tag(name);
                    }
                    "delete" | "rm" => {
                        if tag.is_empty() {
                            self.push_system("Usage: /sessions delete <tag>");
                        } else {
                            let path = dir.join(format!("{tag}.json"));
                            match std::fs::remove_file(&path) {
                                Ok(_) => self.push_system(format!("Deleted session `{tag}`.")),
                                Err(e) => self.push_system(format!("Delete failed: {e}")),
                            }
                        }
                    }
                    other => self.load_session_tag(other),
                }
            }
            "/export" => {
                let fname = if arg.is_empty() {
                    format!("arh-session-{}.md", arh::osar_core::now_ms())
                } else {
                    arg.to_string()
                };
                let target = if PathBuf::from(&fname).is_absolute() {
                    PathBuf::from(&fname)
                } else {
                    self.workdir.join(&fname)
                };
                let tab = self.tab();
                let mut md = format!(
                    "# ARH Session Export\n\n- Workspace: `{}`\n- Provider: `{}` ({})\n\n---\n\n",
                    self.workdir.display(),
                    tab.provider,
                    tab.model
                );
                for entry in &tab.feed {
                    match entry {
                        FeedEntry::User(t) => md.push_str(&format!("## You\n\n{t}\n\n")),
                        FeedEntry::Assistant(t) => md.push_str(&format!("## ARH\n\n{t}\n\n")),
                        FeedEntry::Tool { label, status, .. } => {
                            md.push_str(&format!("- Tool `{label}` ({status})\n"))
                        }
                        FeedEntry::Diff { title, diff } => {
                            md.push_str(&format!("### Diff: {title}\n\n```diff\n{diff}\n```\n\n"))
                        }
                        _ => {}
                    }
                }
                match std::fs::write(&target, md) {
                    Ok(_) => self.push_system(format!(
                        "Exported session transcript to {}",
                        target.display()
                    )),
                    Err(e) => self.push_system(format!("Export failed: {e}")),
                }
            }
            "/provider" | "/providers" | "/connect" => self.open_provider_wizard(Some(arg)),
            "/models" => {
                // `/models <connected-provider-id>` scopes to that provider; anything else is a search.
                let scoped = (!arg.is_empty() && !arg.contains(' ') && self.harness.rt.llm.has(arg)).then(|| arg.to_string());
                let filter = if scoped.is_some() { "" } else { arg };
                self.open_models_wizard(scoped, filter);
            }
            "/model" => {
                if arg.is_empty() {
                    let (p, m) = (self.tab().provider.clone(), self.tab().model.clone());
                    if p.is_empty() {
                        self.push_system("No model selected yet. Use /models to pick one, or /provider to connect a provider.");
                    } else {
                        self.push_system(format!("Active model: {m} (provider: {p}). Switch with /models or Ctrl+P."));
                    }
                } else {
                    self.tab_mut().model = arg.to_string();
                    let (p, m) = (self.tab().provider.clone(), self.tab().model.clone());
                    self.persist_selection(&p, &m);
                    self.refresh_system_message("");
                    self.push_system(format!("Selected model -> {m} (provider: {p})"));
                }
            }
            "/mode" => {
                let new_mode = match arg.to_lowercase().as_str() {
                    "freehand" => HarnessMode::FreeHand,
                    "structured" => HarnessMode::Structured,
                    _ => HarnessMode::Auto,
                };
                self.tab_mut().mode = new_mode;
                self.refresh_system_message("");
                let tab = self.tab();
                let resolved = tab.mode.resolve(&tab.provider, &tab.model);
                self.push_system(format!("Mode set to {:?} (active: {:?})", new_mode, resolved));
            }
            "/sandbox" => {
                if arg.is_empty() {
                    let cfg = self.harness.sandbox_config();
                    let docker_ok = arh::arh_harness::docker_daemon_available();
                    self.push_system(format!(
                        "Workspace sandbox: {}\nDocker daemon: {}\nSwitch: `/sandbox host`, `/sandbox docker [image]`, or `/sandbox opensandbox [image]`",
                        cfg.summary(),
                        if docker_ok { "reachable" } else { "not detected" }
                    ));
                } else {
                    let mut parts = arg.split_whitespace();
                    let kind = parts.next().unwrap_or("");
                    match arh::arh_harness::WorkspaceBackend::parse(kind) {
                        Some(backend) => {
                            let mut cfg = self.harness.sandbox_config();
                            cfg.backend = backend;
                            if let Some(img) = parts.next() {
                                if !img.trim().is_empty() {
                                    cfg.image = img.trim().to_string();
                                }
                            }
                            let summary = cfg.summary();
                            self.harness.set_sandbox(cfg);
                            self.refresh_system_message("");
                            let warn = if backend == arh::arh_harness::WorkspaceBackend::Docker
                                && !arh::arh_harness::docker_daemon_available()
                            {
                                " (warning: local `docker` daemon was not detected; start Docker before running `shell.exec`)"
                            } else {
                                ""
                            };
                            self.push_system(format!("Workspace sandbox -> {summary}{warn}"));
                        }
                        None => {
                            self.push_system(
                                "Usage: `/sandbox [host|docker|opensandbox] [image]` (e.g. `/sandbox docker python:3.12-slim`)",
                            );
                        }
                    }
                }
            }
            "/tools" => {
                let mut specs = self.harness.rt.tools.specs();
                specs.sort_by(|a, b| a.name.cmp(&b.name));
                let lines: Vec<String> = specs
                    .iter()
                    .map(|t| {
                        format!(
                            "• {:<20} [{:?}]  {}",
                            t.name,
                            t.risk,
                            t.description.chars().take(68).collect::<String>()
                        )
                    })
                    .collect();
                self.push_system(format!("Registered Tools ({}):\n{}", specs.len(), lines.join("\n")));
            }
            "/mcp" => {
                let mcp_tools: Vec<String> = self
                    .harness
                    .rt
                    .tools
                    .specs()
                    .into_iter()
                    .filter(|t| t.name.starts_with("mcp:"))
                    .map(|t| format!("• {} [{:?}]", t.name, t.risk))
                    .collect();
                if mcp_tools.is_empty() {
                    self.push_system(
                        "No external MCP servers connected. Add `mcp_servers` in `<OSAR_HOME>/config.json`.",
                    );
                } else {
                    self.push_system(format!(
                        "Connected MCP Tools ({}):\n{}",
                        mcp_tools.len(),
                        mcp_tools.join("\n")
                    ));
                }
            }
            "/agents" => match self.harness.rt.store.all_agents() {
                Ok(agents) if !agents.is_empty() => {
                    let lines: Vec<String> = agents
                        .iter()
                        .map(|a| {
                            format!(
                                "• {} ({}) — provider={}",
                                a.name,
                                a.role,
                                if a.provider.is_empty() { "default" } else { &a.provider }
                            )
                        })
                        .collect();
                    self.push_system(format!("OSAR Agents ({}):\n{}", agents.len(), lines.join("\n")));
                }
                _ => self.push_system("Active CLI agent: ARH (default)."),
            },
            "/skills" => {
                let lines: Vec<String> = self
                    .harness
                    .skills
                    .list()
                    .into_iter()
                    .map(|s| format!("• {} (v{}, ~{} tok) — {}", s.id, s.version, s.token_estimate(), s.name))
                    .collect();
                self.push_system(format!("RRSI SkillStore:\n{}", lines.join("\n")));
            }
            "/probes" => {
                let probes = detect_open_world_probes(&self.workdir);
                if probes.is_empty() {
                    self.push_system(format!("No local probes detected in {}", self.workdir.display()));
                } else {
                    let s = probes
                        .into_iter()
                        .map(|(n, c)| format!("• {n}: `{c}`"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.push_system(format!("Harness² workspace probes:\n{s}"));
                }
            }
            "/bench" => {
                self.tab_mut().busy = true;
                self.tab_mut().status_phase = "Running 5-pillar ablation benchmark…".into();
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match arh::arh_eval::bench::run_full_benchmark().await {
                        Ok(rep) => {
                            let mut out = format!(
                                "ARH 5-Pillar Benchmark: {}/{} passed in {}ms\n",
                                rep.passed, rep.total, rep.total_elapsed_ms
                            );
                            for a in rep.ablations {
                                out.push_str(&format!(
                                    "  [{}] {} -> {}\n",
                                    if a.passed { "PASS" } else { "FAIL" },
                                    a.name,
                                    a.improvement_summary
                                ));
                            }
                            let _ = tx.send(UiEvent::SystemNotice { tab_id, msg: out });
                        }
                        Err(e) => {
                            let _ = tx.send(UiEvent::Error {
                                tab_id,
                                err: format!("bench failed: {e}"),
                            });
                        }
                    }
                });
            }
            "/memory" => {
                if arg.is_empty() {
                    let prof = self.harness.mem.profile("local").unwrap_or_default();
                    self.push_system(if prof.trim().is_empty() {
                        "Local memory profile is empty. Use `/memory add <fact>` or `/memory <query>`.".into()
                    } else {
                        format!("Local memory profile:\n{prof}")
                    });
                } else if let Some(fact) = arg.strip_prefix("add ") {
                    let mem = self.harness.mem.clone();
                    let text = fact.trim().to_string();
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        match mem
                            .add("local", arh::arh_memory::Kind::Fact, &text, arh::arh_memory::AddOpts { source: Some("user:explicit".into()), ..Default::default() })
                            .await
                        {
                            Ok(n) => {
                                let _ = tx.send(UiEvent::SystemNotice {
                                    tab_id,
                                    msg: format!("Stored memory {} [fact]: {}", n.id, n.text),
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(UiEvent::Error {
                                    tab_id,
                                    err: format!("memory add: {e}"),
                                });
                            }
                        }
                    });
                } else {
                    let mem = self.harness.mem.clone();
                    let q = arg.to_string();
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        match mem.search("local", &q, 6, false).await {
                            Ok(hits) if hits.is_empty() => {
                                let _ = tx.send(UiEvent::SystemNotice {
                                    tab_id,
                                    msg: format!("No memory hits for '{q}'."),
                                });
                            }
                            Ok(hits) => {
                                let body = hits
                                    .into_iter()
                                    .map(|h| {
                                        format!("• ({:.2}) [{}] {}", h.score, h.node.kind.as_str(), h.node.text)
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                let _ = tx.send(UiEvent::SystemNotice {
                                    tab_id,
                                    msg: format!("Memory hits for '{q}':\n{body}"),
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(UiEvent::Error {
                                    tab_id,
                                    err: format!("memory search: {e}"),
                                });
                            }
                        }
                    });
                }
            }
            "/approve" => self.resolve_next_approval(true),
            "/deny" => self.resolve_next_approval(false),
            "/help" | "/?" => {
                let mut out = String::from(
                    "ARH Slash Commands (Claude Code + OpenCode + DeepSeek + Qwen + Task Master + Skins):\n",
                );
                for (c, d) in SLASH_COMMANDS {
                    out.push_str(&format!("  {c:<12} {d}\n"));
                }
                self.push_system(out);
            }
            _ => self.push_system(format!(
                "Unknown command '{cmd}'. Type `/` or `/help` to browse commands."
            )),
        }
    }

    fn handle_tasks_command(&mut self, arg: &str) {
        let mut parts = arg.splitn(2, ' ');
        let sub = parts.next().unwrap_or("").to_lowercase();
        let rest = parts.next().unwrap_or("").trim();

        let mut g = self.tab_graph();
        match sub.as_str() {
            "" | "list" => {
                if g.tasks.is_empty() {
                    self.push_system(
                        "No tasks on this session's board. Create with `/tasks add <title>` or `/prd <file|brief>`.",
                    );
                } else {
                    let (done, total) = g.progress();
                    let mut md = format!("## Task DAG ({done}/{total} done)\n| ID | Title | Status | Prio | Depends |\n|---|---|---|---|---|\n");
                    for t in &g.tasks {
                        let deps = if t.depends_on.is_empty() {
                            "—".into()
                        } else {
                            t.depends_on.join(", ")
                        };
                        md.push_str(&format!(
                            "| {} | {} | {} | P{} | {} |\n",
                            t.id,
                            t.title.replace('|', "/"),
                            t.status.as_str(),
                            t.priority,
                            deps
                        ));
                    }
                    self.view = WorkspaceView::Live;
                    self.tab_mut().feed.push(FeedEntry::Assistant(md));
                }
            }
            "table" => self.view = WorkspaceView::Table,
            "board" => self.view = WorkspaceView::Board,
            "add" => {
                if rest.is_empty() {
                    self.push_system("Usage: /tasks add <title>");
                    return;
                }
                let item = TaskItem {
                    id: String::new(),
                    title: rest.to_string(),
                    description: String::new(),
                    status: TaskStatus::Pending,
                    priority: 2,
                    depends_on: vec![],
                    acceptance_criteria: vec![],
                    subtasks: vec![],
                    updated_at_ms: arh::osar_core::now_ms(),
                };
                match g.add_task(item) {
                    Ok(added) => {
                        self.save_tab_graph(&g);
                        self.tab_mut().board_active = true;
                        self.push_system(format!("Added task {} — {}", added.id, added.title));
                    }
                    Err(e) => self.push_system(format!("Failed to add task: {e}")),
                }
            }
            "done" | "start" | "block" | "pending" => {
                if rest.is_empty() {
                    self.push_system(format!("Usage: /tasks {sub} <task-id>"));
                    return;
                }
                let st = match sub.as_str() {
                    "done" => TaskStatus::Done,
                    "start" => TaskStatus::InProgress,
                    "block" => TaskStatus::Blocked,
                    _ => TaskStatus::Pending,
                };
                match g.set_status(rest, st) {
                    Ok(t) => {
                        let id = t.id.clone();
                        let title = t.title.clone();
                        self.save_tab_graph(&g);
                        self.push_system(format!("Updated {id} ({title}) -> {}", st.as_str()));
                    }
                    Err(e) => self.push_system(format!("Task update failed: {e}")),
                }
            }
            "reset" => {
                g.tasks.clear();
                self.save_tab_graph(&g);
                self.tab_mut().board_active = false;
                self.push_system("Cleared this session's task board.");
            }
            _ => self.push_system("Usage: /tasks [list|table|board|add <title>|done <id>|start <id>|block <id>|reset]"),
        }
    }

    fn spawn_prd_decomposition(&mut self, source: String) {
        let candidate = if PathBuf::from(&source).is_absolute() {
            PathBuf::from(&source)
        } else {
            self.workdir.join(&source)
        };
        let prd_text = if candidate.is_file() {
            match std::fs::read_to_string(&candidate) {
                Ok(s) => s,
                Err(e) => {
                    self.push_system(format!("Failed to read PRD file {}: {e}", candidate.display()));
                    return;
                }
            }
        } else {
            source
        };

        let (agent, _) = self.current_agent();
        let tab_id = self.tab().id;
        let rt = self.harness.rt.clone();
        let wd = self.tab().workdir.clone();
        let sess = self.tab_session();
        let user = self.user.clone();
        let tx = self.tx.clone();

        self.tab_mut().busy = true;
        self.tab_mut().board_active = true;
        self.tab_mut().status_phase = "Decomposing PRD into this session's task board…".into();

        tokio::spawn(async move {
            let prompt = format!(
                "Decompose the following project brief/PRD into 4 to 7 ordered engineering tasks with clean dependencies.\n\
                 Reply with STRICT JSON ONLY (no markdown prose) matching:\n\
                 {{\"tasks\":[{{\"id\":\"T1\",\"title\":\"...\",\"description\":\"...\",\"priority\":1,\"depends_on\":[],\"acceptance_criteria\":[\"...\"]}}]}}\n\n\
                 PRD:\n{prd_text}"
            );
            let req = LlmRequest {
                messages: vec![
                    Message::system("You are a precise software architect. Output strict valid JSON only."),
                    Message::user(prompt),
                ],
                max_tokens: Some(2048),
                timeout_secs: Some(120),
                ..Default::default()
            };
            let cx = Ctx {
                principal: Principal::user(&user),
                workdir: Some(wd.clone()),
                ..Default::default()
            };
            match rt.llm.chat(&agent, req, &cx).await {
                Ok(resp) => match extract_json_value(&resp.text) {
                    Some(v) => {
                        let mut g = TaskGraph::load_for(&wd, Some(&sess));
                        match g.import_prd_json(&v) {
                            Ok(n) => {
                                let _ = g.save_for(&wd, Some(&sess));
                                let _ = tx.send(UiEvent::SystemNotice {
                                    tab_id,
                                    msg: format!(
                                        "Decomposed PRD into {n} task(s) on this session's board. Press Alt+2 (Table) or Alt+3 (Board) to inspect, or run `/next`."
                                    ),
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(UiEvent::Error {
                                    tab_id,
                                    err: format!("PRD import error: {e}"),
                                });
                            }
                        }
                    }
                    None => {
                        let _ = tx.send(UiEvent::Error {
                            tab_id,
                            err: "Model response did not contain valid JSON `tasks`.".into(),
                        });
                    }
                },
                Err(e) => {
                    let _ = tx.send(UiEvent::Error {
                        tab_id,
                        err: format!("PRD decomposition failed: {e}"),
                    });
                }
            }
        });
    }

    fn spawn_custom_skin_generator(&mut self, vibe: String) {
        let (agent, _) = self.current_agent();
        let tab_id = self.tab().id;
        let rt = self.harness.rt.clone();
        let data_dir = self.harness.data_dir.clone();
        let wd = self.workdir.clone();
        let user = self.user.clone();
        let tx = self.tx.clone();

        self.tab_mut().busy = true;
        self.tab_mut().status_phase = format!("Designing custom skin for \"{vibe}\"…");

        tokio::spawn(async move {
            let prompt = format!(
                "Design a high-contrast dark terminal color palette inspired by: \"{vibe}\".\n\
                 Reply with STRICT JSON ONLY matching this exact schema (RGB arrays of 3 integers 0..255):\n\
                 {{\"name\":\"kebab-case-name\",\"bg\":[14,16,20],\"surface\":[23,26,33],\"border\":[44,49,61],\
                 \"fg\":[238,241,246],\"muted\":[127,135,152],\"accent\":[255,92,138],\"accent_fg\":[14,16,20],\
                 \"secondary\":[192,132,252],\"success\":[74,222,128],\"warning\":[251,191,36],\"error\":[248,113,113],\
                 \"diff_add\":[74,222,128],\"diff_del\":[248,113,113],\"code_kw\":[192,132,252],\
                 \"code_str\":[74,222,128],\"code_num\":[251,191,36],\"code_comment\":[110,118,135]}}"
            );
            let req = LlmRequest {
                messages: vec![
                    Message::system("You are a terminal UI color designer. Output valid JSON only."),
                    Message::user(prompt),
                ],
                max_tokens: Some(1024),
                timeout_secs: Some(90),
                ..Default::default()
            };
            let cx = Ctx {
                principal: Principal::user(&user),
                workdir: Some(wd),
                ..Default::default()
            };
            match rt.llm.chat(&agent, req, &cx).await {
                Ok(resp) => match extract_json_value(&resp.text)
                    .and_then(|v| serde_json::from_value::<ThemePalette>(v).ok())
                {
                    Some(pal) => {
                        let _ = theme::save_custom_theme(&data_dir, &pal);
                        let _ = tx.send(UiEvent::CustomSkinCreated {
                            tab_id,
                            palette: pal,
                        });
                    }
                    None => {
                        let _ = tx.send(UiEvent::Error {
                            tab_id,
                            err: "Could not parse a valid ThemePalette JSON from model output.".into(),
                        });
                    }
                },
                Err(e) => {
                    let _ = tx.send(UiEvent::Error {
                        tab_id,
                        err: format!("skin create failed: {e}"),
                    });
                }
            }
        });
    }

    fn load_session_tag(&mut self, tag: &str) {
        let path = self.sessions_dir().join(format!("{tag}.json"));
        match std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<SavedSession>(&s).ok())
        {
            Some(snap) => {
                self.save_undo_point();
                {
                    let tab = self.tab_mut();
                    tab.title = snap.tag.clone();
                    tab.provider = snap.provider;
                    tab.model = snap.model;
                    tab.history = snap.history;
                    tab.feed = snap.feed;
                    tab.session_tag = tag.to_string();
                    tab.meter.ctx_tokens = estimate_tokens(&tab.history);
                }
                self.view = WorkspaceView::Live;
                let n = self.tab().history.len();
                self.push_system(format!("Resumed session `{tag}` ({n} messages)."));
            }
            None => self.push_system(format!("Session `{tag}` not found.")),
        }
    }

    fn open_skin_picker(&mut self) {
        self.wizard = None;
        self.skin_list = theme::all_themes(&self.harness.data_dir);
        self.skin_cursor = self
            .skin_list
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(&self.theme.name))
            .unwrap_or(0);
        self.skin_before_modal = Some(self.theme.clone());
        self.skin_picker_open = true;
    }

    fn resolve_next_approval(&mut self, approve: bool) {
        let Some(item) = self.pending_approvals.first().cloned() else {
            self.push_system("No pending approvals.");
            return;
        };
        self.pending_approvals.remove(0);
        let tab_id = self.tab().id;
        let workdir = self.tab().workdir.clone();
        let rt = self.harness.rt.clone();
        let by = Principal::user(&self.user);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let verb = if approve { "Approved" } else { "Denied" };
            // Approvals raised inside the chat's tool loop are not runtime jobs: record the
            // decision, run the approved call here, and hand the outcome back to the agent.
            let row = rt.store.approval(&item.id).ok();
            let is_job = row
                .as_ref()
                .and_then(|a| a["job_id"].as_str())
                .is_some_and(|j| rt.store.job(j).is_ok());
            if is_job {
                match rt.decide(&item.id, approve, &by).await {
                    Ok(_) => {
                        let _ = tx.send(UiEvent::SystemNotice { tab_id, msg: format!("{verb} `{}` ({})", item.tool, item.id) });
                    }
                    Err(e) => {
                        let _ = tx.send(UiEvent::Error { tab_id, err: format!("approval decision failed: {e}") });
                    }
                }
                return;
            }
            if let Err(e) = rt.store.decide_approval(&item.id, approve, &by.actor()) {
                let _ = tx.send(UiEvent::Error { tab_id, err: format!("approval decision failed: {e}") });
                return;
            }
            let _ = rt.store.audit(&by.actor(), if approve { "approval.approve" } else { "approval.deny" }, &item.id, &serde_json::json!({"tool": item.tool}));
            let follow_up = if approve {
                let agent_id = row.as_ref().and_then(|a| a["agent_id"].as_str()).unwrap_or("arh-cli").to_string();
                let agent = rt.store.agent(&agent_id).unwrap_or(Agent { id: agent_id, tools: vec!["*".into()], ..Default::default() });
                let mut principal = by.clone();
                principal.job_id = Some(format!("tab-{tab_id}"));
                let cx = Ctx { principal, workdir: Some(workdir), ..Default::default() };
                match rt.tools.run_approved(&agent, &item.id, &cx).await {
                    Ok(r) => {
                        let out: String = serde_json::to_string(&r.output).unwrap_or_default().chars().take(4_000).collect();
                        format!(
                            "[approval] I approved `{}`. It ran ({}). Result:\n{out}\nContinue the task from here.",
                            item.tool,
                            if r.ok { "ok" } else { "failed" }
                        )
                    }
                    Err(e) => format!("[approval] I approved `{}` but it could not run: {e}. Continue another way.", item.tool),
                }
            } else {
                format!("[approval] I denied `{}`. Do not retry it; continue another way or finish.", item.tool)
            };
            let _ = tx.send(UiEvent::ApprovalResolved {
                tab_id,
                msg: format!("{verb} `{}` ({})", item.tool, item.id),
                follow_up,
            });
        });
    }

    fn drain_events(&mut self) -> bool {
        let mut any = false;
        while let Ok(ev) = self.rx.try_recv() {
            any = true;
            match ev {
                UiEvent::ApprovalResolved { tab_id, msg, follow_up } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.feed.push(FeedEntry::System(msg));
                        // Sent when the tab is idle (same path as a queued prompt).
                        if t.queued_prompt.is_none() {
                            t.queued_prompt = Some(follow_up);
                        }
                    }
                }
                UiEvent::ThinkPhase { tab_id, phase } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.status_phase = phase;
                    }
                }
                UiEvent::ThinkText { tab_id, text } => {
                    let clean = text.trim();
                    if !clean.is_empty() {
                        if let Some(t) = self.tab_by_id_mut(tab_id) {
                            t.feed.push(FeedEntry::Thinking(clean.to_string()));
                        }
                    }
                }
                UiEvent::ToolStart {
                    tab_id,
                    name,
                    label,
                    is_read,
                } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.status_phase = format!("Running {name}…");
                        t.feed.push(FeedEntry::Tool {
                            name,
                            label,
                            status: "running".into(),
                            is_read,
                        });
                    }
                }
                UiEvent::ToolDone {
                    tab_id,
                    name,
                    status,
                } => {
                    let board_created = name == "task.add" && status == "done";
                    let board_touched = name.starts_with("task.");
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        if board_created {
                            t.board_active = true;
                        }
                        if board_touched {
                            t.graph_cache = None;
                        }
                        for entry in t.feed.iter_mut().rev() {
                            if let FeedEntry::Tool {
                                name: n,
                                status: st,
                                ..
                            } = entry
                            {
                                if *n == name && st == "running" {
                                    *st = status;
                                    break;
                                }
                            }
                        }
                    }
                }
                UiEvent::ToolDiff { tab_id, path, diff } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.feed.push(FeedEntry::Diff { title: path, diff });
                    }
                }
                UiEvent::Chunk { tab_id, chunk } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.streaming_buf.push_str(&chunk);
                    }
                }
                UiEvent::ApprovalNeeded { id, tool, reason } => {
                    if !self.pending_approvals.iter().any(|a| a.id == id) {
                        self.pending_approvals.push(PendingApproval { id, tool, reason });
                    }
                }
                UiEvent::TurnDone {
                    tab_id,
                    text,
                    model,
                    turns,
                    tools,
                    parallel,
                    pruned,
                    cache_pct,
                    cost_usd,
                    elapsed_ms,
                    ctx_tokens,
                    detached,
                } => {
                    let sessions_dir = self.harness.data_dir.join("sessions");
                    let rt = self.harness.rt.clone();
                    let (agent, _) = self.current_agent();
                    let tx2 = self.tx.clone();
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.busy = false;
                        t.status_phase = "Ready".into();
                        t.streaming_buf.clear();
                        if !model.is_empty() {
                            t.model = model;
                        }
                        if !detached {
                            t.history.push(Message::assistant(text.clone()));
                            t.meter.ctx_tokens = ctx_tokens.max(estimate_tokens(&t.history));
                        }
                        t.last_assistant_text = text.clone();
                        t.feed.push(FeedEntry::Assistant(text));
                        t.meter.turns += turns;
                        t.meter.tool_calls += tools;
                        t.meter.parallel_batches += parallel;
                        t.meter.pruned_count += pruned;
                        t.meter.cache_pct = cache_pct;
                        if let Some(c) = cost_usd {
                            t.meter.cost_usd += c;
                        }
                        t.meter.last_ms = elapsed_ms;
                        if !detached {
                            // Auto-checkpoint so Home → Recent shows real history without manual saves.
                            let snap = SavedSession {
                                tag: t.session_tag.clone(),
                                saved_at_ms: arh::osar_core::now_ms(),
                                provider: t.provider.clone(),
                                model: t.model.clone(),
                                history: t.history.clone(),
                                feed: t.feed.clone(),
                            };
                            tokio::spawn(async move {
                                let _ = std::fs::create_dir_all(&sessions_dir);
                                if let Ok(body) = serde_json::to_string(&snap) {
                                    let _ = std::fs::write(sessions_dir.join(format!("{}.json", snap.tag)), body);
                                }
                            });
                        }
                    }
                    // Background compaction (opencode-style): summary written ahead at 60% of the
                    // model's working budget, applied automatically at 85% so the session never pauses.
                    let budget = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| self.ctx_budget_for(&t.provider, &t.model))
                        .unwrap_or(48_000) as u64;
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        let ctx = t.meter.ctx_tokens;
                        if ctx > budget * 85 / 100 {
                            let note = t.held_summary.take();
                            let r = prune_working_messages(&mut t.history, 6, 400, note.as_deref());
                            t.meter.ctx_tokens = r.tokens_after;
                            t.meter.pruned_count += r.pruned_messages;
                            t.feed.push(FeedEntry::System(format!(
                                "Background compaction applied: {} -> {} est. tokens.", r.tokens_before, r.tokens_after
                            )));
                        } else if ctx > budget * 60 / 100 && !t.summary_pending && t.held_summary.is_none() {
                            t.summary_pending = true;
                            let hist = t.history.clone();
                            let rt = rt.clone();
                            let agent = agent.clone();
                            let tx2 = tx2.clone();
                            tokio::spawn(async move {
                                let mut msgs = vec![Message::system(
                                    "Summarize this coding-session transcript for handoff. Cover: objective, decisions, completed work, blockers, and the exact next move. Under 300 words.",
                                )];
                                let take = hist.len().saturating_sub(6);
                                for m in hist.iter().skip(1).take(take) {
                                    msgs.push(m.clone());
                                }
                                let req = LlmRequest { messages: msgs, ..Default::default() };
                                let cx = Ctx { principal: Principal::user("arh"), ..Default::default() };
                                if let Ok(resp) = rt.llm.chat(&agent, req, &cx).await {
                                    let _ = tx2.send(UiEvent::SummaryReady { tab_id, text: resp.text });
                                }
                            });
                        }
                    }
                    self.sessions_cache = None;
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.graph_cache = None;
                    }
                }
                UiEvent::Error { tab_id, err } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.busy = false;
                        t.status_phase = "Ready".into();
                        t.streaming_buf.clear();
                        t.feed.push(FeedEntry::System(format!("Error: {err}")));
                    }
                }
                UiEvent::SystemNotice { tab_id, msg } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.busy = false;
                        t.status_phase = "Ready".into();
                        t.feed.push(FeedEntry::System(msg));
                        t.graph_cache = None;
                    }
                }
                UiEvent::UndoSnapshotReady { tab_id, snapshot } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        if let Some(last) = t.undo_stack.last_mut() {
                            if last.snapshot.is_none() {
                                last.snapshot = Some(snapshot);
                            }
                        }
                    }
                }
                UiEvent::SummaryReady { tab_id, text } => {
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.summary_pending = false;
                        if !text.trim().is_empty() {
                            t.held_summary = Some(text);
                        }
                    }
                }
                UiEvent::CustomSkinCreated { tab_id, palette } => {
                    self.prefs.skin = palette.name.clone();
                    self.theme = palette.clone();
                    let _ = theme::save_global_prefs(&self.harness.data_dir, &self.prefs);
                    if let Some(t) = self.tab_by_id_mut(tab_id) {
                        t.busy = false;
                        t.status_phase = "Ready".into();
                        t.feed.push(FeedEntry::System(format!(
                            "Created and activated custom skin `{}`.",
                            palette.name
                        )));
                    }
                }
                UiEvent::ScheduledTrigger {
                    tab_id,
                    label,
                    prompt,
                } => {
                    if let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) {
                        if !self.tabs[idx].busy {
                            let prev = self.active_tab;
                            self.active_tab = idx;
                            self.push_system(format!("[schedule fired: {label}]"));
                            self.dispatch_prompt(prompt, false);
                            self.active_tab = prev;
                        } else {
                            self.tabs[idx]
                                .feed
                                .push(FeedEntry::System(format!("[schedule skipped while busy: {label}]")));
                        }
                    }
                }
                UiEvent::WizardModels { provider, result } => {
                    if let Some(w) = self.wizard.as_mut().filter(|w| w.is_models()) {
                        // A just-connected provider whose list fails is almost always a bad key / server down.
                        if let (Err(e), Some(scope)) = (&result, &w.scope) {
                            if scope == &provider {
                                let first = e.lines().next().unwrap_or("").chars().take(80).collect::<String>();
                                w.message = Some((format!("Couldn't list models: {first}. Re-enter the key with /provider {provider}."), true));
                            }
                        }
                        w.set_models(&provider, result);
                    }
                }
            }
        }
        // A prompt queued while busy auto-sends once the active tab is idle.
        if !self.tab().busy {
            if let Some(q) = self.tab_mut().queued_prompt.take() {
                if q.starts_with('/') {
                    self.handle_slash_command(&q);
                } else {
                    self.dispatch_prompt(q, false);
                }
            }
        }
        any
    }

    fn handle_schedule_command(&mut self, arg: &str) {
        let trimmed = arg.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("list") {
            if self.schedules.is_empty() {
                self.push_system(
                    "No active schedules. Examples:\n\
                     • `/schedule 30s Check git status`\n\
                     • `/schedule every 5m Run cargo test and summarize failures`\n\
                     • `/schedule clear`",
                );
            } else {
                let lines: Vec<String> = self
                    .schedules
                    .iter()
                    .map(|j| format!("• #{} [{}] — {}", j.id, j.label, j.prompt))
                    .collect();
                self.push_system(format!(
                    "Active Schedules ({}):\n{}\nUse `/schedule clear` to stop all.",
                    self.schedules.len(),
                    lines.join("\n")
                ));
            }
            return;
        }
        if trimmed.eq_ignore_ascii_case("clear") || trimmed.eq_ignore_ascii_case("stop") {
            let n = self.schedules.len();
            for j in self.schedules.drain(..) {
                j.handle.abort();
            }
            self.push_system(format!("Cancelled {n} scheduled job(s)."));
            return;
        }

        let (recurring, rest) = if let Some(after) = trimmed.strip_prefix("every ") {
            (true, after.trim())
        } else {
            (false, trimmed)
        };
        let mut parts = rest.splitn(2, ' ');
        let dur_spec = parts.next().unwrap_or("");
        let prompt = parts.next().unwrap_or("").trim().to_string();
        let Some(dur) = parse_duration_spec(dur_spec) else {
            self.push_system(
                "Invalid duration. Use `10s`, `5m`, or `1h` (e.g. `/schedule 2m Run tests` or `/schedule every 10m Check status`).",
            );
            return;
        };
        if prompt.is_empty() {
            self.push_system("Usage: /schedule [every] <30s|5m|1h> <prompt>");
            return;
        }

        let id = self.next_schedule_id;
        self.next_schedule_id += 1;
        let tab_id = self.tab().id;
        let tx = self.tx.clone();
        let label = if recurring {
            format!("every {dur_spec}")
        } else {
            format!("in {dur_spec}")
        };
        let prompt_clone = prompt.clone();
        let label_clone = label.clone();

        let handle = tokio::spawn(async move {
            if recurring {
                let mut interval = tokio::time::interval(dur);
                interval.tick().await; // skip immediate tick
                loop {
                    interval.tick().await;
                    if tx
                        .send(UiEvent::ScheduledTrigger {
                            tab_id,
                            label: label_clone.clone(),
                            prompt: prompt_clone.clone(),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            } else {
                tokio::time::sleep(dur).await;
                let _ = tx.send(UiEvent::ScheduledTrigger {
                    tab_id,
                    label: label_clone,
                    prompt: prompt_clone,
                });
            }
        });

        self.schedules.push(ScheduledJob {
            id,
            label: label.clone(),
            prompt: prompt.clone(),
            handle,
        });
        self.push_system(format!("Scheduled #{id} ({label}): `{prompt}`"));
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        // The provider/model wizard owns the keyboard while open (search, API-key input, paste).
        if self.wizard.is_some() {
            self.handle_wizard_key(key);
            return;
        }

        // Home overlay owns the keyboard while open: pick a recent conversation, Enter opens a new tab.
        if self.home_open {
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Up => self.home_cursor = self.home_cursor.saturating_sub(1),
                KeyCode::Down => {
                    if self.home_cursor + 1 < self.home_items.len() {
                        self.home_cursor += 1;
                    }
                }
                KeyCode::Enter => {
                    if let Some(s) = self.home_items.get(self.home_cursor).cloned() {
                        self.home_open = false;
                        self.resume_session_new_tab(s);
                    }
                }
                KeyCode::Esc => self.home_open = false,
                KeyCode::Left if ctrl => self.home_open = false,
                _ => {}
            }
            return;
        }

        // Recent chats (landing / Table / Board / Gallery): Down enters the list, Enter opens & continues.
        if !self.skin_picker_open
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            if let Some(sel) = self.recent_sel {
                if !self.recent_pickable() {
                    self.recent_sel = None;
                } else {
                    let n = self.sessions_cached().len().min(Self::RECENT_N);
                    match key.code {
                        KeyCode::Up => {
                            self.recent_sel = sel.checked_sub(1);
                            return;
                        }
                        KeyCode::Down => {
                            if sel + 1 < n {
                                self.recent_sel = Some(sel + 1);
                            }
                            return;
                        }
                        KeyCode::Enter => {
                            self.open_recent(sel);
                            return;
                        }
                        KeyCode::Esc => {
                            self.recent_sel = None;
                            return;
                        }
                        _ => self.recent_sel = None,
                    }
                }
            } else if key.code == KeyCode::Down
                && self.prompt_hist_idx.is_none()
                && self.recent_pickable()
                && !self.sessions_cached().is_empty()
            {
                self.recent_sel = Some(0);
                return;
            }
        }

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);

        // Alt+1..4 switches workspace view (Live / Table / Board / Gallery)
        if alt {
            match key.code {
                KeyCode::Char('1') => {
                    self.view = WorkspaceView::Live;
                    return;
                }
                KeyCode::Char('2') => {
                    self.view = WorkspaceView::Table;
                    return;
                }
                KeyCode::Char('3') => {
                    self.view = WorkspaceView::Board;
                    return;
                }
                KeyCode::Char('4') => {
                    self.view = WorkspaceView::Gallery;
                    return;
                }
                KeyCode::Left => {
                    self.editor.move_left(shift, true);
                    return;
                }
                KeyCode::Right => {
                    self.editor.move_right(shift, true);
                    return;
                }
                _ => {}
            }
        }

        if ctrl {
            match key.code {
                KeyCode::Char('q') | KeyCode::Char('Q') => {
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('c') | KeyCode::Char('C') => {
                    // Windows standard: copy if anything is selected in composer or screen; otherwise exit.
                    if let Some(sel) = self.editor.selected_text().map(str::to_string) {
                        match copy_to_clipboard(&sel) {
                            Ok(_) => {
                                self.editor.clear_selection();
                                self.set_toast(format!("Copied {} chars", sel.chars().count()));
                            }
                            Err(e) => self.set_toast(format!("Copy failed: {e}")),
                        }
                        return;
                    }
                    if let Some(ssel) = self.screen_sel {
                        if ssel.is_non_empty() {
                            let text = self.screen_snap.extract_selection(&ssel);
                            if !text.is_empty() {
                                match copy_to_clipboard(&text) {
                                    Ok(_) => {
                                        self.screen_sel = None;
                                        self.set_toast(format!("Copied {} chars", text.chars().count()));
                                    }
                                    Err(e) => self.set_toast(format!("Copy failed: {e}")),
                                }
                                return;
                            }
                        }
                    }
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('a') | KeyCode::Char('A') => {
                    if self.wizard.is_none() && !self.skin_picker_open {
                        self.editor.select_all();
                        return;
                    }
                }
                KeyCode::Char('x') | KeyCode::Char('X') => {
                    if self.wizard.is_none() && !self.skin_picker_open {
                        if let Some(cut) = self.editor.cut() {
                            match copy_to_clipboard(&cut) {
                                Ok(_) => self.set_toast(format!("Cut {} chars", cut.chars().count())),
                                Err(e) => self.set_toast(format!("Cut clipboard failed: {e}")),
                            }
                            self.slash_cursor = 0;
                        }
                        return;
                    }
                }
                KeyCode::Char('v') | KeyCode::Char('V') => {
                    if self.wizard.is_none() && !self.skin_picker_open {
                        match paste_from_clipboard() {
                            Ok(raw) => {
                                let clean = raw.replace("\r\n", " ").replace('\n', " ");
                                let n = clean.chars().count();
                                if n > 0 {
                                    self.editor.insert_str(&clean);
                                    self.slash_cursor = 0;
                                    self.set_toast(format!("Pasted {n} chars"));
                                }
                            }
                            Err(e) => self.set_toast(format!("Paste failed: {e}")),
                        }
                        return;
                    }
                }
                KeyCode::Char('z') | KeyCode::Char('Z') => {
                    if self.wizard.is_none() && !self.skin_picker_open {
                        if shift {
                            if self.editor.redo() {
                                self.set_toast("Redo");
                            } else {
                                self.handle_slash_command("/redo");
                            }
                        } else if self.editor.undo() {
                            self.set_toast("Undo");
                        } else if self.editor.is_empty() {
                            self.handle_slash_command("/undo");
                        }
                        return;
                    }
                }
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    if !self.pending_approvals.is_empty() {
                        self.resolve_next_approval(true);
                    } else if self.editor.redo() {
                        self.set_toast("Redo");
                    } else if self.editor.is_empty() {
                        self.handle_slash_command("/redo");
                    }
                    return;
                }
                KeyCode::Left => {
                    self.open_home();
                    return;
                }
                KeyCode::Right => {
                    self.editor.move_right(shift, true);
                    return;
                }
                KeyCode::Home => {
                    self.editor.move_home(shift);
                    return;
                }
                KeyCode::End => {
                    self.editor.move_end(shift);
                    return;
                }
                KeyCode::Char('b') => {
                    self.layout = match self.layout {
                        LayoutMode::Minimal => LayoutMode::Studio,
                        LayoutMode::Studio => LayoutMode::Minimal,
                    };
                    return;
                }
                KeyCode::Char('k') => {
                    if self.skin_picker_open {
                        if let Some(prev) = self.skin_before_modal.take() {
                            self.theme = prev;
                        }
                        self.skin_picker_open = false;
                    } else {
                        self.open_skin_picker();
                    }
                    return;
                }
                KeyCode::Char('p') => {
                    // Quick model switch (the wizard itself closes on Ctrl+P).
                    self.open_models_wizard(None, "");
                    return;
                }
                KeyCode::Char('t') => {
                    self.new_tab(None);
                    return;
                }
                KeyCode::Tab | KeyCode::Char(']') => {
                    self.next_tab();
                    return;
                }
                KeyCode::Char('w') => {
                    self.close_active_tab();
                    return;
                }
                KeyCode::Char('T') => {
                    self.reopen_closed_tab();
                    return;
                }
                KeyCode::Char('n') => {
                    self.resolve_next_approval(false);
                    return;
                }
                KeyCode::Char('u') => {
                    self.editor.clear();
                    self.slash_cursor = 0;
                    return;
                }
                KeyCode::Char('l') => {
                    self.tab_mut().feed.clear();
                    self.screen_sel = None;
                    return;
                }
                _ => {}
            }
        }

        if self.skin_picker_open {
            match key.code {
                KeyCode::Esc => {
                    if let Some(prev) = self.skin_before_modal.take() {
                        self.theme = prev;
                    }
                    self.skin_picker_open = false;
                }
                KeyCode::Up => {
                    self.skin_cursor = self.skin_cursor.saturating_sub(1);
                    if let Some(t) = self.skin_list.get(self.skin_cursor).cloned() {
                        self.theme = t;
                    }
                }
                KeyCode::Down => {
                    if !self.skin_list.is_empty() {
                        self.skin_cursor = (self.skin_cursor + 1).min(self.skin_list.len() - 1);
                        if let Some(t) = self.skin_list.get(self.skin_cursor).cloned() {
                            self.theme = t;
                        }
                    }
                }
                KeyCode::Enter => {
                    if let Some(t) = self.skin_list.get(self.skin_cursor).cloned() {
                        self.prefs.skin = t.name.clone();
                        self.theme = t;
                        let _ = theme::save_global_prefs(&self.harness.data_dir, &self.prefs);
                        self.skin_before_modal = None;
                        self.skin_picker_open = false;
                    }
                }
                KeyCode::Char('p') => {
                    if let Some(t) = self.skin_list.get(self.skin_cursor).cloned() {
                        self.prefs.skin = t.name.clone();
                        self.theme = t;
                        let _ = theme::pin_project_prefs(&self.workdir, &self.prefs);
                        self.skin_before_modal = None;
                        self.skin_picker_open = false;
                        self.push_system(format!(
                            "Pinned skin `{}` to `.arh/theme.json`.",
                            self.theme.name
                        ));
                    }
                }
                KeyCode::Char('c') => {
                    self.prefs.calm_mode = !self.prefs.calm_mode;
                    let _ = theme::save_global_prefs(&self.harness.data_dir, &self.prefs);
                }
                _ => {}
            }
            return;
        }

        let at_matches = self.filtered_at_files();
        if !at_matches.is_empty() {
            match key.code {
                KeyCode::Tab | KeyCode::Enter => {
                    let picked = at_matches[self.at_file_cursor.min(at_matches.len() - 1)].0.clone();
                    self.complete_at_file(&picked);
                    return;
                }
                KeyCode::Up => {
                    self.at_file_cursor = self.at_file_cursor.saturating_sub(1);
                    return;
                }
                KeyCode::Down => {
                    self.at_file_cursor = (self.at_file_cursor + 1).min(at_matches.len() - 1);
                    return;
                }
                KeyCode::Esc => {
                    if let Some((start, _)) = self.active_at_query() {
                        let end = self.editor.cursor;
                        self.editor.text.replace_range(start..end, "");
                        self.editor.cursor = start;
                        self.at_file_cursor = 0;
                    }
                    return;
                }
                _ => {}
            }
        }

        let slash_matches = self.filtered_slash_commands();
        if !slash_matches.is_empty() {
            match key.code {
                KeyCode::Tab => {
                    let picked = slash_matches[self.slash_cursor.min(slash_matches.len() - 1)].0;
                    self.editor.set_text(format!("{picked} "));
                    self.slash_cursor = 0;
                    return;
                }
                KeyCode::Up => {
                    self.slash_cursor = self.slash_cursor.saturating_sub(1);
                    return;
                }
                KeyCode::Down => {
                    self.slash_cursor = (self.slash_cursor + 1).min(slash_matches.len() - 1);
                    return;
                }
                KeyCode::Esc => {
                    self.editor.clear();
                    self.slash_cursor = 0;
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Esc => {
                self.editor.clear_selection();
                self.screen_sel = None;
            }
            KeyCode::Tab if self.editor.is_empty() => {
                let next_mode = match self.tab().mode {
                    HarnessMode::Auto => HarnessMode::FreeHand,
                    HarnessMode::FreeHand => HarnessMode::Structured,
                    HarnessMode::Structured => HarnessMode::Auto,
                };
                self.tab_mut().mode = next_mode;
                self.refresh_system_message("");
            }
            KeyCode::F(2) => {
                self.cycle_recent_model();
                return;
            }
            KeyCode::Enter => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    self.editor.insert_char('\n');
                } else {
                    self.handle_submit();
                }
            }
            KeyCode::Backspace => {
                self.editor.backspace();
                self.slash_cursor = 0;
            }
            KeyCode::Delete => {
                self.editor.delete_forward();
                self.slash_cursor = 0;
            }
            KeyCode::Left => {
                self.editor.move_left(shift, false);
            }
            KeyCode::Right => {
                self.editor.move_right(shift, false);
            }
            KeyCode::Home => {
                self.editor.move_home(shift);
            }
            KeyCode::End => {
                self.editor.move_end(shift);
                if !shift {
                    self.tab_mut().scroll_from_bottom = 0;
                }
            }
            KeyCode::Up => {
                if !self.prompt_history.is_empty() {
                    let next_idx = match self.prompt_hist_idx {
                        None => self.prompt_history.len() - 1,
                        Some(i) => i.saturating_sub(1),
                    };
                    self.prompt_hist_idx = Some(next_idx);
                    self.editor.set_text(self.prompt_history[next_idx].clone());
                }
            }
            KeyCode::Down => {
                if let Some(i) = self.prompt_hist_idx {
                    if i + 1 < self.prompt_history.len() {
                        self.prompt_hist_idx = Some(i + 1);
                        self.editor.set_text(self.prompt_history[i + 1].clone());
                    } else {
                        self.prompt_hist_idx = None;
                        self.editor.clear();
                    }
                }
            }
            KeyCode::PageUp => {
                let t = self.tab_mut();
                t.scroll_from_bottom = t.scroll_from_bottom.saturating_add(8);
            }
            KeyCode::PageDown => {
                let t = self.tab_mut();
                t.scroll_from_bottom = t.scroll_from_bottom.saturating_sub(8);
            }
            KeyCode::Char(c) => {
                self.screen_sel = None;
                self.editor.insert_char(c);
                self.slash_cursor = 0;
                self.at_file_cursor = 0;
                if c == '@' {
                    self.workspace_files = index_workspace_files(&self.tab().workdir, 800);
                }
            }
            _ => {}
        }
    }

    fn handle_mouse(&mut self, m: MouseEvent) {
        let col = m.column;
        let row = m.row;
        let composer_input_y = self.composer_area.y.saturating_add(1);
        let in_composer_row = self.composer_area.height >= 2
            && row >= composer_input_y
            && row < composer_input_y + self.composer_input_lines
            && col >= self.composer_area.x
            && col < self.composer_area.x + self.composer_area.width;

        match m.kind {
            MouseEventKind::ScrollUp => {
                let t = self.tab_mut();
                t.scroll_from_bottom = t.scroll_from_bottom.saturating_add(3);
            }
            MouseEventKind::ScrollDown => {
                let t = self.tab_mut();
                t.scroll_from_bottom = t.scroll_from_bottom.saturating_sub(3);
            }
            MouseEventKind::Down(MouseButton::Left) => {
                // Click on the 4 hero view icons (`≡`, `╬`, `║`, `▒`) switches views directly
                if let Some(icon_y) = self.hero_icons_row {
                    if row == icon_y && col >= 3 && col <= 20 {
                        let idx = (col.saturating_sub(3)) / 4;
                        match idx {
                            0 => self.view = WorkspaceView::Live,
                            1 => self.view = WorkspaceView::Table,
                            2 => self.view = WorkspaceView::Board,
                            _ => self.view = WorkspaceView::Gallery,
                        }
                        self.screen_sel = None;
                        return;
                    }
                }

                if in_composer_row {
                    self.screen_sel = None;
                    self.composer_dragging = true;
                    let char_col = self.composer_char_index(col, row);
                    self.editor.set_from_char_col(char_col, false);
                    self.editor.sel_anchor = Some(self.editor.cursor);
                } else {
                    self.composer_dragging = false;
                    self.editor.clear_selection();
                    self.screen_sel = Some(ScreenSelection {
                        anchor: (col, row),
                        focus: (col, row),
                        dragging: true,
                    });
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if self.composer_dragging {
                    let char_col = self.composer_char_index(col, row);
                    self.editor.set_from_char_col(char_col, true);
                } else if let Some(sel) = &mut self.screen_sel {
                    if sel.dragging {
                        sel.focus = (col, row);
                    }
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if self.composer_dragging {
                    self.composer_dragging = false;
                    if self.editor.sel_anchor == Some(self.editor.cursor) {
                        self.editor.clear_selection();
                    }
                } else if let Some(mut sel) = self.screen_sel {
                    sel.dragging = false;
                    if sel.is_non_empty() {
                        self.screen_sel = Some(sel);
                        let extracted = self.screen_snap.extract_selection(&sel);
                        if !extracted.is_empty() {
                            if copy_to_clipboard(&extracted).is_ok() {
                                self.set_toast(format!(
                                    "Copied {} chars (drag-selected)",
                                    extracted.chars().count()
                                ));
                            }
                        }
                    } else {
                        self.screen_sel = None;
                    }
                }
            }
            _ => {}
        }
    }

    fn render(&mut self, f: &mut Frame) {
        let size = f.area();
        // Paint full-canvas themed background
        f.render_widget(
            Block::default().style(
                Style::default()
                    .bg(self.theme.bg.color())
                    .fg(self.theme.fg.color()),
            ),
            size,
        );

        let show_tabs = self.layout == LayoutMode::Studio || self.tabs.len() > 1;
        let show_hero = size.height >= 26
            && (self.tab().feed.is_empty() || self.view != WorkspaceView::Live);
        let header_h = if show_hero { 12 } else { 2 };
        let tab_h = if show_tabs { 1 } else { 0 };
        let approval_h = if self.pending_approvals.is_empty() { 0 } else { 3 };
        // Composer grows with wrapped input lines (capped); the cursor line stays in view.
        let cap = input_cap(size.width);
        let (cur_line, _) = cursor_line_col(&self.editor.text, self.editor.cursor, cap);
        let wrapped_n = wrap_input(&self.editor.text, cap).len();
        let n_input = (wrapped_n.max(cur_line + 1) as u16).min(MAX_INPUT_LINES);
        self.composer_cap = cap;
        self.composer_scroll = cur_line.saturating_sub((MAX_INPUT_LINES - 1) as usize);
        self.composer_input_lines = n_input;
        let composer_h = 5 + n_input; // top rule + input lines + bottom rule + pill + 2-line footer

        let vert = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(tab_h),
                Constraint::Length(header_h),
                Constraint::Min(6),
                Constraint::Length(approval_h),
                Constraint::Length(composer_h),
            ])
            .split(size);

        self.composer_area = vert[4];
        self.hero_icons_row = if show_hero {
            Some(vert[1].y.saturating_add(11))
        } else {
            None
        };

        if show_tabs {
            self.render_tab_bar(f, vert[0]);
        }

        if show_hero {
            self.render_hero(f, vert[1]);
        } else {
            self.render_compact_header(f, vert[1]);
        }

        let show_sidebar = self.layout == LayoutMode::Studio && size.width >= 96;
        if show_sidebar {
            let body = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Min(54), Constraint::Length(34)])
                .split(vert[2]);
            self.render_workspace_view(f, body[0]);
            self.render_sidebar(f, body[1]);
        } else {
            self.render_workspace_view(f, vert[2]);
        }

        if approval_h > 0 {
            self.render_approval_bar(f, vert[3]);
        }
        self.render_composer(f, vert[4]);

        let matches = self.filtered_slash_commands();
        let at_matches = self.filtered_at_files();
        if !matches.is_empty() && self.wizard.is_none() && !self.skin_picker_open && !self.tab().busy {
            self.render_slash_popup(f, vert[4], &matches);
        } else if !at_matches.is_empty() && self.wizard.is_none() && !self.skin_picker_open && !self.tab().busy {
            self.render_at_file_popup(f, vert[4], &at_matches);
        }

        if let Some(w) = &self.wizard {
            let t = self.tab();
            w.render(f, size, &self.theme, (&t.provider, &t.model), &|bin| arh::osar_llm::adapters::which(bin).is_some());
        }
        if self.skin_picker_open {
            self.render_skin_modal(f, size);
        }
        if self.home_open {
            self.render_home_modal(f, size);
        }

        // Snapshot rendered cell text for accurate mouse click-and-drag copy anywhere on screen
        let buf = f.buffer_mut();
        let mut rows = Vec::with_capacity(size.height as usize);
        for y in 0..size.height {
            let mut row_str = String::with_capacity(size.width as usize);
            for x in 0..size.width {
                if let Some(cell) = buf.cell((x, y)) {
                    row_str.push_str(cell.symbol());
                } else {
                    row_str.push(' ');
                }
            }
            rows.push(row_str);
        }
        self.screen_snap = ScreenSnapshot { rows };

        // Highlight active mouse drag selection directly on the rendered frame buffer
        if let Some(sel) = self.screen_sel {
            if sel.is_non_empty() {
                let ((c1, r1), (c2, r2)) = sel.normalized();
                let hi_bg = self.theme.accent.color();
                let hi_fg = self.theme.accent_fg.color();
                for y in r1..=r2.min(size.height.saturating_sub(1)) {
                    let x_start = if y == r1 { c1 } else { 0 };
                    let x_end = if y == r2 {
                        c2.min(size.width.saturating_sub(1))
                    } else {
                        size.width.saturating_sub(1)
                    };
                    for x in x_start..=x_end {
                        if let Some(cell) = buf.cell_mut((x, y)) {
                            cell.set_bg(hi_bg).set_fg(hi_fg);
                        }
                    }
                }
            }
        }
    }

    fn render_tab_bar(&self, f: &mut Frame, area: Rect) {
        let mut spans = vec![Span::raw(" ")];
        for (i, t) in self.tabs.iter().enumerate() {
            let active = i == self.active_tab;
            let dot = if t.busy {
                if self.prefs.calm_mode {
                    "● "
                } else {
                    SPINNER[self.tick % SPINNER.len()]
                }
            } else {
                ""
            };
            let label = format!(" {}:{}{} ", i + 1, dot, t.title);
            let style = if active {
                Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(self.theme.muted.color())
                    .bg(self.theme.surface.color())
            };
            spans.push(Span::styled(label, style));
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(
            " [+ Ctrl+T]  [Ctrl+Tab next]  [Ctrl+W close]",
            Style::default().fg(self.theme.muted.color()),
        ));
        f.render_widget(
            Paragraph::new(Line::from(spans))
                .style(Style::default().bg(self.theme.surface.color())),
            area,
        );
    }

    /// Sketch-faithful Minimal hero: Musaid mascot + `Musaid` + `Your AI Co-worker` + hairline +
    /// 4 Workspace View icons (`≡` `⊞` `▤` `▦`) on left; `Agentic Recursive Harness v0.1.0` &
    /// active runtime line on right. Zero extra quick-action chips.
    fn render_hero(&mut self, f: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(24), Constraint::Min(30)])
            .split(area);

        // Left: Musaid pixel mascot + branding + 4 CP437-safe view icons directly below hairline
        let mut left_lines = render::musaid_mascot_lines(&self.theme);
        let view_icons = [
            (WorkspaceView::Live, "≡"),
            (WorkspaceView::Table, "╬"),
            (WorkspaceView::Board, "║"),
            (WorkspaceView::Gallery, "▒"),
        ];
        let mut icon_spans = vec![Span::raw("   ")];
        for (v, glyph) in view_icons {
            let active = self.view == v;
            let st = if active {
                Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(self.theme.muted.color())
            };
            icon_spans.push(Span::styled(format!(" {glyph} "), st));
            icon_spans.push(Span::raw(" "));
        }
        left_lines.push(Line::from(icon_spans));
        f.render_widget(Paragraph::new(left_lines), cols[0]);

        // Right: Agentic Recursive Harness v0.1.0 + status lines
        let (resolved, prov_lbl, plan_mode) = {
            let tab = self.tab();
            let resolved = tab.mode.resolve(&tab.provider, &tab.model);
            let model_lbl = if tab.model.is_empty() { "model" } else { &tab.model };
            let prov_lbl = if tab.provider.is_empty() {
                "select provider & model (Ctrl+P)".to_string()
            } else {
                format!("{} ({model_lbl})", tab.provider)
            };
            (resolved, prov_lbl, tab.plan_mode)
        };
        let graph = self.tab_graph();
        let (done_t, total_t) = graph.progress();
        let recent_n = self.sessions_cached().len();
        let waiting_n = self.pending_approvals.len()
            + graph
                .tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Blocked)
                .count();

        let mut title_spans = vec![
            Span::styled(
                "Agentic Recursive Harness",
                Style::default()
                    .fg(self.theme.fg.color())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  v{}", env!("CARGO_PKG_VERSION")),
                Style::default().fg(self.theme.muted.color()),
            ),
        ];
        if plan_mode {
            title_spans.push(Span::raw("  "));
            title_spans.push(Span::styled(
                " PLAN ",
                Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.warning.color())
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if self.prefs.calm_mode {
            title_spans.push(Span::raw("  "));
            title_spans.push(Span::styled(
                " CALM ",
                Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.secondary.color())
                    .add_modifier(Modifier::BOLD),
            ));
        }

        let mut view_spans = vec![Span::styled("Views: ", Style::default().fg(self.theme.muted.color()))];
        for (idx, (v, glyph)) in view_icons.iter().enumerate() {
            if idx > 0 {
                view_spans.push(Span::styled(" · ", Style::default().fg(self.theme.border.color())));
            }
            let active = self.view == *v;
            view_spans.push(Span::styled(
                format!("{glyph} {}", v.label()),
                if active {
                    Style::default()
                        .fg(self.theme.accent.color())
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(self.theme.muted.color())
                },
            ));
        }
        view_spans.push(Span::styled("  (Alt+1..4)", Style::default().fg(self.theme.border.color())));

        let right_lines = vec![
            Line::raw(""),
            Line::from(title_spans),
            Line::from(vec![
                Span::styled(format!("{resolved:?}"), Style::default().fg(self.theme.accent.color())),
                Span::styled("  ·  ", Style::default().fg(self.theme.muted.color())),
                Span::styled(
                    prov_lbl,
                    Style::default().fg(self.theme.fg.color()),
                ),
                Span::styled("  ·  ", Style::default().fg(self.theme.muted.color())),
                Span::styled(
                    self.workdir.display().to_string(),
                    Style::default().fg(self.theme.muted.color()),
                ),
            ]),
            Line::from(Span::styled(
                format!(
                    "{waiting_n} awaiting input · {recent_n} recent sessions · {done_t}/{total_t} tasks · OSAR runtime ready"
                ),
                Style::default().fg(self.theme.muted.color()),
            )),
            Line::raw(""),
            Line::from(view_spans),
        ];
        f.render_widget(Paragraph::new(right_lines).wrap(Wrap { trim: false }), cols[1]);
    }

    fn render_compact_header(&self, f: &mut Frame, area: Rect) {
        let tab = self.tab();
        let resolved = tab.mode.resolve(&tab.provider, &tab.model);
        let spin = if tab.busy {
            let icon = if self.prefs.calm_mode {
                "●"
            } else {
                SPINNER[self.tick % SPINNER.len()]
            };
            format!("{icon} {}", tab.status_phase)
        } else {
            "● Ready".into()
        };
        let mut spans = vec![
            Span::raw(" "),
            Span::styled(
                "ARH",
                Style::default()
                    .fg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" v{}", env!("CARGO_PKG_VERSION")),
                Style::default().fg(self.theme.muted.color()),
            ),
            Span::styled("  ·  ", Style::default().fg(self.theme.border.color())),
            Span::styled(
                format!("{resolved:?}"),
                Style::default().fg(self.theme.secondary.color()),
            ),
            Span::styled("  ·  ", Style::default().fg(self.theme.border.color())),
            Span::styled(
                format!("View: {}", self.view.label()),
                Style::default().fg(self.theme.accent.color()),
            ),
            Span::styled(" (Alt+1..4)  ·  ", Style::default().fg(self.theme.muted.color())),
            Span::styled(
                spin,
                Style::default().fg(if tab.busy {
                    self.theme.warning.color()
                } else {
                    self.theme.success.color()
                }),
            ),
        ];
        if tab.plan_mode {
            spans.push(Span::styled(
                "  [PLAN]",
                Style::default()
                    .fg(self.theme.warning.color())
                    .add_modifier(Modifier::BOLD),
            ));
        }
        let rule = "─".repeat(area.width as usize);
        let p = Paragraph::new(vec![
            Line::from(spans),
            Line::from(Span::styled(rule, Style::default().fg(self.theme.border.color()))),
        ]);
        f.render_widget(p, area);
    }

    fn render_workspace_view(&mut self, f: &mut Frame, area: Rect) {
        match self.view {
            WorkspaceView::Live => self.render_live_view(f, area),
            WorkspaceView::Table => self.render_table_view(f, area),
            WorkspaceView::Board => self.render_board_view(f, area),
            WorkspaceView::Gallery => self.render_gallery_view(f, area),
        }
    }

    fn render_live_view(&mut self, f: &mut Frame, area: Rect) {
        // Clean borderless Minimal landing screen when feed is empty (matches Raj's sketch!)
        if self.tab().feed.is_empty() && !self.tab().busy {
            self.render_minimal_landing(f, area);
            return;
        }

        let max_w = area.width.saturating_sub(4).max(32) as usize;
        let key = {
            let tab = self.tab();
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            let mut running = false;
            for entry in &tab.feed {
                match entry {
                    FeedEntry::Tool { name, label, status, is_read } => {
                        0u8.hash(&mut h);
                        name.hash(&mut h);
                        label.hash(&mut h);
                        status.hash(&mut h);
                        is_read.hash(&mut h);
                        if status == "running" {
                            running = true;
                        }
                    }
                    FeedEntry::Diff { title, diff } => { 1u8.hash(&mut h); title.hash(&mut h); diff.hash(&mut h); }
                    FeedEntry::User(t) => { 2u8.hash(&mut h); t.hash(&mut h); }
                    FeedEntry::Assistant(t) => { 3u8.hash(&mut h); t.hash(&mut h); }
                    FeedEntry::Thinking(t) => { 4u8.hash(&mut h); t.hash(&mut h); }
                    FeedEntry::System(t) => { 5u8.hash(&mut h); t.hash(&mut h); }
                }
            }
            FeedKey {
                feed_len: tab.feed.len(),
                sig: h.finish(),
                calm: self.prefs.calm_mode,
                width: area.width,
                theme: self.theme.name.clone(),
                anim: if running { self.tick / 2 } else { 0 },
            }
        };
        let hit = matches!(&self.tab().feed_cache, Some((k, _)) if *k == key);
        let mut lines = if hit {
            self.tab().feed_cache.as_ref().unwrap().1.clone()
        } else {
            let built = self.build_feed_lines(max_w);
            self.tab_mut().feed_cache = Some((key, built.clone()));
            built
        };

        if self.tab().busy {
            if !self.tab().streaming_buf.is_empty() {
                // Re-parse the growing stream at most ~10fps instead of on every chunk.
                let skey = StreamKey {
                    bucket: self.tick / 2,
                    len: self.tab().streaming_buf.len(),
                    width: area.width,
                    theme: self.theme.name.clone(),
                };
                let shit = matches!(&self.tab().stream_cache, Some((k, _)) if *k == skey);
                let slines = if shit {
                    self.tab().stream_cache.as_ref().unwrap().1.clone()
                } else {
                    let built = render::render_markdown(&self.tab().streaming_buf, &self.theme, max_w);
                    self.tab_mut().stream_cache = Some((skey, built.clone()));
                    built
                };
                lines.push(Line::from(vec![Span::styled(
                    "◆ ARH (streaming)",
                    Style::default().fg(self.theme.success.color()).add_modifier(Modifier::BOLD),
                )]));
                lines.extend(slines);
            } else {
                let icon = if self.prefs.calm_mode {
                    "●"
                } else {
                    SPINNER[self.tick % SPINNER.len()]
                };
                lines.push(Line::from(vec![Span::styled(
                    format!("  {icon} {}", self.tab().status_phase),
                    Style::default().fg(self.theme.warning.color()),
                )]));
            }
        }

        let tab = self.tab();
        let inner_height = area.height.saturating_sub(2) as usize;
        let inner_width = area.width.saturating_sub(4).max(20) as usize;
        let est_rows: usize = lines
            .iter()
            .map(|l| l.width().max(1).div_ceil(inner_width))
            .sum();
        let max_scroll = est_rows.saturating_sub(inner_height) as u16;
        let scroll_y = max_scroll.saturating_sub(tab.scroll_from_bottom);

        let mut p = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((scroll_y, 0));

        if self.layout == LayoutMode::Studio {
            let title = if tab.scroll_from_bottom > 0 {
                format!(" {} (scrolled -{} · End to follow) ", tab.title, tab.scroll_from_bottom)
            } else {
                format!(" {} ", tab.title)
            };
            p = p.block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(self.theme.border.color()))
                    .title(Span::styled(title, Style::default().fg(self.theme.fg.color()))),
            );
        }
        f.render_widget(p, area);
    }

    /// Feed entries → styled lines; cached by `render_live_view` so markdown is parsed only on change.
    fn build_feed_lines(&self, max_w: usize) -> Vec<Line<'static>> {
        let tab = self.tab();
        let mut lines: Vec<Line<'static>> = Vec::new();
        let mut folded_reads = 0usize;

        let flush_folded = |count: &mut usize, out: &mut Vec<Line<'static>>, theme: &ThemePalette| {
            if *count > 0 {
                out.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(
                        format!("· {} read-only tool call(s) completed (Calm Mode)", *count),
                        Style::default().fg(theme.muted.color()),
                    ),
                ]));
                *count = 0;
            }
        };

        for entry in &tab.feed {
            match entry {
                FeedEntry::Tool {
                    label,
                    status,
                    is_read,
                    ..
                } => {
                    if self.prefs.calm_mode && *is_read && status == "done" {
                        folded_reads += 1;
                        continue;
                    }
                    flush_folded(&mut folded_reads, &mut lines, &self.theme);
                    let (icon, color) = match status.as_str() {
                        "running" => (
                            if self.prefs.calm_mode {
                                "●"
                            } else {
                                SPINNER[self.tick % SPINNER.len()]
                            },
                            self.theme.warning.color(),
                        ),
                        "done" => ("✓", self.theme.success.color()),
                        "waiting" => ("⏸", self.theme.secondary.color()),
                        _ => ("✗", self.theme.error.color()),
                    };
                    lines.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(
                            format!("[{icon}] "),
                            Style::default().fg(color).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(label.clone(), Style::default().fg(self.theme.warning.color())),
                        Span::styled(
                            format!(" ({status})"),
                            Style::default().fg(self.theme.muted.color()),
                        ),
                    ]));
                }
                FeedEntry::Diff { title, diff } => {
                    flush_folded(&mut folded_reads, &mut lines, &self.theme);
                    lines.extend(render::render_diff_card(title, diff, &self.theme));
                    lines.push(Line::raw(""));
                }
                FeedEntry::User(t) => {
                    flush_folded(&mut folded_reads, &mut lines, &self.theme);
                    lines.push(Line::from(vec![Span::styled(
                        "▶ You",
                        Style::default()
                            .fg(self.theme.accent.color())
                            .add_modifier(Modifier::BOLD),
                    )]));
                    for l in t.lines() {
                        lines.push(Line::from(Span::styled(
                            format!("  {l}"),
                            Style::default().fg(self.theme.fg.color()),
                        )));
                    }
                    lines.push(Line::raw(""));
                }
                FeedEntry::Assistant(t) => {
                    flush_folded(&mut folded_reads, &mut lines, &self.theme);
                    lines.push(Line::from(vec![Span::styled(
                        "◆ ARH",
                        Style::default()
                            .fg(self.theme.success.color())
                            .add_modifier(Modifier::BOLD),
                    )]));
                    lines.extend(render::render_markdown(t, &self.theme, max_w));
                    lines.push(Line::raw(""));
                }
                FeedEntry::Thinking(t) => {
                    if self.prefs.calm_mode {
                        continue;
                    }
                    flush_folded(&mut folded_reads, &mut lines, &self.theme);
                    for l in t.lines().take(5) {
                        lines.push(Line::from(Span::styled(
                            format!("  ⋯ {l}"),
                            Style::default()
                                .fg(self.theme.muted.color())
                                .add_modifier(Modifier::ITALIC),
                        )));
                    }
                }
                FeedEntry::System(t) => {
                    flush_folded(&mut folded_reads, &mut lines, &self.theme);
                    for l in t.lines() {
                        lines.push(Line::from(Span::styled(
                            format!("  {l}"),
                            Style::default().fg(self.theme.secondary.color()),
                        )));
                    }
                    lines.push(Line::raw(""));
                }
            }
        }
        flush_folded(&mut folded_reads, &mut lines, &self.theme);
        lines
    }

    /// Borderless `Needs input` / `Recent` landing list matching Raj's sketch.
    fn render_minimal_landing(&mut self, f: &mut Frame, area: Rect) {
        let mut lines: Vec<Line<'static>> = vec![Line::raw("")];
        let graph = self.tab_graph();

        // Section 1: Needs input (pending approvals + blocked tasks)
        lines.push(Line::from(Span::styled(
            "  Needs input",
            Style::default()
                .fg(self.theme.muted.color())
                .add_modifier(Modifier::BOLD),
        )));
        let mut any_input = false;
        for a in &self.pending_approvals {
            any_input = true;
            lines.push(Line::from(vec![
                Span::styled("  * ", Style::default().fg(self.theme.accent.color()).add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!("{:<20} ", a.tool),
                    Style::default().fg(self.theme.fg.color()).add_modifier(Modifier::BOLD),
                ),
                Span::styled(a.reason.clone(), Style::default().fg(self.theme.muted.color())),
            ]));
        }
        for t in graph.tasks.iter().filter(|t| t.status == TaskStatus::Blocked) {
            any_input = true;
            lines.push(Line::from(vec![
                Span::styled("  * ", Style::default().fg(self.theme.accent.color()).add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!("{:<20} ", t.id),
                    Style::default().fg(self.theme.fg.color()).add_modifier(Modifier::BOLD),
                ),
                Span::styled(t.title.clone(), Style::default().fg(self.theme.muted.color())),
            ]));
        }
        if !any_input {
            lines.push(Line::from(Span::styled(
                "    No approvals or blocked tasks right now.",
                Style::default().fg(self.theme.muted.color()),
            )));
        }

        lines.push(Line::raw(""));
        // Section 2: Recent sessions or active Task DAG items
        lines.push(Line::from(Span::styled(
            "  Recent",
            Style::default()
                .fg(self.theme.muted.color())
                .add_modifier(Modifier::BOLD),
        )));
        let sessions = self.sessions_cached();
        if !sessions.is_empty() {
            for (i, s) in sessions.iter().take(Self::RECENT_N).enumerate() {
                let preview = s
                    .feed
                    .iter()
                    .rev()
                    .find_map(|e| match e {
                        FeedEntry::User(u) => Some(u.replace('\n', " ")),
                        _ => None,
                    })
                    .unwrap_or_else(|| format!("{} messages ({})", s.history.len(), s.provider));
                let cut: String = preview.chars().take(58).collect();
                let (marker, tag_style) = self.recent_marker(i);
                lines.push(Line::from(vec![
                    marker,
                    Span::styled(format!("{:<20}", s.tag), tag_style),
                    Span::raw(" "),
                    Span::styled(cut, Style::default().fg(self.theme.muted.color())),
                    Span::styled(
                        format!("  {}", format_age(s.saved_at_ms)),
                        Style::default().fg(self.theme.border.color()),
                    ),
                ]));
            }
            lines.push(self.recent_hint());
        } else if !graph.tasks.is_empty() {
            for t in graph.tasks.iter().take(6) {
                let st_col = match t.status {
                    TaskStatus::Done => self.theme.success.color(),
                    TaskStatus::InProgress => self.theme.accent.color(),
                    TaskStatus::Blocked => self.theme.error.color(),
                    TaskStatus::Pending => self.theme.muted.color(),
                };
                lines.push(Line::from(vec![
                    Span::styled("  · ", Style::default().fg(st_col)),
                    Span::styled(
                        format!("{:<6} ", t.id),
                        Style::default().fg(self.theme.fg.color()).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(t.title.clone(), Style::default().fg(self.theme.fg.color())),
                    Span::styled(
                        format!("  [{}]", t.status.as_str()),
                        Style::default().fg(st_col),
                    ),
                ]));
            }
        } else {
            lines.push(Line::from(Span::styled(
                "    Type a prompt below, `/prd <brief>` to generate tasks, or `/demo` for rich output.",
                Style::default().fg(self.theme.muted.color()),
            )));
        }

        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
    }

    /// Table View (`Alt+2` / `/view table`): structured Task DAG & readiness table.
    fn render_table_view(&mut self, f: &mut Frame, area: Rect) {
        let g = self.tab_graph();
        let width = area.width.saturating_sub(2) as usize;
        if g.tasks.is_empty() {
            let mut lines = vec![
                Line::raw(""),
                Line::from(Span::styled(
                    "  ╬ Table View — .arh/tasks.json is empty",
                    Style::default()
                        .fg(self.theme.accent.color())
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    "  Run `/prd <file or brief>` to decompose a project, or `/tasks add <title>` to add tasks.",
                    Style::default().fg(self.theme.muted.color()),
                )),
                Line::raw(""),
            ];
            lines.extend(self.recent_rows(width));
            f.render_widget(Paragraph::new(lines), area);
            return;
        }

        let (done, total) = g.progress();
        let mut md = format!(
            "## ╬ Workspace Tasks ({done}/{total} done · `.arh/tasks.json`)\n\
             | ID | Title | Status | Prio | Depends | Ready |\n\
             |---|---|---|---|---|---|\n"
        );
        for t in &g.tasks {
            let deps = if t.depends_on.is_empty() {
                "—".into()
            } else {
                t.depends_on.join(",")
            };
            let ready = if t.status == TaskStatus::Done {
                "done"
            } else if g.is_unblocked(t) {
                "yes"
            } else {
                "waiting"
            };
            md.push_str(&format!(
                "| {} | {} | {} | P{} | {} | {} |\n",
                t.id,
                t.title.replace('|', "/"),
                t.status.as_str(),
                t.priority,
                deps,
                ready
            ));
        }
        let mut lines = render::render_markdown(&md, &self.theme, width);
        lines.push(Line::raw(""));
        lines.extend(self.recent_rows(width));
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
    }

    /// Board View (`Alt+3` / `/view board`): 3-column terminal Kanban board.
    fn render_board_view(&mut self, f: &mut Frame, area: Rect) {
        let g = self.tab_graph();
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Ratio(1, 4),
                Constraint::Ratio(1, 4),
                Constraint::Ratio(1, 4),
                Constraint::Ratio(1, 4),
            ])
            .split(area);

        let mut col_recent: Vec<Line<'static>> = Vec::new();
        for (i, s) in self.sessions_cached().into_iter().take(Self::RECENT_N).enumerate() {
            let (marker, tag_style) = self.recent_marker(i);
            col_recent.push(Line::from(vec![marker, Span::styled(s.tag.clone(), tag_style)]));
            col_recent.push(Line::from(Span::styled(
                format!("    {} msgs · {}", s.history.len(), format_age(s.saved_at_ms)),
                Style::default().fg(self.theme.muted.color()),
            )));
        }
        if !col_recent.is_empty() {
            col_recent.push(Line::raw(""));
            col_recent.push(self.recent_hint());
        }

        let mut col_blocked = Vec::new();
        let mut col_active = Vec::new();
        let mut col_done = Vec::new();

        for a in &self.pending_approvals {
            col_blocked.push(Line::from(vec![
                Span::styled("● ", Style::default().fg(self.theme.warning.color())),
                Span::styled(
                    format!("APPROVE {}", a.tool),
                    Style::default().fg(self.theme.fg.color()).add_modifier(Modifier::BOLD),
                ),
            ]));
            col_blocked.push(Line::from(Span::styled(
                format!("  {}", a.reason),
                Style::default().fg(self.theme.muted.color()),
            )));
            col_blocked.push(Line::raw(""));
        }

        for t in &g.tasks {
            let card_title = Line::from(vec![
                Span::styled(
                    format!("{} ", t.id),
                    Style::default()
                        .fg(self.theme.accent.color())
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("[P{}] ", t.priority),
                    Style::default().fg(self.theme.secondary.color()),
                ),
                Span::styled(t.title.clone(), Style::default().fg(self.theme.fg.color())),
            ]);
            let deps = if t.depends_on.is_empty() {
                "no deps".into()
            } else {
                format!("deps: {}", t.depends_on.join(", "))
            };
            let card_meta = Line::from(Span::styled(
                format!("  {} · {}", t.status.as_str(), deps),
                Style::default().fg(self.theme.muted.color()),
            ));

            match t.status {
                TaskStatus::Blocked => {
                    col_blocked.push(card_title);
                    col_blocked.push(card_meta);
                    col_blocked.push(Line::raw(""));
                }
                TaskStatus::Pending | TaskStatus::InProgress => {
                    col_active.push(card_title);
                    col_active.push(card_meta);
                    col_active.push(Line::raw(""));
                }
                TaskStatus::Done => {
                    col_done.push(card_title);
                    col_done.push(card_meta);
                    col_done.push(Line::raw(""));
                }
            }
        }

        let render_col = |f: &mut Frame, rect: Rect, title: &str, col_accent: ratatui::style::Color, items: Vec<Line<'static>>| {
            let body = if items.is_empty() {
                vec![Line::from(Span::styled(
                    " (empty)",
                    Style::default().fg(self.theme.muted.color()),
                ))]
            } else {
                items
            };
            let w = Paragraph::new(body).wrap(Wrap { trim: false }).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(self.theme.border.color()))
                    .title(Span::styled(
                        format!(" {title} "),
                        Style::default().fg(col_accent).add_modifier(Modifier::BOLD),
                    )),
            );
            f.render_widget(w, rect);
        };

        render_col(f, cols[0], "Needs Input / Blocked", self.theme.error.color(), col_blocked);
        render_col(f, cols[1], "Pending / In Progress", self.theme.accent.color(), col_active);
        render_col(f, cols[2], "Done", self.theme.success.color(), col_done);
        render_col(f, cols[3], "Recent chats", self.theme.secondary.color(), col_recent);
    }

    /// Gallery View (`Alt+4` / `/view gallery`): 2-column card grid of sessions, tabs, and milestones.
    fn render_gallery_view(&mut self, f: &mut Frame, area: Rect) {
        let mut cards: Vec<(String, String, String, bool)> = Vec::new();
        for t in &self.tabs {
            cards.push((
                format!("Active Tab: {}", t.title),
                format!("{} · {}", t.provider, if t.model.is_empty() { "default" } else { &t.model }),
                format!("{} msgs · {} tools · ~{} tok", t.history.len(), t.meter.tool_calls, t.meter.ctx_tokens),
                false,
            ));
        }
        for (i, s) in self.sessions_cached().into_iter().take(Self::RECENT_N).enumerate() {
            let sel = self.recent_sel == Some(i);
            cards.push((
                format!("{}Chat: {}", if sel { "▸ " } else { "" }, s.tag),
                format!("{} · {}", s.provider, format_age(s.saved_at_ms)),
                if sel {
                    format!("{} messages · Enter to open & continue", s.history.len())
                } else {
                    format!("{} messages · ↓ to select", s.history.len())
                },
                sel,
            ));
        }
        let g = self.tab_graph();
        if !g.tasks.is_empty() {
            let (d, tot) = g.progress();
            cards.push((
                format!("Task DAG: {}", g.project),
                format!("{d}/{tot} completed"),
                g.next_unblocked()
                    .map(|n| format!("Next: {} — {}", n.id, n.title))
                    .unwrap_or_else(|| "All tasks complete".into()),
                false,
            ));
        }

        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(area);

        let mut left_lines: Vec<Line<'static>> = Vec::new();
        let mut right_lines: Vec<Line<'static>> = Vec::new();
        for (i, (title, sub, meta, sel)) in cards.into_iter().enumerate() {
            let target = if i % 2 == 0 { &mut left_lines } else { &mut right_lines };
            let title_style = if sel {
                Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD)
            };
            target.push(Line::from(Span::styled(format!(" ╭─ {title}"), title_style)));
            target.push(Line::from(Span::styled(
                format!(" │  {sub}"),
                Style::default().fg(self.theme.fg.color()),
            )));
            target.push(Line::from(Span::styled(
                format!(" │  {meta}"),
                Style::default().fg(self.theme.muted.color()),
            )));
            target.push(Line::from(Span::styled(
                " ╰────────────────────────────────────",
                Style::default().fg(self.theme.border.color()),
            )));
            target.push(Line::raw(""));
        }

        f.render_widget(Paragraph::new(left_lines).wrap(Wrap { trim: false }), cols[0]);
        f.render_widget(Paragraph::new(right_lines).wrap(Wrap { trim: false }), cols[1]);
    }

    fn render_sidebar(&mut self, f: &mut Frame, area: Rect) {
        let sections = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Length(8),
                Constraint::Length(8),
                Constraint::Min(5),
            ])
            .split(area);

        let tab = self.tab();
        let border = Style::default().fg(self.theme.border.color());

        let ctx_k = tab.meter.ctx_tokens as f64 / 1000.0;
        let budget = self.ctx_budget();
        let budget_k = budget / 1000;
        let ratio = (tab.meter.ctx_tokens as f64 / budget as f64).clamp(0.0, 1.0);
        let gauge = Gauge::default()
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border)
                    .title(Span::styled(" Context Window ", Style::default().fg(self.theme.fg.color()))),
            )
            .gauge_style(Style::default().fg(if ratio > 0.75 {
                self.theme.error.color()
            } else {
                self.theme.accent.color()
            }))
            .ratio(ratio)
            .label(format!("{ctx_k:.1}K / {budget_k}K tok"));
        f.render_widget(gauge, sections[0]);

        let meter_lines = vec![
            Line::from(format!(" Turns:       {}", tab.meter.turns)),
            Line::from(format!(
                " Tool calls:  {} ({} parallel)",
                tab.meter.tool_calls, tab.meter.parallel_batches
            )),
            Line::from(format!(" Pruned msgs: {}", tab.meter.pruned_count)),
            Line::from(format!(" Cache hit:   {:.0}%", tab.meter.cache_pct)),
            Line::from(format!(" Est. cost:   ${:.4}", tab.meter.cost_usd)),
            Line::from(format!(" Last turn:   {}ms", tab.meter.last_ms)),
        ];
        let meter_w = Paragraph::new(meter_lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(Span::styled(" FreeHand Meter ", Style::default().fg(self.theme.secondary.color()))),
        );
        f.render_widget(meter_w, sections[1]);

        let g = self.tab_graph();
        let (done_t, total_t) = g.progress();
        let mut task_lines: Vec<Line<'static>> = Vec::new();
        if g.tasks.is_empty() {
            task_lines.push(Line::from(Span::styled(
                " No .arh/tasks.json yet",
                Style::default().fg(self.theme.muted.color()),
            )));
            task_lines.push(Line::from(Span::styled(
                " Run /prd or /tasks add",
                Style::default().fg(self.theme.muted.color()),
            )));
        } else {
            for t in g.tasks.iter().take(5) {
                let (sym, col) = match t.status {
                    TaskStatus::Done => ("✓", self.theme.success.color()),
                    TaskStatus::InProgress => ("▸", self.theme.accent.color()),
                    TaskStatus::Blocked => ("!", self.theme.error.color()),
                    TaskStatus::Pending => ("○", self.theme.muted.color()),
                };
                let short: String = t.title.chars().take(22).collect();
                task_lines.push(Line::from(vec![
                    Span::styled(format!(" {sym} "), Style::default().fg(col)),
                    Span::styled(format!("{} ", t.id), Style::default().fg(self.theme.fg.color())),
                    Span::styled(short, Style::default().fg(self.theme.muted.color())),
                ]));
            }
        }
        let tasks_w = Paragraph::new(task_lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(Span::styled(
                    format!(" Task Master ({done_t}/{total_t}) "),
                    Style::default().fg(self.theme.accent.color()),
                )),
        );
        f.render_widget(tasks_w, sections[2]);

        let mut items: Vec<ListItem> = self
            .harness
            .skills
            .list()
            .into_iter()
            .map(|s| {
                ListItem::new(Line::from(vec![
                    Span::styled("★ ", Style::default().fg(self.theme.success.color())),
                    Span::raw(format!("{} (v{}, ~{}t)", s.id, s.version, s.token_estimate())),
                ]))
            })
            .collect();
        for (name, _) in detect_open_world_probes(&self.workdir) {
            items.push(ListItem::new(Line::from(vec![
                Span::styled("⚡ ", Style::default().fg(self.theme.warning.color())),
                Span::raw(format!("probe: {name}")),
            ])));
        }
        items.push(ListItem::new(Line::from(vec![
            Span::styled("◆ ", Style::default().fg(self.theme.accent.color())),
            Span::raw(format!(
                "skin: {}{}",
                self.theme.name,
                if self.prefs.calm_mode { " (calm)" } else { "" }
            )),
        ])));
        let skills_w = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(Span::styled(
                    " RRSI Skills & Probes ",
                    Style::default().fg(self.theme.success.color()),
                )),
        );
        f.render_widget(skills_w, sections[3]);
    }

    fn render_approval_bar(&self, f: &mut Frame, area: Rect) {
        if let Some(a) = self.pending_approvals.first() {
            let line = Line::from(vec![
                Span::styled(
                    " APPROVAL REQUIRED ",
                    Style::default()
                        .fg(self.theme.accent_fg.color())
                        .bg(self.theme.warning.color())
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(" {} — {}  ", a.tool, a.reason)),
                Span::styled(
                    "[Ctrl+Y Approve]",
                    Style::default()
                        .fg(self.theme.success.color())
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                Span::styled(
                    "[Ctrl+N Deny]",
                    Style::default()
                        .fg(self.theme.error.color())
                        .add_modifier(Modifier::BOLD),
                ),
            ]);
            let bar = Paragraph::new(line).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(self.theme.warning.color())),
            );
            f.render_widget(bar, area);
        }
    }

    /// Sketch-faithful horizontal-rule composer:
    /// Line 0: top hairline
    /// Line 1: coral-pink `▌` left bar + `> input`
    /// Line 2: bottom hairline
    /// Line 3: `FreeHand` pill + `provider · model · OSAR`
    /// Line 4: `Context X.XK / 48K · Tasks D/T · Skin: <name>`
    /// Line 5: `/ commands · tab mode · alt+1-4 views · ctrl+p provider · ctrl+b studio · ctrl+k skins · ctrl+c exit`
    fn render_composer(&mut self, f: &mut Frame, area: Rect) {
        let cap = self.composer_cap.max(8);
        let scroll = self.composer_scroll;
        let n_input = self.composer_input_lines.max(1) as usize;
        let layout = layout_input(&self.editor.text, cap);
        self.composer_line_starts = layout.iter().map(|(s, _)| *s).collect();
        let wrapped: Vec<String> = layout.into_iter().map(|(_, s)| s).collect();
        let tab = self.tab();
        let rule = "─".repeat(area.width as usize);
        let rule_style = Style::default().fg(self.theme.border.color());

        // Wrapped multi-line input: char-wrap at composer width, selection spans split per line.
        let sel_chars = self.editor.selection().map(|(s, e)| {
            (self.editor.text[..s].chars().count(), self.editor.text[..e].chars().count())
        });
        let mut input_lines: Vec<Line<'static>> = Vec::new();
        for i in 0..n_input {
            let gi = scroll + i;
            let mut spans = if gi == 0 {
                vec![
                    Span::styled("▌ ", Style::default().fg(self.theme.accent.color()).add_modifier(Modifier::BOLD)),
                    Span::styled("> ", Style::default().fg(self.theme.accent.color()).add_modifier(Modifier::BOLD)),
                ]
            } else {
                vec![Span::raw("    ")]
            };
            let line_text = wrapped.get(gi).cloned().unwrap_or_default();
            if gi == 0 && self.editor.is_empty() && !tab.busy {
                spans.push(Span::styled(
                    "Ask anything... \"Build a landing page or run /next\"",
                    Style::default().fg(self.theme.muted.color()),
                ));
            } else if let Some((ss, se)) = sel_chars {
                let g0 = self.composer_line_starts.get(gi).copied().unwrap_or(gi * cap);
                let line_chars: Vec<char> = line_text.chars().collect();
                let g1 = g0 + line_chars.len();
                let fg = self.theme.fg.color();
                let sel_style = Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD);
                let seg = |a: usize, b: usize, selected: bool, out: &mut Vec<Span<'static>>| {
                    if b <= a {
                        return;
                    }
                    let s: String = line_chars[a - g0..b - g0].iter().collect();
                    out.push(Span::styled(s, if selected { sel_style } else { Style::default().fg(fg) }));
                };
                seg(g0, ss.min(g1).max(g0), false, &mut spans);
                seg(ss.max(g0).min(g1), se.max(g0).min(g1), true, &mut spans);
                seg(se.max(g0).min(g1), g1, false, &mut spans);
            } else {
                spans.push(Span::styled(line_text, Style::default().fg(self.theme.fg.color())));
            }
            input_lines.push(Line::from(spans));
        }

        let resolved = tab.mode.resolve(&tab.provider, &tab.model);
        let model_lbl = if tab.model.is_empty() { "model" } else { &tab.model };
        let prov_strip = if tab.provider.is_empty() {
            "  select provider & model (Ctrl+P) · OSAR".to_string()
        } else {
            format!("  {} · {model_lbl} · OSAR", tab.provider)
        };
        let mut badge_spans = vec![
            Span::raw(" "),
            Span::styled(
                format!(" {resolved:?} "),
                Style::default()
                    .fg(self.theme.accent_fg.color())
                    .bg(self.theme.accent.color())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(prov_strip, Style::default().fg(self.theme.fg.color())),
        ];
        if tab.plan_mode {
            badge_spans.push(Span::styled(
                "  [PLAN]",
                Style::default().fg(self.theme.warning.color()).add_modifier(Modifier::BOLD),
            ));
        }
        if self.prefs.calm_mode {
            badge_spans.push(Span::styled(
                "  [CALM]",
                Style::default().fg(self.theme.secondary.color()),
            ));
        }
        if let Some((msg, until)) = &self.toast {
            if self.tick <= *until {
                badge_spans.push(Span::styled(
                    format!("   ✓ {msg}"),
                    Style::default().fg(self.theme.success.color()).add_modifier(Modifier::BOLD),
                ));
            }
        }

        let ctx_k = tab.meter.ctx_tokens as f64 / 1000.0;
        let tab_busy = tab.busy;
        let g = self.tab_graph();
        let (done_t, total_t) = g.progress();
        let footer1 = Line::from(Span::styled(
            format!(
                " Context {ctx_k:.1}K / {}K  ·  Tasks {done_t}/{total_t}  ·  Skin: {}",
                self.ctx_budget() / 1000,
                self.theme.name
            ),
            Style::default().fg(self.theme.muted.color()),
        ));
        let footer2 = Line::from(Span::styled(
            " / commands · shift+enter newline · F2 models · ctrl+shift+t reopen tab · alt+1-4 views · ctrl+k skins",
            Style::default().fg(self.theme.border.color()),
        ));

        let mut lines = vec![Line::from(Span::styled(rule.clone(), rule_style))];
        lines.extend(input_lines);
        lines.push(Line::from(Span::styled(rule, rule_style)));
        lines.push(Line::from(badge_spans));
        lines.push(footer1);
        lines.push(footer2);
        f.render_widget(Paragraph::new(lines), area);

        if !tab_busy && self.wizard.is_none() && !self.skin_picker_open && !self.home_open {
            let (cl, cc) = cursor_line_col(&self.editor.text, self.editor.cursor, cap);
            let x = (area.x + 4 + cc as u16).min(area.x + area.width.saturating_sub(1));
            let y = area.y + 1 + cl.saturating_sub(scroll) as u16;
            f.set_cursor_position((x, y));
        }
    }

    fn render_slash_popup(&self, f: &mut Frame, composer_area: Rect, matches: &[(&str, &str)]) {
        let visible = matches.len().min(10);
        let h = (visible as u16) + 2;
        let w = 80.min(composer_area.width.saturating_sub(2));
        let y = composer_area.y.saturating_sub(h);
        let rect = Rect::new(composer_area.x + 1, y, w, h);
        f.render_widget(Clear, rect);

        let sel = self.slash_cursor.min(matches.len().saturating_sub(1));
        let start = sel.saturating_sub(visible.saturating_sub(1));
        let items: Vec<ListItem> = matches
            .iter()
            .enumerate()
            .skip(start)
            .take(visible)
            .map(|(i, (cmd, desc))| {
                let is_sel = i == sel;
                let style = if is_sel {
                    Style::default()
                        .fg(self.theme.accent_fg.color())
                        .bg(self.theme.accent.color())
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(self.theme.fg.color())
                        .bg(self.theme.surface.color())
                };
                ListItem::new(Line::from(Span::styled(format!(" {cmd:<12} {desc}"), style)))
            })
            .collect();

        let list = List::new(items)
            .style(Style::default().bg(self.theme.surface.color()))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(self.theme.accent.color()))
                    .title(" Slash Commands (↑/↓ · Tab complete · Enter run) "),
            );
        f.render_widget(list, rect);
    }

    fn render_at_file_popup(&self, f: &mut Frame, composer_area: Rect, matches: &[(String, usize)]) {
        let visible = matches.len().min(10);
        let h = (visible as u16) + 2;
        let w = 78.min(composer_area.width.saturating_sub(2));
        let y = composer_area.y.saturating_sub(h);
        let rect = Rect::new(composer_area.x + 1, y, w, h);
        f.render_widget(Clear, rect);

        let sel = self.at_file_cursor.min(matches.len().saturating_sub(1));
        let start = sel.saturating_sub(visible.saturating_sub(1));
        let path_w = (w as usize).saturating_sub(16).max(16);
        let items: Vec<ListItem> = matches
            .iter()
            .enumerate()
            .skip(start)
            .take(visible)
            .map(|(i, (path, tok))| {
                let is_sel = i == sel;
                let style = if is_sel {
                    Style::default()
                        .fg(self.theme.accent_fg.color())
                        .bg(self.theme.accent.color())
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(self.theme.fg.color())
                        .bg(self.theme.surface.color())
                };
                let tok_lbl = if *tok >= 1000 {
                    format!("~{:.1}K tok", *tok as f64 / 1000.0)
                } else {
                    format!("~{tok} tok")
                };
                let cut: String = path.chars().take(path_w).collect();
                ListItem::new(Line::from(Span::styled(
                    format!(" @{cut:<path_w$} {tok_lbl:>10}"),
                    style,
                )))
            })
            .collect();

        let list = List::new(items)
            .style(Style::default().bg(self.theme.surface.color()))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(self.theme.accent.color()))
                    .title(" @file Context Picker (↑/↓ · Tab/Enter attach · Esc dismiss) "),
            );
        f.render_widget(list, rect);
    }

    /// Home overlay (Ctrl+Left): recent conversations, ↑/↓ + Enter to resume in a new tab.
    fn render_home_modal(&self, f: &mut Frame, area: Rect) {
        let w = 76u16.min(area.width.saturating_sub(4));
        let rows = self.home_items.len().min(12) as u16;
        let h = (rows + 6).min(area.height.saturating_sub(4)).max(8);
        let x = area.x + (area.width.saturating_sub(w)) / 2;
        let y = area.y + (area.height.saturating_sub(h)) / 2;
        let panel = Rect::new(x, y, w, h);
        f.render_widget(Clear, panel);

        let mut lines: Vec<Line<'static>> = vec![
            Line::from(Span::styled(
                " Home — recent conversations ",
                Style::default().fg(self.theme.accent.color()).add_modifier(Modifier::BOLD),
            )),
            Line::raw(""),
        ];
        if self.home_items.is_empty() {
            lines.push(Line::styled(
                "  No conversations yet — sessions auto-save after every reply.",
                Style::default().fg(self.theme.muted.color()),
            ));
        }
        let visible = (h as usize).saturating_sub(5);
        for (i, s) in self.home_items.iter().take(visible).enumerate() {
            let preview = s
                .feed
                .iter()
                .rev()
                .find_map(|e| match e {
                    FeedEntry::User(u) => Some(u.replace('\n', " ")),
                    _ => None,
                })
                .unwrap_or_else(|| format!("{} messages ({})", s.history.len(), s.provider));
            let cut: String = preview.chars().take((w as usize).saturating_sub(36)).collect();
            let active = i == self.home_cursor;
            let style = if active {
                Style::default().fg(self.theme.accent_fg.color()).bg(self.theme.accent.color())
            } else {
                Style::default().fg(self.theme.fg.color())
            };
            lines.push(Line::from(vec![
                Span::styled(if active { " ▸ " } else { "   " }, style),
                Span::styled(format!("{:<18} ", s.tag), style.add_modifier(Modifier::BOLD)),
                Span::styled(cut, style),
                Span::styled(format!("  {}", format_age(s.saved_at_ms)), style),
            ]));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            " ↑/↓ select · Enter open in new tab · Esc/Ctrl+Left close",
            Style::default().fg(self.theme.muted.color()),
        ));
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.theme.border.color()))
            .style(Style::default().bg(self.theme.bg.color()));
        f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), panel);
    }

    fn render_skin_modal(&self, f: &mut Frame, area: Rect) {
        let w = 78.min(area.width.saturating_sub(4));
        let h = 18.min(area.height.saturating_sub(4));
        let rect = Rect::new(
            area.x + (area.width.saturating_sub(w)) / 2,
            area.y + (area.height.saturating_sub(h)) / 2,
            w,
            h,
        );
        f.render_widget(Clear, rect);

        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(self.theme.accent.color()))
            .style(Style::default().bg(self.theme.surface.color()))
            .title(format!(
                " Live Skins & Calm Mode (↑/↓ preview · Enter apply · p pin · c calm:{} · Esc cancel) ",
                if self.prefs.calm_mode { "ON" } else { "OFF" }
            ));
        let inner = outer.inner(rect);
        f.render_widget(outer, rect);

        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(34), Constraint::Min(24)])
            .split(inner);

        let items: Vec<ListItem> = self
            .skin_list
            .iter()
            .enumerate()
            .map(|(i, pal)| {
                let sel = i == self.skin_cursor;
                let row_bg = if sel {
                    pal.accent.color()
                } else {
                    self.theme.surface.color()
                };
                let row_fg = if sel {
                    pal.accent_fg.color()
                } else {
                    self.theme.fg.color()
                };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        if sel { "▸ " } else { "  " },
                        Style::default().fg(row_fg).bg(row_bg),
                    ),
                    Span::styled(
                        format!("{:<15}", pal.name),
                        Style::default()
                            .fg(row_fg)
                            .bg(row_bg)
                            .add_modifier(if sel { Modifier::BOLD } else { Modifier::empty() }),
                    ),
                    Span::styled(" ██", Style::default().fg(pal.accent.color())),
                    Span::styled("██", Style::default().fg(pal.secondary.color())),
                    Span::styled("██", Style::default().fg(pal.success.color())),
                    Span::styled("██", Style::default().fg(pal.warning.color())),
                ]))
            })
            .collect();
        f.render_widget(List::new(items), cols[0]);

        let mut preview = vec![
            Line::from(vec![
                Span::styled(
                    format!(" {} ", self.theme.name),
                    Style::default()
                        .fg(self.theme.accent_fg.color())
                        .bg(self.theme.accent.color())
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled("  live preview", Style::default().fg(self.theme.muted.color())),
            ]),
            Line::raw(""),
        ];
        preview.extend(render::render_diff_card(
            "theme.rs",
            "@@ -1,2 +1,2 @@\n- skin = \"plain\"\n+ skin = \"arh-noir\"",
            &self.theme,
        ));
        f.render_widget(Paragraph::new(preview), cols[1]);
    }
}

fn feed_entry_text(entry: &FeedEntry) -> String {
    match entry {
        FeedEntry::User(s) | FeedEntry::Assistant(s) | FeedEntry::Thinking(s) | FeedEntry::System(s) => {
            s.clone()
        }
        FeedEntry::Tool { label, .. } => label.clone(),
        FeedEntry::Diff { title, diff } => format!("{title} {diff}"),
    }
}

fn format_age(saved_at_ms: i64) -> String {
    let diff_s = ((arh::osar_core::now_ms() - saved_at_ms).max(0) / 1000) as u64;
    if diff_s < 60 {
        format!("{diff_s}s")
    } else if diff_s < 3600 {
        format!("{}m", diff_s / 60)
    } else if diff_s < 86400 {
        format!("{}h", diff_s / 3600)
    } else {
        format!("{}d", diff_s / 86400)
    }
}

/// Extract the last fenced code block from Markdown text for `/copy code`.
pub fn extract_last_code_block(md: &str) -> Option<String> {
    let mut blocks = Vec::new();
    let mut in_block = false;
    let mut cur = Vec::new();
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            if in_block {
                blocks.push(cur.join("\n"));
                cur.clear();
                in_block = false;
            } else {
                in_block = true;
            }
        } else if in_block {
            cur.push(line);
        }
    }
    blocks.pop()
}

/// Extract a JSON object or array even if wrapped in Markdown code fences.
pub fn extract_json_value(text: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(text.trim()) {
        return Some(v);
    }
    if let Some(block) = extract_last_code_block(text) {
        if let Ok(v) = serde_json::from_str::<Value>(block.trim()) {
            return Some(v);
        }
    }
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end > start {
        serde_json::from_str::<Value>(&text[start..=end]).ok()
    } else {
        None
    }
}

/// Index workspace files (relative path + approximate token count) for the `@file` fuzzy picker.
fn index_workspace_files(workdir: &std::path::Path, max_files: usize) -> Vec<(String, usize)> {
    const SKIP: &[&str] = &[
        ".git", ".arh", ".arh_outputs", "target", "node_modules", "dist", "build", ".venv", "__pycache__",
    ];
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, usize)>, max: usize) {
        if out.len() >= max {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if out.len() >= max {
                break;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() {
                if SKIP.contains(&name) {
                    continue;
                }
                walk(root, &p, out, max);
            } else if p.is_file() {
                if let Ok(rel) = p.strip_prefix(root) {
                    let bytes = std::fs::metadata(&p).map(|m| m.len() as usize).unwrap_or(0);
                    out.push((rel.to_string_lossy().replace('\\', "/"), (bytes / 4).max(1)));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(workdir, workdir, &mut out, max_files);
    out
}

/// Detect an active `@query` mention right before `cursor` (returns `(at_byte_idx, query)`).
pub fn active_at_token(text: &str, cursor: usize) -> Option<(usize, String)> {
    let prefix = &text[..cursor.min(text.len())];
    let last_ws = prefix
        .rfind(char::is_whitespace)
        .map(|i| i + 1)
        .unwrap_or(0);
    let token = &prefix[last_ws..];
    let query = token.strip_prefix('@')?;
    Some((last_ws, query.to_string()))
}

/// Fuzzy-match workspace files against `@query` (prefers substring matches, then subsequence).
pub fn fuzzy_match_files(files: &[(String, usize)], query: &str, limit: usize) -> Vec<(String, usize)> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return files.iter().take(limit).cloned().collect();
    }
    let mut scored: Vec<(usize, String, usize)> = Vec::new();
    for (path, tok) in files {
        let lower = path.to_lowercase();
        if let Some(pos) = lower.find(&q) {
            // Exact/substring match ranked highest (filename matches get priority)
            let bonus = if lower.rsplit('/').next().is_some_and(|f| f.starts_with(&q)) {
                0
            } else {
                10 + pos
            };
            scored.push((bonus, path.clone(), *tok));
        } else {
            // Ordered character subsequence match
            let mut qi = q.chars().peekable();
            for ch in lower.chars() {
                if qi.peek() == Some(&ch) {
                    qi.next();
                }
            }
            if qi.peek().is_none() {
                scored.push((1000 + path.len(), path.clone(), *tok));
            }
        }
    }
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, p, t)| (p, t))
        .collect()
}

/// Parse a `20-45` style 1-based inclusive line range.
fn parse_line_range(r: &str) -> Option<(usize, usize)> {
    let (a, b) = r.split_once('-')?;
    let a: usize = a.trim().parse().ok()?;
    let b: usize = b.trim().parse().ok()?;
    if a >= 1 && b >= a { Some((a, b)) } else { None }
}

fn expand_ref_path(base: &std::path::Path, p: &str) -> std::path::PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    let pb = std::path::PathBuf::from(p);
    if pb.is_absolute() { pb } else { base.join(pb) }
}

/// Named references (opencode-style): project `.arh/references.json`, then global
/// `<data>/arh/references.json`. Values: `{"alias": {"path": "...", "description": "..."}}`
/// or the string shorthand `{"alias": "../docs"}`.
fn load_references(workdir: &std::path::Path) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let global = dirs::data_local_dir().unwrap_or_default().join("arh").join("references.json");
    for p in [workdir.join(".arh").join("references.json"), global] {
        let Ok(raw) = std::fs::read_to_string(&p) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let Some(obj) = v.as_object() else { continue };
        for (alias, spec) in obj {
            let (path, desc) = if let Some(s) = spec.as_str() {
                (s.to_string(), String::new())
            } else {
                (spec["path"].as_str().unwrap_or("").to_string(), spec["description"].as_str().unwrap_or("").to_string())
            };
            if !alias.is_empty() && !path.is_empty() && !out.iter().any(|(a, _, _): &(String, String, String)| a == alias) {
                out.push((alias.clone(), path, desc));
            }
        }
    }
    out
}

/// Expand `@relative/path` mentions in a prompt into bounded `<file path="...">...</file>` context blocks.
pub fn expand_at_file_mentions(workdir: &std::path::Path, prompt: &str) -> String {
    let base = std::fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf());
    let refs = load_references(&base);
    let mut blocks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in prompt.split_whitespace() {
        let Some(candidate) = raw.strip_prefix('@') else {
            continue;
        };
        let clean = candidate.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | ')' | ']'));
        if clean.is_empty() || !seen.insert(clean.to_string()) {
            continue;
        }
        // @file#20-45 attaches only the requested line range (opencode-style).
        let (path_part, range) = match clean.split_once('#') {
            Some((p, r)) => (p, Some(r)),
            None => (clean, None),
        };
        let target = base.join(path_part);
        if let Ok(canon) = std::fs::canonicalize(&target) {
            if canon.starts_with(&base) && canon.is_file() {
                if let Ok(body) = std::fs::read_to_string(&canon) {
                    let cut: String = if let Some((a, b)) = range.and_then(parse_line_range) {
                        body.lines().enumerate()
                            .filter(|(i, _)| i + 1 >= a && i + 1 <= b)
                            .map(|(i, l)| format!("{:>4} | {l}", i + 1))
                            .collect::<Vec<_>>().join("\n").chars().take(12_000).collect()
                    } else {
                        body.chars().take(12_000).collect()
                    };
                    blocks.push(format!(
                        "<file path=\"{path_part}\"{}>\n{cut}\n</file>",
                        range.map(|r| format!(" lines=\"{r}\"")).unwrap_or_default()
                    ));
                }
                continue;
            }
        }
        // Named reference alias → non-recursive listing of the external directory.
        if let Some((_, rpath, desc)) = refs.iter().find(|(a, _, _)| a == clean) {
            let rp = expand_ref_path(&base, rpath);
            if rp.is_dir() {
                let mut entries: Vec<String> = std::fs::read_dir(&rp).into_iter().flatten().flatten()
                    .map(|e| {
                        let n = e.file_name().to_string_lossy().to_string();
                        if e.path().is_dir() { format!("{n}/") } else { n }
                    })
                    .collect();
                entries.sort();
                entries.truncate(200);
                blocks.push(format!(
                    "<reference alias=\"{clean}\" path=\"{}\"{}>\n{}\n</reference>",
                    rp.display(),
                    if desc.is_empty() { String::new() } else { format!(" description=\"{desc}\"") },
                    entries.join("\n")
                ));
            }
        }
    }
    if blocks.is_empty() {
        prompt.to_string()
    } else {
        format!("{prompt}\n\nAttached workspace files:\n{}", blocks.join("\n\n"))
    }
}

fn copy_to_clipboard(text: &str) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("clip");
        c.stdin(Stdio::piped());
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("pbcopy");
        c.stdin(Stdio::piped());
        c
    };
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xclip");
        c.args(["-selection", "clipboard"]).stdin(Stdio::piped());
        c
    };

    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())?;
    }
    let status = child.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("clipboard exited with {status}")))
    }
}

fn paste_from_clipboard() -> io::Result<String> {
    #[cfg(target_os = "windows")]
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Sta", "-Command", "Get-Clipboard"])
        .output()?;
    #[cfg(target_os = "macos")]
    let out = Command::new("pbpaste").output()?;
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let out = Command::new("xclip")
        .args(["-selection", "clipboard", "-o"])
        .output()?;

    if out.status.success() {
        let mut s = String::from_utf8_lossy(&out.stdout).to_string();
        while s.ends_with('\n') || s.ends_with('\r') {
            s.pop();
        }
        Ok(s)
    } else {
        Err(io::Error::other(format!(
            "clipboard read exited with {}",
            out.status
        )))
    }
}

/// Parse compact schedule durations like `30s`, `5m`, `2h`.
pub fn parse_duration_spec(spec: &str) -> Option<Duration> {
    let s = spec.trim().to_lowercase();
    if let Some(n) = s.strip_suffix('s').and_then(|v| v.parse::<u64>().ok()) {
        return (n > 0).then(|| Duration::from_secs(n));
    }
    if let Some(n) = s.strip_suffix('m').and_then(|v| v.parse::<u64>().ok()) {
        return (n > 0).then(|| Duration::from_secs(n.saturating_mul(60)));
    }
    if let Some(n) = s.strip_suffix('h').and_then(|v| v.parse::<u64>().ok()) {
        return (n > 0).then(|| Duration::from_secs(n.saturating_mul(3600)));
    }
    None
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = (idx + 1).min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

fn prev_word_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 {
        let p = prev_char_boundary(s, i);
        let ch = s[p..i].chars().next().unwrap_or(' ');
        if !ch.is_whitespace() {
            break;
        }
        i = p;
    }
    while i > 0 {
        let p = prev_char_boundary(s, i);
        let ch = s[p..i].chars().next().unwrap_or(' ');
        if ch.is_whitespace() {
            break;
        }
        i = p;
    }
    i
}

fn next_word_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i < s.len() {
        let n = next_char_boundary(s, i);
        let ch = s[i..n].chars().next().unwrap_or(' ');
        if !ch.is_whitespace() {
            break;
        }
        i = n;
    }
    while i < s.len() {
        let n = next_char_boundary(s, i);
        let ch = s[i..n].chars().next().unwrap_or(' ');
        if ch.is_whitespace() {
            break;
        }
        i = n;
    }
    i
}

/// Maximum visible composer input lines before the window scrolls with the cursor.
const MAX_INPUT_LINES: u16 = 6;

/// Chars per visual input line (4 columns reserved for the `▌ > ` / indent prefix).
fn input_cap(width: u16) -> usize {
    (width.saturating_sub(4) as usize).max(8)
}

/// Char-wrap composer text into visual lines of `cap` chars, honoring explicit newlines.
/// Each entry is (global char start, line text); always at least one line.
fn layout_input(text: &str, cap: usize) -> Vec<(usize, String)> {
    let mut lines: Vec<(usize, String)> = vec![(0, String::new())];
    let mut g = 0usize;
    for ch in text.chars() {
        if ch == '\n' {
            lines.push((g + 1, String::new()));
        } else {
            if lines.last().unwrap().1.chars().count() >= cap {
                lines.push((g, String::new()));
            }
            lines.last_mut().unwrap().1.push(ch);
        }
        g += 1;
    }
    lines
}

/// Char-wrap only (no explicit-newline handling needed for counting).
fn wrap_input(text: &str, cap: usize) -> Vec<String> {
    layout_input(text, cap).into_iter().map(|(_, s)| s).collect()
}

/// Visual (line, col) of a byte cursor index under the layout. A cursor at the end of a
/// completely full line wraps to the next visual line.
fn cursor_line_col(text: &str, cursor: usize, cap: usize) -> (usize, usize) {
    let before = text[..cursor.min(text.len())].chars().count();
    let lines = layout_input(text, cap);
    let mut li = 0;
    for (i, (start, _)) in lines.iter().enumerate() {
        if *start <= before {
            li = i;
        } else {
            break;
        }
    }
    let mut col = before - lines[li].0;
    if col >= cap {
        li += 1;
        col = 0;
    }
    (li, col)
}

struct TerminalGuard;
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture, crossterm::cursor::SetCursorStyle::DefaultUserShape);
    }
}

/// Launch the full-screen ARH terminal UI.
pub async fn run_tui(
    harness: Arc<Harness>,
    workdir: PathBuf,
    user: String,
    provider: Option<String>,
    model: Option<String>,
    mode: HarnessMode,
) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture, crossterm::cursor::SetCursorStyle::BlinkingBlock)?;
    let _guard = TerminalGuard;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = TuiApp::new(harness, workdir, user, provider, model, mode);

    let mut first_draw = true;
    loop {
        // Redraw only when something changed — idle frames cost zero (typing stays responsive).
        let mut dirty = app.drain_events();

        if event::poll(Duration::from_millis(50))? {
            match event::read()? {
                Event::Key(k) => {
                    if k.code == KeyCode::Enter && k.kind == KeyEventKind::Press {
                        app.sessions_cache = None;
                        for t in &mut app.tabs {
                            t.graph_cache = None;
                        }
                    }
                    app.handle_key(k);
                    dirty = true;
                }
                Event::Mouse(m) => {
                    app.handle_mouse(m);
                    dirty = true;
                }
                Event::Resize(..) => dirty = true,
                _ => {}
            }
        }

        if app.toast.is_some() || app.tabs.iter().any(|t| t.busy) {
            dirty = true;
        }
        app.tick = app.tick.wrapping_add(1);
        if dirty || first_draw {
            terminal.draw(|f| app.render(f))?;
            first_draw = false;
        }

        if app.should_quit {
            break;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_wraps_input_and_maps_cursor_to_visual_lines() {
        assert_eq!(wrap_input("", 10), vec![String::new()]);
        assert_eq!(wrap_input("abcdefghij", 10), vec!["abcdefghij"]);
        assert_eq!(wrap_input("abcdefghijk", 10), vec!["abcdefghij", "k"]);
        // Cursor at the end of a full line sits on the next visual line.
        assert_eq!(cursor_line_col("abcdefghij", 10, 10), (1, 0));
        assert_eq!(cursor_line_col("abcdefghijk", 11, 10), (1, 1));
        assert_eq!(cursor_line_col("abc", 2, 10), (0, 2));
        // Multibyte chars count as one column each.
        assert_eq!(wrap_input("héllo🚀wörld", 6), vec!["héllo🚀", "wörld"]);
        assert_eq!(cursor_line_col("héllo🚀wörld", "héllo🚀".len(), 6), (1, 0));
        assert!(input_cap(20) >= 8 && input_cap(0) >= 8);
        // Explicit newlines (Shift+Enter) force line breaks independent of width.
        let l = layout_input("ab\ncd", 10);
        assert_eq!(l, vec![(0, "ab".to_string()), (3, "cd".to_string())]);
        assert_eq!(cursor_line_col("ab\ncd", 3, 10), (1, 0));
        assert_eq!(cursor_line_col("ab\ncd", 5, 10), (1, 2));
        assert_eq!(parse_line_range("20-45"), Some((20, 45)));
        assert_eq!(parse_line_range("0-5"), None);
        assert_eq!(parse_line_range("9-2"), None);
        assert_eq!(parse_line_range("abc"), None);
    }

    #[test]
    fn utf8_cursor_boundaries_handle_multibyte_chars() {
        let s = "hi 🚀!";
        assert_eq!(next_char_boundary(s, 3), 7);
        assert_eq!(prev_char_boundary(s, 7), 3);
    }

    #[test]
    fn slash_command_catalog_covers_all_harnesses_and_usability_upgrades() {
        let names: Vec<&str> = SLASH_COMMANDS.iter().map(|(c, _)| *c).collect();
        for required in [
            "/help", "/goal", "/grill-me", "/boost", "/learn", "/schedule", "/teamwork",
            "/view", "/layout", "/skin", "/calm", "/tasks", "/prd", "/next",
            "/tab", "/copy", "/search", "/demo", "/init", "/compact", "/compress",
            "/context", "/cost", "/stats", "/plan", "/undo", "/redo", "/diff", "/review",
            "/btw", "/sessions", "/chat", "/export", "/provider", "/models", "/model",
            "/mode", "/sandbox", "/tools", "/mcp", "/agents", "/skills", "/probes", "/memory",
            "/bench", "/clear", "/quit",
        ] {
            assert!(names.contains(&required), "missing slash command {required}");
        }
    }

    #[test]
    fn input_buffer_supports_shift_select_word_select_cut_paste_undo_redo() {
        let mut ed = InputBuffer::default();
        ed.insert_str("hello musaid world");
        assert_eq!(ed.text, "hello musaid world");

        // Shift+Left selects 5 chars ("world")
        for _ in 0..5 {
            ed.move_left(true, false);
        }
        assert_eq!(ed.selected_text(), Some("world"));

        // Cut removes selection and returns it
        assert_eq!(ed.cut().as_deref(), Some("world"));
        assert_eq!(ed.text, "hello musaid ");

        // Paste replaces nothing at cursor
        ed.insert_str("ARH");
        assert_eq!(ed.text, "hello musaid ARH");

        // Undo restores pre-paste, second undo restores pre-cut
        assert!(ed.undo());
        assert_eq!(ed.text, "hello musaid ");
        assert!(ed.undo());
        assert_eq!(ed.text, "hello musaid world");

        // Redo re-applies cut
        assert!(ed.redo());
        assert_eq!(ed.text, "hello musaid ");

        // Ctrl+A selects all and typing replaces everything
        ed.select_all();
        assert_eq!(ed.selected_text(), Some("hello musaid "));
        ed.insert_char('!');
        assert_eq!(ed.text, "!");
    }

    #[test]
    fn screen_drag_selection_and_schedule_duration_parser_work() {
        let snap = ScreenSnapshot {
            rows: vec![
                "Agentic Recursive   ".into(),
                "Musaid AI Co-worker ".into(),
            ],
        };
        let sel = ScreenSelection {
            anchor: (8, 0),
            focus: (5, 1),
            dragging: false,
        };
        assert_eq!(snap.extract_selection(&sel), "Recursive\nMusaid");

        assert_eq!(parse_duration_spec("30s"), Some(Duration::from_secs(30)));
        assert_eq!(parse_duration_spec("5m"), Some(Duration::from_secs(300)));
        assert_eq!(parse_duration_spec("2h"), Some(Duration::from_secs(7200)));
        assert_eq!(parse_duration_spec("0s"), None);
    }

    #[test]
    fn workspace_view_parser_and_extractors_work() {
        assert_eq!(WorkspaceView::parse("live"), Some(WorkspaceView::Live));
        assert_eq!(WorkspaceView::parse("table"), Some(WorkspaceView::Table));
        assert_eq!(WorkspaceView::parse("board"), Some(WorkspaceView::Board));
        assert_eq!(WorkspaceView::parse("gallery"), Some(WorkspaceView::Gallery));
        assert_eq!(WorkspaceView::parse("unknown"), None);

        let sample = "Here is code:\n```rust\nfn main() {}\n```\nDone.";
        assert_eq!(extract_last_code_block(sample).as_deref(), Some("fn main() {}"));

        let wrapped = "Sure:\n```json\n{\"tasks\":[{\"id\":\"T1\",\"title\":\"Init\"}]}\n```";
        let v = extract_json_value(wrapped).expect("should parse fenced json");
        assert_eq!(v["tasks"][0]["id"], "T1");
    }

    #[test]
    fn session_tabs_keep_isolated_feeds_and_modes() {
        let mut t1 = SessionTab::new(
            1,
            "main".into(),
            "cli:claude-code".into(),
            "sonnet".into(),
            HarnessMode::FreeHand,
            PathBuf::from("."),
        );
        let t2 = SessionTab::new(
            2,
            "web".into(),
            "ollama".into(),
            "qwen".into(),
            HarnessMode::Structured,
            PathBuf::from("."),
        );
        t1.feed.push(FeedEntry::User("hello".into()));
        assert_eq!(t1.feed.len(), 1);
        assert!(t2.feed.is_empty());
        assert_eq!(t1.id, 1);
        assert_eq!(t2.id, 2);
    }

    #[test]
    fn at_file_fuzzy_picker_and_prompt_expansion_work() {
        assert_eq!(active_at_token("fix @src/ma", 11), Some((4, "src/ma".into())));
        assert_eq!(active_at_token("plain prompt", 12), None);

        let files = vec![
            ("crates/arh-cli/src/main.rs".into(), 650),
            ("crates/arh-cli/src/tui.rs".into(), 4200),
            ("README.md".into(), 120),
        ];
        let hits = fuzzy_match_files(&files, "tui", 5);
        assert_eq!(hits.first().map(|h| h.0.as_str()), Some("crates/arh-cli/src/tui.rs"));

        let dir = std::env::temp_dir().join(format!("arh_at_{}", arh::osar_core::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hello.rs"), "fn hi() {}\n").unwrap();
        let expanded = expand_at_file_mentions(&dir, "Review @hello.rs please");
        assert!(expanded.contains("<file path=\"hello.rs\">"));
        assert!(expanded.contains("fn hi() {}"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
