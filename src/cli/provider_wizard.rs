//! `/provider` connect flow and `/models` switcher for the ARH TUI.
//!
//! Modeled on opencode (`/connect` then `/models`), OpenClaw (`models auth login --provider <id> --method ...`)
//! and Hermes (`hermes model`: provider -> auth -> model):
//! 1. `/provider` lists every known provider (✓ = connected); type to filter.
//! 2. Enter shows only the sign-in methods that provider supports: a detected env var, API key,
//!    subscription login reused from the provider's official CLI, local server, or disconnect.
//! 3. API key -> masked input -> OS keychain (via `Gateway::add_provider`).
//! 4. `/models` lists models from *connected* providers only, fetched live per provider.

use crate::theme::ThemePalette;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};
use std::collections::HashSet;

/// A provider's official CLI whose existing subscription login ARH can reuse (OpenClaw `--method cli`).
pub struct CliTool {
    /// Catalog key that offers this method (a preset id, or the tool itself for CLI-only entries).
    pub offered_by: &'static str,
    pub tool: &'static str,
    pub name: &'static str,
    pub bin: &'static str,
    pub label: &'static str,
    pub login: &'static [&'static str],
    pub default_model: &'static str,
}

pub const CLI_TOOLS: &[CliTool] = &[
    CliTool { offered_by: "anthropic", tool: "claude-code", name: "Claude Code", bin: "claude", label: "Claude Pro/Max subscription (reuse Claude Code login)", login: &["claude", "auth", "login"], default_model: "sonnet" },
    CliTool { offered_by: "openai", tool: "codex", name: "Codex", bin: "codex", label: "ChatGPT Plus/Pro subscription (reuse Codex login)", login: &["codex", "login"], default_model: "default" },
    CliTool { offered_by: "gemini", tool: "gemini-cli", name: "Gemini CLI", bin: "gemini", label: "Google account (reuse Gemini CLI login)", login: &["gemini"], default_model: "default" },
    CliTool { offered_by: "kimi", tool: "kimi", name: "Kimi CLI", bin: "kimi", label: "Kimi subscription (reuse Kimi CLI login)", login: &["kimi"], default_model: "default" },
    CliTool { offered_by: "qwen-code", tool: "qwen-code", name: "Qwen Code", bin: "qwen", label: "Qwen OAuth (reuse Qwen Code login)", login: &["qwen"], default_model: "default" },
    CliTool { offered_by: "antigravity", tool: "antigravity", name: "Antigravity", bin: "agy", label: "Google Antigravity (reuse agy login)", login: &["agy"], default_model: "default" },
];

const POPULAR: &[&str] = &["anthropic", "openai", "gemini", "openrouter", "ollama", "ollama-cloud", "deepseek", "groq", "xai", "mistral"];
const CLI_ONLY: &[&str] = &["qwen-code", "antigravity"];

/// Human name for a catalog key / preset id.
pub fn label(key: &str) -> String {
    match key {
        "anthropic" => "Anthropic",
        "openai" => "OpenAI",
        "gemini" => "Google Gemini",
        "deepseek" => "DeepSeek",
        "groq" => "Groq",
        "openrouter" => "OpenRouter",
        "together" => "Together AI",
        "fireworks" => "Fireworks AI",
        "deepinfra" => "DeepInfra",
        "cerebras" => "Cerebras",
        "perplexity" => "Perplexity",
        "mistral" => "Mistral",
        "xai" => "xAI (Grok)",
        "cohere" => "Cohere",
        "huggingface" => "Hugging Face",
        "kimi" => "Moonshot Kimi",
        "zai" => "Z.ai (GLM)",
        "zai-coding" => "Z.ai Coding Plan",
        "nvidia" => "NVIDIA NIM",
        "bedrock-gateway" => "AWS Bedrock (gateway)",
        "ollama-cloud" => "Ollama Cloud",
        "ollama" => "Ollama (local)",
        "lmstudio" => "LM Studio",
        "llamacpp" => "llama.cpp server",
        "vllm" => "vLLM",
        "jan" => "Jan",
        "localai" => "LocalAI",
        "qwen-code" => "Qwen Code",
        "antigravity" => "Google Antigravity",
        other => return other.to_string(),
    }
    .to_string()
}

/// Label for a *connected* provider config (what `/models` groups by).
pub fn config_label(id: &str, preset: &str, cli_tool: &str) -> String {
    if id.starts_with("cli:") {
        let tool = if cli_tool.is_empty() { id.trim_start_matches("cli:") } else { cli_tool };
        let name = CLI_TOOLS.iter().find(|t| t.tool == tool).map(|t| t.name).unwrap_or(tool);
        return format!("{name} · subscription");
    }
    let base = if !preset.is_empty() && preset != "custom" { preset } else { id };
    if base != id { format!("{} ({id})", label(base)) } else { label(base) }
}

/// Where to create an API key, for the common providers.
pub fn key_url(key: &str) -> Option<&'static str> {
    Some(match key {
        "anthropic" => "https://console.anthropic.com/settings/keys",
        "openai" => "https://platform.openai.com/api-keys",
        "gemini" => "https://aistudio.google.com/apikey",
        "openrouter" => "https://openrouter.ai/keys",
        "groq" => "https://console.groq.com/keys",
        "deepseek" => "https://platform.deepseek.com/api_keys",
        "mistral" => "https://console.mistral.ai/api-keys",
        "xai" => "https://console.x.ai",
        "ollama-cloud" => "https://ollama.com/settings/keys",
        _ => return None,
    })
}

/// `sk-a••••••••wxyz` style mask so a pasted key is never shown in full.
pub fn mask(s: &str) -> String {
    let n = s.chars().count();
    if n <= 8 {
        return "•".repeat(n);
    }
    let head: String = s.chars().take(4).collect();
    let tail: String = s.chars().skip(n - 4).collect();
    format!("{head}{}{tail}", "•".repeat((n - 8).min(24)))
}

fn matches(hay: &str, filter: &str) -> bool {
    let hay = hay.to_lowercase();
    filter.split_whitespace().all(|t| hay.contains(&t.to_lowercase()))
}

/// Minimal view of a registered provider config, used to mark catalog entries as connected.
#[derive(Clone, Debug, Default)]
pub struct ConnInfo {
    pub id: String,
    pub preset: String,
    pub cli_tool: String,
    pub default_model: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderEntry {
    pub key: String,
    pub label: String,
    pub group: &'static str,
    pub needs_key: bool,
    /// Registered provider ids that serve this entry (e.g. `anthropic`, `cli:claude-code`).
    pub connected: Vec<String>,
}

/// Every connectable provider: popular first, then other cloud presets, local runtimes, CLI-only logins.
pub fn build_catalog(conn: &[ConnInfo]) -> Vec<ProviderEntry> {
    let mut keys: Vec<(&'static str, &'static str, bool)> = vec![];
    for p in POPULAR {
        if let Some(ps) = arh::osar_llm::PRESETS.iter().find(|x| x.0 == *p) {
            keys.push((ps.0, "popular", ps.3));
        }
    }
    for ps in arh::osar_llm::PRESETS {
        if !POPULAR.contains(&ps.0) {
            keys.push((ps.0, if ps.3 { "cloud" } else { "local" }, ps.3));
        }
    }
    for c in CLI_ONLY {
        keys.push((c, "subscription", false));
    }
    keys.into_iter()
        .map(|(k, group, needs_key)| {
            let cli = CLI_TOOLS.iter().find(|t| t.offered_by == k);
            let connected = conn
                .iter()
                .filter(|c| {
                    let is_cli = c.id.starts_with("cli:");
                    (!is_cli && (c.id == k || c.preset == k))
                        || cli.is_some_and(|t| is_cli && (c.cli_tool == t.tool || c.id == format!("cli:{}", t.tool)))
                })
                .map(|c| c.id.clone())
                .collect();
            ProviderEntry { key: k.to_string(), label: label(k), group, needs_key, connected }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum AuthMethod {
    /// Key already in the environment (e.g. `OPENAI_API_KEY`): connect with zero typing.
    EnvKey(&'static str),
    ApiKey,
    /// Index into [`CLI_TOOLS`].
    Cli(usize),
    Local,
    Disconnect,
}

/// The sign-in methods this provider actually supports, most convenient first.
pub fn methods_for(e: &ProviderEntry, env_set: &dyn Fn(&str) -> bool) -> Vec<AuthMethod> {
    let mut m = vec![];
    let cli = CLI_TOOLS.iter().position(|t| t.offered_by == e.key);
    if CLI_ONLY.contains(&e.key.as_str()) {
        if let Some(i) = cli {
            m.push(AuthMethod::Cli(i));
        }
    } else if e.needs_key {
        if let Some(v) = arh::osar_llm::secrets::std_env_var(&e.key).filter(|v| env_set(v)) {
            m.push(AuthMethod::EnvKey(v));
        }
        m.push(AuthMethod::ApiKey);
        if let Some(i) = cli {
            m.push(AuthMethod::Cli(i));
        }
    } else {
        m.push(AuthMethod::Local);
    }
    if e.connected.iter().any(|id| !id.starts_with("cli:")) {
        m.push(AuthMethod::Disconnect);
    }
    m
}

pub fn method_label(m: &AuthMethod, installed: &dyn Fn(&str) -> bool) -> String {
    match m {
        AuthMethod::EnvKey(v) => format!("Use ${v} (found in your environment)"),
        AuthMethod::ApiKey => "API key (paste once, stored in the OS keychain)".into(),
        AuthMethod::Cli(i) => {
            let t = &CLI_TOOLS[*i];
            if installed(t.bin) {
                t.label.to_string()
            } else {
                format!("{} (`{}` not installed)", t.label, t.bin)
            }
        }
        AuthMethod::Local => "Local server, no key (default port)".into(),
        AuthMethod::Disconnect => "Disconnect (remove saved key & config)".into(),
    }
}

#[derive(Clone, Debug)]
pub struct ProviderModels {
    pub id: String,
    pub label: String,
    pub models: Vec<String>,
    pub loading: bool,
    pub error: Option<String>,
}

pub enum Step {
    Providers { cursor: usize },
    Methods { entry: ProviderEntry, methods: Vec<AuthMethod>, cursor: usize },
    KeyInput { entry: ProviderEntry, input: String },
    Models { cursor: usize },
}

#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    Close,
    ChooseProvider(ProviderEntry),
    PickMethod(ProviderEntry, AuthMethod),
    BackToMethods(ProviderEntry),
    SubmitKey(ProviderEntry, String),
    SelectModel(String, String),
    LaunchLogin(usize),
    OpenConnect,
}

pub struct Wizard {
    pub step: Step,
    pub filter: String,
    pub catalog: Vec<ProviderEntry>,
    pub board: Vec<ProviderModels>,
    /// `/models` restricted to one provider (right after connecting it); Tab clears it.
    pub scope: Option<String>,
    /// (text, is_error)
    pub message: Option<(String, bool)>,
    /// CLI tool whose login window Ctrl+L opens (after a subscription connect).
    pub login_hint: Option<usize>,
}

impl Wizard {
    pub fn providers(catalog: Vec<ProviderEntry>) -> Self {
        Wizard { step: Step::Providers { cursor: 0 }, filter: String::new(), catalog, board: vec![], scope: None, message: None, login_hint: None }
    }

    /// `/models` board: one group per connected provider, seeded with its default model until the live list lands.
    pub fn models(catalog: Vec<ProviderEntry>, conn: &[ConnInfo], scope: Option<String>) -> Self {
        let board = conn
            .iter()
            .map(|c| ProviderModels {
                id: c.id.clone(),
                label: config_label(&c.id, &c.preset, &c.cli_tool),
                models: if c.default_model.is_empty() { vec![] } else { vec![c.default_model.clone()] },
                loading: true,
                error: None,
            })
            .collect();
        Wizard { step: Step::Models { cursor: 0 }, filter: String::new(), catalog, board, scope, message: None, login_hint: None }
    }

    pub fn is_models(&self) -> bool {
        matches!(self.step, Step::Models { .. })
    }

    pub fn filtered_providers(&self) -> Vec<&ProviderEntry> {
        self.catalog
            .iter()
            .filter(|e| matches(&format!("{} {} {}", e.label, e.key, e.group), &self.filter))
            .collect()
    }

    /// Resolve `/provider <q>`: exact key, `cli:<tool>`, or case-insensitive label/prefix.
    pub fn find_provider(&self, q: &str) -> Option<ProviderEntry> {
        let q = q.trim().to_lowercase();
        let q = q.strip_prefix("cli:").map(|t| {
            CLI_TOOLS.iter().find(|c| c.tool == t).map(|c| c.offered_by.to_string()).unwrap_or_else(|| t.to_string())
        }).unwrap_or(q);
        self.catalog.iter().find(|e| e.key == q || e.label.to_lowercase() == q).cloned()
            .or_else(|| self.catalog.iter().find(|e| e.key.starts_with(&q) || e.label.to_lowercase().starts_with(&q)).cloned())
    }

    fn visible_board(&self) -> impl Iterator<Item = &ProviderModels> {
        self.board.iter().filter(move |b| self.scope.as_ref().is_none_or(|s| s == &b.id))
    }

    /// Selectable (provider_id, model_id) rows in display order, honouring scope + search.
    pub fn selectable_models(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        for b in self.visible_board() {
            for m in &b.models {
                if matches(&format!("{} {} {}", b.label, b.id, m), &self.filter) {
                    out.push((b.id.clone(), m.clone()));
                }
            }
        }
        out
    }

    fn cursor(&self) -> usize {
        match &self.step {
            Step::Providers { cursor } | Step::Methods { cursor, .. } | Step::Models { cursor } => *cursor,
            Step::KeyInput { .. } => 0,
        }
    }

    fn cursor_mut(&mut self) -> Option<&mut usize> {
        match &mut self.step {
            Step::Providers { cursor } | Step::Methods { cursor, .. } | Step::Models { cursor } => Some(cursor),
            Step::KeyInput { .. } => None,
        }
    }

    fn list_len(&self) -> usize {
        match &self.step {
            Step::Providers { .. } => self.filtered_providers().len(),
            Step::Methods { methods, .. } => methods.len(),
            Step::KeyInput { .. } => 0,
            Step::Models { .. } => self.selectable_models().len(),
        }
    }

    fn move_cursor(&mut self, delta: isize) {
        let len = self.list_len();
        if let Some(c) = self.cursor_mut() {
            *c = if len == 0 { 0 } else { (*c as isize + delta).clamp(0, len as isize - 1) as usize };
        }
    }

    fn selected_model(&self) -> Option<(String, String)> {
        if !self.is_models() {
            return None;
        }
        self.selectable_models().get(self.cursor()).cloned()
    }

    /// Put the cursor on (provider, model), else on the provider's first model, else keep it in range.
    pub fn focus_model(&mut self, provider: &str, model: &str) {
        let rows = self.selectable_models();
        let pos = rows.iter().position(|(p, m)| p == provider && m == model).or_else(|| rows.iter().position(|(p, _)| p == provider));
        let len = rows.len();
        if let Some(c) = self.cursor_mut() {
            *c = pos.unwrap_or((*c).min(len.saturating_sub(1)));
        }
    }

    /// Show a previously fetched list straight away while the live list is still loading.
    pub fn seed_models(&mut self, provider: &str, list: Vec<String>) {
        let sel = self.selected_model();
        if let Some(b) = self.board.iter_mut().find(|b| b.id == provider && b.loading) {
            let mut seen = HashSet::new();
            let cached: Vec<String> = list.into_iter().filter(|m| !m.trim().is_empty() && seen.insert(m.clone())).collect();
            if !cached.is_empty() {
                b.models = cached;
            }
        }
        if let Some((p, m)) = sel {
            self.focus_model(&p, &m);
        }
    }

    /// Live model list for one provider arrived (or failed). Keeps the highlighted row stable.
    pub fn set_models(&mut self, provider: &str, result: Result<Vec<String>, String>) {
        let sel = self.selected_model();
        if let Some(b) = self.board.iter_mut().find(|b| b.id == provider) {
            b.loading = false;
            match result {
                Ok(list) => {
                    let mut seen = HashSet::new();
                    let fresh: Vec<String> = list.into_iter().filter(|m| !m.trim().is_empty() && seen.insert(m.clone())).collect();
                    if !fresh.is_empty() {
                        b.models = fresh;
                    }
                    b.error = None;
                }
                Err(e) => b.error = Some(e.lines().next().unwrap_or("").chars().take(90).collect()),
            }
        }
        match sel {
            Some((p, m)) => self.focus_model(&p, &m),
            None => self.move_cursor(0),
        }
    }

    /// Ctrl+V into whichever text field is active (API key or search).
    pub fn paste(&mut self, s: &str) {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        let key_input = matches!(self.step, Step::KeyInput { .. });
        self.text_mut().push_str(if key_input { clean.trim() } else { clean.as_str() });
        self.after_text_change();
    }

    fn text_mut(&mut self) -> &mut String {
        match &mut self.step {
            Step::KeyInput { input, .. } => input,
            _ => &mut self.filter,
        }
    }

    fn after_text_change(&mut self) {
        match self.step {
            Step::KeyInput { .. } => self.message = None,
            Step::Providers { ref mut cursor } => *cursor = 0,
            Step::Models { ref mut cursor } => *cursor = 0,
            Step::Methods { .. } => {}
        }
    }

    fn back(&mut self) -> Action {
        if let Step::KeyInput { entry, .. } = &self.step {
            return Action::BackToMethods(entry.clone());
        }
        if matches!(self.step, Step::Methods { .. }) {
            self.step = Step::Providers { cursor: 0 };
            self.message = None;
            return Action::None;
        }
        Action::Close
    }

    fn enter(&self) -> Action {
        match &self.step {
            Step::Providers { cursor } => self.filtered_providers().get(*cursor).map(|e| Action::ChooseProvider((*e).clone())).unwrap_or(Action::None),
            Step::Methods { entry, methods, cursor } => methods.get(*cursor).map(|m| Action::PickMethod(entry.clone(), m.clone())).unwrap_or(Action::None),
            Step::KeyInput { entry, input } => Action::SubmitKey(entry.clone(), input.trim().to_string()),
            Step::Models { cursor } => self.selectable_models().get(*cursor).map(|(p, m)| Action::SelectModel(p.clone(), m.clone())).unwrap_or(Action::None),
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => self.back(),
            KeyCode::Enter => self.enter(),
            KeyCode::Up => { self.move_cursor(-1); Action::None }
            KeyCode::Down => { self.move_cursor(1); Action::None }
            KeyCode::PageUp => { self.move_cursor(-10); Action::None }
            KeyCode::PageDown => { self.move_cursor(10); Action::None }
            KeyCode::Tab if self.is_models() => {
                // Read the highlighted row before the list changes shape.
                let sel = self.selected_model();
                if self.scope.take().is_none() {
                    // Tab with no scope: narrow to the highlighted row's provider.
                    self.scope = sel.as_ref().map(|(p, _)| p.clone());
                }
                match sel {
                    Some((p, m)) => self.focus_model(&p, &m),
                    None => self.move_cursor(0),
                }
                Action::None
            }
            KeyCode::Backspace => { self.text_mut().pop(); self.after_text_change(); Action::None }
            KeyCode::Char('a') | KeyCode::Char('A') if ctrl && self.is_models() => Action::OpenConnect,
            KeyCode::Char('l') | KeyCode::Char('L') if ctrl && self.is_models() => self.login_hint.map(Action::LaunchLogin).unwrap_or(Action::None),
            KeyCode::Char(c) if !ctrl => {
                if let Step::Methods { methods, cursor, .. } = &mut self.step {
                    if let Some(d) = c.to_digit(10).filter(|d| *d >= 1 && (*d as usize) <= methods.len()) {
                        *cursor = d as usize - 1;
                        return self.enter();
                    }
                    return Action::None;
                }
                self.text_mut().push(c);
                self.after_text_change();
                Action::None
            }
            _ => Action::None,
        }
    }

    /// Centered modal. `current` = active (provider, model) for the ● marker; `installed` checks a CLI binary on PATH.
    pub fn render(&self, f: &mut Frame, area: Rect, theme: &ThemePalette, current: (&str, &str), installed: &dyn Fn(&str) -> bool) {
        let w = 88.min(area.width.saturating_sub(4)).max(area.width.min(30));
        let h = 26.min(area.height.saturating_sub(2)).max(area.height.min(10));
        let rect = Rect::new(area.x + area.width.saturating_sub(w) / 2, area.y + area.height.saturating_sub(h) / 2, w, h);
        f.render_widget(Clear, rect);

        let (accent, fg, muted, surface) = (theme.accent.color(), theme.fg.color(), theme.muted.color(), theme.surface.color());
        let sel_style = Style::default().fg(theme.accent_fg.color()).bg(accent).add_modifier(Modifier::BOLD);
        let norm = Style::default().fg(fg).bg(surface);
        let dim = Style::default().fg(muted).bg(surface);

        let title = match &self.step {
            Step::Providers { .. } => " Connect a provider ".to_string(),
            Step::Methods { entry, .. } => format!(" {}: choose how to sign in ", entry.label),
            Step::KeyInput { entry, .. } => format!(" {}: API key ", entry.label),
            Step::Models { .. } => match self.scope.as_ref().and_then(|s| self.board.iter().find(|b| &b.id == s)) {
                Some(b) => format!(" Select model: {} ", b.label),
                None => " Select model (connected providers) ".to_string(),
            },
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(accent))
            .style(Style::default().bg(surface).fg(fg))
            .title(Span::styled(title, Style::default().fg(accent).add_modifier(Modifier::BOLD)));
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(2), Constraint::Min(1), Constraint::Length(2)])
            .split(inner);

        let search = |hint: String| {
            Paragraph::new(vec![
                Line::from(vec![Span::styled(" Search: ", dim), Span::styled(format!("{}▏", self.filter), Style::default().fg(fg).bg(surface).add_modifier(Modifier::BOLD))]),
                Line::from(Span::styled(format!(" {hint}"), dim)),
            ])
        };

        let mut state = ListState::default();
        let hints: String = match &self.step {
            Step::Providers { cursor } => {
                let list = self.filtered_providers();
                let n_conn = self.catalog.iter().filter(|e| !e.connected.is_empty()).count();
                f.render_widget(search(format!("{} providers · {} connected (✓)", list.len(), n_conn)), rows[0]);
                let items: Vec<ListItem> = list
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        let mark = if e.connected.is_empty() { " " } else { "✓" };
                        let status = if e.connected.is_empty() { e.group.to_string() } else { format!("connected: {}", e.connected.join(", ")) };
                        let st = if i == *cursor { sel_style } else if e.connected.is_empty() { norm } else { Style::default().fg(theme.success.color()).bg(surface) };
                        ListItem::new(Line::from(Span::styled(format!(" {mark} {:<26} {status}", e.label), st)))
                    })
                    .collect();
                state.select(if list.is_empty() { None } else { Some(*cursor) });
                f.render_stateful_widget(List::new(items).style(norm), rows[1], &mut state);
                "↑/↓ move · Enter choose · type to search · Esc close".into()
            }
            Step::Methods { entry, methods, cursor } => {
                let sub = if entry.connected.is_empty() { "not connected yet".to_string() } else { format!("connected: {}", entry.connected.join(", ")) };
                f.render_widget(Paragraph::new(vec![
                    Line::from(Span::styled(format!(" How do you want to connect {}?", entry.label), norm.add_modifier(Modifier::BOLD))),
                    Line::from(Span::styled(format!(" {sub}"), dim)),
                ]), rows[0]);
                let items: Vec<ListItem> = methods
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let st = if i == *cursor { sel_style } else if *m == AuthMethod::Disconnect { Style::default().fg(theme.error.color()).bg(surface) } else { norm };
                        ListItem::new(Line::from(Span::styled(format!(" {}. {}", i + 1, method_label(m, installed)), st)))
                    })
                    .collect();
                state.select(Some(*cursor));
                f.render_stateful_widget(List::new(items).style(norm), rows[1], &mut state);
                "↑/↓ or 1-9 · Enter · Esc back".into()
            }
            Step::KeyInput { entry, input } => {
                f.render_widget(Paragraph::new(vec![
                    Line::from(Span::styled(format!(" Paste your {} API key.", entry.label), norm.add_modifier(Modifier::BOLD))),
                    Line::from(Span::styled(" Stored in the OS keychain; never written to config, logs or spans.", dim)),
                ]), rows[0]);
                let mut body = vec![
                    Line::from(""),
                    Line::from(vec![Span::styled(" › ", Style::default().fg(accent).bg(surface)), Span::styled(format!("{}▏", mask(input)), norm.add_modifier(Modifier::BOLD))]),
                    Line::from(""),
                ];
                if let Some(url) = key_url(&entry.key) {
                    body.push(Line::from(Span::styled(format!(" Get a key: {url}"), dim)));
                }
                if let Some(v) = arh::osar_llm::secrets::std_env_var(&entry.key) {
                    body.push(Line::from(Span::styled(format!(" Tip: setting ${v} lets ARH pick it up without pasting."), dim)));
                }
                f.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }).style(norm), rows[1]);
                "Ctrl+V paste · Enter save & list models · Esc back".into()
            }
            Step::Models { cursor } => {
                let sel = self.selectable_models();
                let loading = self.visible_board().filter(|b| b.loading).count();
                let groups = self.visible_board().count();
                let info = if loading > 0 { format!("{} models · {groups} provider(s) · fetching {loading}…", sel.len()) } else { format!("{} models · {groups} provider(s)", sel.len()) };
                f.render_widget(search(info), rows[0]);
                let mut items: Vec<ListItem> = vec![];
                let mut sel_row = None;
                let mut idx = 0usize;
                for b in self.visible_board() {
                    let shown: Vec<&String> = b.models.iter().filter(|m| matches(&format!("{} {} {}", b.label, b.id, m), &self.filter)).collect();
                    let status = if b.loading { "fetching…".to_string() } else if let Some(e) = &b.error { format!("⚠ {e}") } else { format!("{} models", b.models.len()) };
                    if shown.is_empty() && !self.filter.is_empty() && b.error.is_none() {
                        continue;
                    }
                    let hs = if b.error.is_some() { Style::default().fg(theme.warning.color()).bg(surface) } else { dim };
                    items.push(ListItem::new(Line::from(Span::styled(format!(" ── {}  {status}", b.label), hs.add_modifier(Modifier::BOLD)))));
                    for m in shown {
                        let is_cur = current.0 == b.id && current.1 == m;
                        let st = if idx == *cursor { sel_style } else { norm };
                        if idx == *cursor { sel_row = Some(items.len()); }
                        items.push(ListItem::new(Line::from(Span::styled(format!("   {} {m}", if is_cur { "●" } else { " " }), st))));
                        idx += 1;
                    }
                }
                state.select(sel_row);
                f.render_stateful_widget(List::new(items).style(norm), rows[1], &mut state);
                // Must fit the default 88-col modal: the sign-in key matters most right after connecting.
                match self.login_hint {
                    Some(i) => format!("Enter use · Tab one/all · Ctrl+L sign in ({}) · Ctrl+A connect · Esc", CLI_TOOLS[i].login.join(" ")),
                    None => "↑/↓ · Enter use · Tab one/all providers · Ctrl+A connect provider · Esc close".into(),
                }
            }
        };

        let mut foot = vec![];
        if let Some((msg, err)) = &self.message {
            let c = if *err { theme.error.color() } else { theme.success.color() };
            foot.push(Line::from(Span::styled(format!(" {msg}"), Style::default().fg(c).bg(surface))));
        } else {
            foot.push(Line::from(""));
        }
        foot.push(Line::from(Span::styled(format!(" {hints}"), dim)));
        f.render_widget(Paragraph::new(foot).style(norm), rows[2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    fn conn(id: &str, preset: &str, tool: &str, model: &str) -> ConnInfo {
        ConnInfo { id: id.into(), preset: preset.into(), cli_tool: tool.into(), default_model: model.into() }
    }
    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent { code: c, modifiers: KeyModifiers::NONE, kind: KeyEventKind::Press, state: crossterm::event::KeyEventState::NONE }
    }

    #[test]
    fn catalog_lists_popular_first_and_marks_connected() {
        let cat = build_catalog(&[conn("cli:claude-code", "cli", "claude-code", "sonnet"), conn("ollama", "ollama", "", "qwen")]);
        assert_eq!(cat[0].key, "anthropic");
        assert_eq!(cat[0].connected, vec!["cli:claude-code".to_string()]);
        assert!(cat.iter().find(|e| e.key == "ollama").unwrap().connected.contains(&"ollama".to_string()));
        assert!(cat.iter().any(|e| e.key == "qwen-code" && e.group == "subscription"));
        assert!(cat.iter().find(|e| e.key == "openai").unwrap().connected.is_empty());
    }

    #[test]
    fn methods_vary_by_provider() {
        let cat = build_catalog(&[conn("cli:claude-code", "cli", "claude-code", "sonnet")]);
        let get = |k: &str| cat.iter().find(|e| e.key == k).unwrap().clone();
        let none = |_: &str| false;
        let anth = methods_for(&get("anthropic"), &none);
        assert_eq!(anth[0], AuthMethod::ApiKey);
        assert!(matches!(anth[1], AuthMethod::Cli(_)));
        // only a CLI connection: nothing saved to disconnect
        assert!(!anth.contains(&AuthMethod::Disconnect));
        assert_eq!(methods_for(&get("ollama"), &none), vec![AuthMethod::Local]);
        assert_eq!(methods_for(&get("groq"), &none), vec![AuthMethod::ApiKey]);
        let env = |v: &str| v == "GROQ_API_KEY";
        assert_eq!(methods_for(&get("groq"), &env)[0], AuthMethod::EnvKey("GROQ_API_KEY"));
        assert!(matches!(methods_for(&get("qwen-code"), &none)[..], [AuthMethod::Cli(_)]));
    }

    #[test]
    fn disconnect_offered_for_saved_provider() {
        let cat = build_catalog(&[conn("openai", "openai", "", "gpt-5")]);
        let e = cat.iter().find(|e| e.key == "openai").unwrap();
        assert_eq!(methods_for(e, &|_| false).last(), Some(&AuthMethod::Disconnect));
    }

    #[test]
    fn find_provider_by_key_label_or_cli_id() {
        let w = Wizard::providers(build_catalog(&[]));
        assert_eq!(w.find_provider("groq").unwrap().key, "groq");
        assert_eq!(w.find_provider("OpenRouter").unwrap().key, "openrouter");
        assert_eq!(w.find_provider("cli:codex").unwrap().key, "openai");
        assert_eq!(w.find_provider("lm").unwrap().key, "lmstudio");
    }

    #[test]
    fn provider_search_and_enter() {
        let mut w = Wizard::providers(build_catalog(&[]));
        for c in "deep".chars() { w.on_key(key(KeyCode::Char(c))); }
        assert!(w.filtered_providers().iter().all(|e| e.label.to_lowercase().contains("deep")));
        match w.on_key(key(KeyCode::Enter)) { Action::ChooseProvider(e) => assert_eq!(e.key, "deepseek"), a => panic!("{a:?}") }
    }

    #[test]
    fn models_only_from_connected_and_selection_survives_refresh() {
        let c = [conn("ollama", "ollama", "", "qwen3:8b"), conn("openai", "openai", "", "gpt-5")];
        let mut w = Wizard::models(build_catalog(&c), &c, None);
        assert_eq!(w.selectable_models(), vec![("ollama".into(), "qwen3:8b".into()), ("openai".into(), "gpt-5".into())]);
        w.focus_model("openai", "gpt-5");
        w.set_models("ollama", Ok(vec!["a".into(), "b".into(), "a".into(), "qwen3:8b".into()]));
        assert_eq!(w.selectable_models().len(), 4); // deduped a,b,qwen3:8b + gpt-5
        assert_eq!(w.on_key(key(KeyCode::Enter)), Action::SelectModel("openai".into(), "gpt-5".into()));
        w.set_models("openai", Err("HTTP 401 invalid key\nmore".into()));
        assert_eq!(w.board[1].error.as_deref(), Some("HTTP 401 invalid key"));
        assert_eq!(w.board[1].models, vec!["gpt-5".to_string()]); // keeps the default so it stays selectable
    }

    #[test]
    fn tab_scopes_to_highlighted_provider() {
        let c = [conn("ollama", "ollama", "", "m1"), conn("groq", "groq", "", "m2")];
        let mut w = Wizard::models(build_catalog(&c), &c, None);
        w.on_key(key(KeyCode::Down));
        w.on_key(key(KeyCode::Tab));
        assert_eq!(w.scope.as_deref(), Some("groq"));
        assert_eq!(w.selectable_models(), vec![("groq".into(), "m2".into())]);
        w.on_key(key(KeyCode::Tab));
        assert_eq!(w.scope, None);
        assert_eq!(w.on_key(key(KeyCode::Enter)), Action::SelectModel("groq".into(), "m2".into()));
    }

    #[test]
    fn key_input_masks_and_submits_trimmed() {
        let cat = build_catalog(&[]);
        let e = cat.iter().find(|e| e.key == "groq").unwrap().clone();
        let mut w = Wizard::providers(cat.clone());
        w.step = Step::KeyInput { entry: e.clone(), input: String::new() };
        w.paste("  gsk_1234567890abcdef \n");
        assert_eq!(mask("gsk_1234567890abcdef"), format!("gsk_{}cdef", "•".repeat(12)));
        assert_eq!(w.on_key(key(KeyCode::Enter)), Action::SubmitKey(e.clone(), "gsk_1234567890abcdef".into()));
        assert_eq!(w.on_key(key(KeyCode::Esc)), Action::BackToMethods(e));
    }

    /// Render `w` on a `width`x`height` test terminal and return the screen text.
    fn screen(w: &Wizard, width: u16, height: u16, current: (&str, &str)) -> String {
        let theme = crate::theme::builtin_themes().into_iter().next().expect("a builtin theme");
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        term.draw(|f| w.render(f, f.area(), &theme, current, &|bin| bin == "claude")).unwrap();
        let buf = term.backend().buffer().clone();
        (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn all_steps() -> Vec<(&'static str, Wizard)> {
        let c = [conn("ollama", "ollama", "", "qwen3:8b"), conn("cli:claude-code", "cli", "claude-code", "sonnet")];
        let cat = build_catalog(&c);
        let anth = cat.iter().find(|e| e.key == "anthropic").unwrap().clone();
        let mut methods = Wizard::providers(cat.clone());
        methods.step = Step::Methods { methods: methods_for(&anth, &|_| false), entry: anth.clone(), cursor: 1 };
        let mut key = Wizard::providers(cat.clone());
        key.step = Step::KeyInput { entry: anth, input: "sk-ant-api03-SECRETSECRETSECRET-tail".into() };
        key.message = Some(("That doesn't look like a complete API key.".into(), true));
        let mut models = Wizard::models(cat.clone(), &c, None);
        models.set_models("ollama", Ok(vec!["qwen3:8b".into(), "llama3.2".into()]));
        models.set_models("cli:claude-code", Err("HTTP 401 unauthorized".into()));
        models.login_hint = Some(0);
        vec![("providers", Wizard::providers(cat)), ("methods", methods), ("key", key), ("models", models)]
    }

    #[test]
    fn every_step_renders_at_any_terminal_size_without_panicking() {
        for (name, w) in all_steps() {
            for (cw, ch) in [(120, 40), (80, 24), (40, 12), (20, 6), (8, 3), (1, 1)] {
                let _ = screen(&w, cw, ch, ("ollama", "qwen3:8b"));
                let _ = name;
            }
        }
    }

    #[test]
    fn screens_show_the_right_content() {
        let steps = all_steps();
        let get = |n: &str| &steps.iter().find(|(k, _)| *k == n).unwrap().1;

        let s = screen(get("providers"), 100, 30, ("", ""));
        assert!(s.contains("Connect a provider") && s.contains("Anthropic") && s.contains("OpenAI"), "{s}");
        assert!(s.contains("✓ Anthropic") && s.contains("connected: cli:claude-code"), "{s}");

        let s = screen(get("methods"), 100, 30, ("", ""));
        assert!(s.contains("1. API key") && s.contains("2. Claude Pro/Max subscription"), "{s}");

        let s = screen(get("key"), 100, 30, ("", ""));
        assert!(!s.contains("SECRETSECRET"), "API key must never render in full:\n{s}");
        assert!(s.contains("sk-a") && s.contains("tail") && s.contains("console.anthropic.com"), "{s}");
        assert!(s.contains("ANTHROPIC_API_KEY") && s.contains("complete API key"), "{s}");

        let s = screen(get("models"), 100, 30, ("ollama", "qwen3:8b"));
        assert!(s.contains("Ollama (local)") && s.contains("llama3.2"), "{s}");
        assert!(s.contains("● qwen3:8b"), "current model marker missing:\n{s}");
        assert!(s.contains("HTTP 401") && s.contains("sonnet"), "failed provider keeps its default model:\n{s}");
        assert!(s.contains("Ctrl+L sign in (claude auth login)"), "{s}");
    }

    #[test]
    fn config_labels() {
        assert_eq!(config_label("cli:claude-code", "cli", "claude-code"), "Claude Code · subscription");
        assert_eq!(config_label("groq-work", "groq", ""), "Groq (groq-work)");
        assert_eq!(config_label("ollama", "ollama", ""), "Ollama (local)");
    }
}
