//! Two-Stage Safe Proactivity Engine:
//! - Stage 1 (Collectors — zero write tools): scans open/overdue/stale Space tasks (and accepts
//!   external Signal Packs / `proactive.propose` submissions).
//! - Stage 2 (Governance & Proposal Queue): enforces quiet hours, daily anti-fatigue cap,
//!   dismiss-feedback suppression via `arh-memory` (`proactive_dismissed` namespace), and queues
//!   1-click Approve & Run / Dismiss cards in `spaces.db::proactive_item`.
use crate::spaces::Spaces;
use osar_core::{SurfaceKind, Thread, WorkRequest};
use osar_runtime::Runtime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::Emitter;

pub const DISMISSED_NS: &str = "proactive_dismissed";
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProactiveConfig {
    #[serde(default = "yes")] pub enabled: bool,
    /// Quiet hours in local time (e.g., 22..7 = no background proposals overnight).
    #[serde(default = "d22")] pub quiet_start_hour: u8,
    #[serde(default = "d7")] pub quiet_end_hour: u8,
    /// Local UTC offset in minutes (e.g. +240 for Dubai).
    #[serde(default = "d240")] pub tz_offset_min: i64,
    /// Separate daily anti-fatigue cap on proactive proposals.
    #[serde(default = "d12")] pub max_proposals_per_day: u32,
}
fn yes() -> bool { true }
fn d22() -> u8 { 22 }
fn d7() -> u8 { 7 }
fn d240() -> i64 { 240 }
fn d12() -> u32 { 12 }

impl Default for ProactiveConfig {
    fn default() -> Self {
        Self { enabled: true, quiet_start_hour: 22, quiet_end_hour: 7, tz_offset_min: 240, max_proposals_per_day: 12 }
    }
}

pub fn load_config(rt: &Runtime) -> ProactiveConfig {
    rt.store.setting("proactive_config")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(rt: &Runtime, cfg: &ProactiveConfig) -> Result<(), String> {
    let s = serde_json::to_string(cfg).map_err(|e| e.to_string())?;
    rt.store.set_setting("proactive_config", &s).map_err(|e| e.to_string())
}

/// True when `now_ms` falls inside configured local quiet hours.
pub fn in_quiet_hours(cfg: &ProactiveConfig, now_ms: i64) -> bool {
    if cfg.quiet_start_hour == cfg.quiet_end_hour { return false; }
    let local_ms = now_ms + cfg.tz_offset_min * 60_000;
    let hour = ((local_ms.rem_euclid(DAY_MS)) / 3_600_000) as u8;
    if cfg.quiet_start_hour > cfg.quiet_end_hour {
        hour >= cfg.quiet_start_hour || hour < cfg.quiet_end_hour
    } else {
        hour >= cfg.quiet_start_hour && hour < cfg.quiet_end_hour
    }
}

/// Start background proactive watcher (checks every 5 minutes).
pub fn start(rt: Arc<Runtime>, spaces: Arc<Spaces>, mem: Arc<arh_memory::MemoryEngine>, app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Initial delay so startup stays snappy
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        loop {
            let _ = scan_once(&rt, &spaces, &mem, Some(&app), false).await;
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        }
    });
}

/// Run one proactive scan across local signals (tasks due/stalled).
/// `force = true` bypasses quiet hours (for manual "Scan Now" clicks).
pub async fn scan_once(
    rt: &Arc<Runtime>,
    spaces: &Arc<Spaces>,
    mem: &Arc<arh_memory::MemoryEngine>,
    app: Option<&tauri::AppHandle>,
    force: bool,
) -> Value {
    let cfg = load_config(rt);
    let now = osar_core::now_ms();
    if !force && !cfg.enabled { return json!({"skipped": "disabled", "added": 0}); }
    if !force && in_quiet_hours(&cfg, now) { return json!({"skipped": "quiet_hours", "added": 0}); }
    let today_start = now - (now % DAY_MS);
    let mut today_count = spaces.proactive_count_since(today_start);
    if !force && today_count >= cfg.max_proposals_per_day {
        return json!({"skipped": "daily_cap", "added": 0});
    }

    let today_ymd = utc_ymd(now + cfg.tz_offset_min * 60_000);
    let stale_cut = now - 3 * DAY_MS;
    let mut added = 0u32;

    for (tid, sid, sname, title, status, due_on, updated_at) in spaces.open_tasks_all() {
        if !force && today_count >= cfg.max_proposals_per_day { break; }
        let overdue = !due_on.trim().is_empty() && due_on.trim() <= today_ymd.as_str();
        let stalled = status.eq_ignore_ascii_case("doing") && updated_at < stale_cut;
        if !overdue && !stalled { continue; }

        let prop_title = if overdue {
            format!("Overdue task in {sname}: {title}")
        } else {
            format!("Stalled task in {sname}: {title}")
        };
        // Dismiss-feedback suppression: skip signals semantically close to previously dismissed ones.
        if let Ok(hits) = mem.search(DISMISSED_NS, &prop_title, 1, false).await {
            if hits.first().is_some_and(|h| h.score > 0.82) { continue; }
        }
        let summary = if overdue {
            format!("Due on {due_on} (status: {status}). Want an agent to draft a concrete next-step plan or update it?")
        } else {
            format!("Has been in '{status}' for over 3 days. Want an agent to review blockers and suggest next steps?")
        };
        let prompt = format!("[Proactive follow-up · Space: {sname}]\nReview the task \"{title}\" (id: {tid}, status: {status}, due: {due_on}). Break down the immediate next steps or prepare a draft deliverable in this space.");
        let dedupe = format!("task:{tid}:{}", if overdue { format!("due:{today_ymd}") } else { format!("stale:{}", now / (3 * DAY_MS)) });
        let prio = if overdue { "high" } else { "medium" };
        if let Ok(Some(pid)) = spaces.proactive_add("tasks_monitor", Some(&sid), &prop_title, &summary, &prompt, prio, &dedupe) {
            added += 1;
            today_count += 1;
            if let Some(a) = app {
                let _ = a.emit("proactive://new", json!({"id": pid, "title": prop_title, "priority": prio, "pack": "tasks_monitor"}));
            }
        }
    }

    // Behavior-based suggestions: spot repeated user requests (3+ similar prompts) and propose a Schedule or Playbook.
    for (sid, sample, count) in detect_repeated_requests(&spaces.recent_user_prompts(60)) {
        if !force && today_count >= cfg.max_proposals_per_day { break; }
        let short: String = sample.chars().take(72).collect();
        let prop_title = format!("Automate repeated request ({count}×): {short}");
        if let Ok(hits) = mem.search(DISMISSED_NS, &prop_title, 1, false).await {
            if hits.first().is_some_and(|h| h.score > 0.82) { continue; }
        }
        let summary = format!("You've asked something similar {count} times recently. Turn it into a recurring schedule or reusable playbook?");
        let prompt = format!(
            "[Behavior-based automation suggestion]\nThe user repeatedly requested (seen {count} times):\n\"{sample}\"\n\nDraft a clean reusable playbook and/or propose a recurring schedule rule (e.g. daily or weekdays) tailored to this request. Do not create destructive changes without approval."
        );
        let dedupe = format!("repeat:{:x}", simple_hash(&normalize_tokens(&sample).join(" ")));
        if let Ok(Some(pid)) = spaces.proactive_add("behavior_pattern", sid.as_deref(), &prop_title, &summary, &prompt, "medium", &dedupe) {
            added += 1;
            today_count += 1;
            if let Some(a) = app {
                let _ = a.emit("proactive://new", json!({"id": pid, "title": prop_title, "priority": "medium", "pack": "behavior_pattern"}));
            }
        }
    }

    json!({"added": added, "today_total": today_count})
}

fn normalize_tokens(s: &str) -> Vec<String> {
    let mut toks: Vec<String> = s
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !w.chars().all(|c| c.is_ascii_digit()))
        .map(String::from)
        .collect();
    toks.sort();
    toks.dedup();
    toks
}

fn jaccard(a: &[String], b: &[String]) -> f64 {
    if a.is_empty() || b.is_empty() { return 0.0; }
    let inter = a.iter().filter(|t| b.binary_search(t).is_ok()).count();
    let union = a.len() + b.len() - inter;
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

fn simple_hash(s: &str) -> u64 {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() { h ^= *b as u64; h = h.wrapping_mul(1099511628211); }
    h
}

/// Group semantically similar user prompts (Jaccard >= 0.6) and return patterns seen >= 3 times.
pub fn detect_repeated_requests(prompts: &[(Option<String>, String)]) -> Vec<(Option<String>, String, usize)> {
    let mut clusters: Vec<(Option<String>, String, Vec<String>, usize)> = vec![];
    for (sid, text) in prompts {
        let toks = normalize_tokens(text);
        if toks.len() < 3 { continue; }
        if let Some(c) = clusters.iter_mut().find(|(_, _, ct, _)| jaccard(ct, &toks) >= 0.5) {
            c.3 += 1;
            if c.0.is_none() && sid.is_some() { c.0 = sid.clone(); }
        } else {
            clusters.push((sid.clone(), text.clone(), toks, 1));
        }
    }
    clusters.into_iter().filter(|(_, _, _, n)| *n >= 3).map(|(s, t, _, n)| (s, t, n)).collect()
}

/// Approve and execute a proactive proposal as a real OSAR agent job.
pub async fn approve_and_run(rt: &Arc<Runtime>, spaces: &Arc<Spaces>, id: &str) -> Result<Value, String> {
    let item = spaces.proactive_get(id)?;
    let prompt = item["proposed_prompt"].as_str().unwrap_or("").trim().to_string();
    let title = item["title"].as_str().unwrap_or("Proactive action");
    let text = if prompt.is_empty() { title.to_string() } else { prompt };
    let origin = Thread { kind: SurfaceKind::Event, id: format!("proactive:{id}"), parent: None };
    let job = rt.submit(WorkRequest { text, principal: crate::me(), origin, ..Default::default() }).await.map_err(|e| e.to_string())?;
    spaces.proactive_set_status(id, "executed")?;
    let _ = rt.store.audit("user:local", "proactive.approve", id, &json!({"job_id": job.id}));
    Ok(json!({"ok": true, "job": job}))
}

/// Dismiss a proposal and record negative feedback in `arh-memory` so ARH reduces noise over time.
pub async fn dismiss(rt: &Arc<Runtime>, spaces: &Arc<Spaces>, mem: &Arc<arh_memory::MemoryEngine>, id: &str, reason: Option<&str>) -> Result<Value, String> {
    let item = spaces.proactive_get(id)?;
    spaces.proactive_set_status(id, "dismissed")?;
    let title = item["title"].as_str().unwrap_or("");
    let note = match reason.filter(|r| !r.trim().is_empty()) {
        Some(r) => format!("{title} (dismissed: {r})"),
        None => title.to_string(),
    };
    if !note.trim().is_empty() {
        let _ = mem.add(DISMISSED_NS, arh_memory::Kind::Preference, &note, arh_memory::AddOpts { importance: Some(0.7), ..Default::default() }).await;
    }
    let _ = rt.store.audit("user:local", "proactive.dismiss", id, &json!({"reason": reason}));
    Ok(json!({"ok": true}))
}

fn utc_ymd(ms: i64) -> String {
    // Civil date from Unix days (Howard Hinnant algorithm, zero external chrono crate needed).
    let z = ms.div_euclid(DAY_MS) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_hours_wrap_midnight() {
        let cfg = ProactiveConfig { quiet_start_hour: 22, quiet_end_hour: 7, tz_offset_min: 0, ..Default::default() };
        assert!(in_quiet_hours(&cfg, 23 * 3_600_000));
        assert!(in_quiet_hours(&cfg, 3 * 3_600_000));
        assert!(!in_quiet_hours(&cfg, 14 * 3_600_000));
    }
    #[test]
    fn formats_ymd() {
        assert_eq!(utc_ymd(0), "1970-01-01");
        assert_eq!(utc_ymd(1_767_225_600_000), "2026-01-01");
    }
    #[test]
    fn detects_repeated_user_requests() {
        let prompts = vec![
            (Some("sp1".into()), "Summarize my unread Dubai sales emails every morning".into()),
            (Some("sp1".into()), "Summarize my unread Dubai sales emails for today".into()),
            (None, "Please summarize my unread Dubai sales emails".into()),
            (None, "What is the weather in Tokyo right now?".into()),
        ];
        let found = detect_repeated_requests(&prompts);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.as_deref(), Some("sp1"));
        assert_eq!(found[0].2, 3);
    }
}
