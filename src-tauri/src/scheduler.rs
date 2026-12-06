//! Proactivity: scheduled agent runs and post-job reflection.
//!
//! Rules (stored as text): `every N` (minutes, 1..=10080) or `daily HH:MM +TZ` where TZ is the user's
//! UTC offset in minutes (the UI sends it; Dubai = +240). Missed slots (laptop asleep, app closed) collapse
//! into ONE catch-up run on the next tick, never a burst.
use crate::spaces::Spaces;
use osar_core::{Agent, Ctx, LlmRequest, Message, SurfaceKind, Thread, WorkRequest};
use osar_runtime::Runtime;
use serde_json::json;
use std::sync::Arc;
use tauri::Emitter;

const MIN: i64 = 60_000;
const DAY: i64 = 86_400_000;
pub const LESSONS_NS: &str = "lessons";

#[derive(Debug, PartialEq)]
pub enum Rule { Every(i64), Daily { minute_of_day: i64, tz: i64 }, Weekdays { minute_of_day: i64, tz: i64 } }

/// Parse and validate a rule. Accepts "every 15", "every 15m", "daily 09:00 +240", "weekdays 08:30 +240".
pub fn parse_rule(rule: &str) -> Result<Rule, String> {
    let parts: Vec<&str> = rule.split_whitespace().collect();
    match parts.as_slice() {
        ["every", n] => {
            let n: i64 = n.trim_end_matches('m').parse().map_err(|_| "every N: N must be minutes".to_string())?;
            if !(1..=10_080).contains(&n) { return Err("every N: N must be 1–10080 minutes".into()); }
            Ok(Rule::Every(n))
        }
        ["daily" | "weekdays", hm, rest @ ..] => {
            let (h, m) = hm.split_once(':').ok_or("daily HH:MM")?;
            let (h, m): (i64, i64) = (h.parse().map_err(|_| "bad hour")?, m.parse().map_err(|_| "bad minute")?);
            if !(0..24).contains(&h) || !(0..60).contains(&m) { return Err("daily HH:MM out of range".into()); }
            let tz: i64 = match rest.first() { Some(t) => t.parse().map_err(|_| "timezone offset must be minutes, e.g. +240")?, None => 0 };
            if tz.abs() > 14 * 60 { return Err("timezone offset out of range".into()); }
            if parts[0] == "weekdays" { Ok(Rule::Weekdays { minute_of_day: h * 60 + m, tz }) }
            else { Ok(Rule::Daily { minute_of_day: h * 60 + m, tz }) }
        }
        _ => Err("Use 'every N' (minutes), 'daily HH:MM', or 'weekdays HH:MM'.".into()),
    }
}

/// First run strictly after `from_ms`.
pub fn next_run(rule: &str, from_ms: i64) -> Result<i64, String> {
    Ok(match parse_rule(rule)? {
        Rule::Every(n) => from_ms + n * MIN,
        Rule::Daily { minute_of_day, tz } => {
            let local = from_ms + tz * MIN;
            let mut cand = local.div_euclid(DAY) * DAY + minute_of_day * MIN;
            if cand <= local { cand += DAY; }
            cand - tz * MIN
        }
        Rule::Weekdays { minute_of_day, tz } => {
            let local = from_ms + tz * MIN;
            let mut cand = local.div_euclid(DAY) * DAY + minute_of_day * MIN;
            if cand <= local { cand += DAY; }
            // Unix epoch (1970-01-01) was Thursday (day index 4 where Mon=1..Sun=7 -> (days + 3) % 7: Mon=0..Fri=4, Sat=5, Sun=6).
            loop {
                let dow = (cand.div_euclid(DAY) + 3).rem_euclid(7);
                if dow < 5 { break; }
                cand += DAY;
            }
            cand - tz * MIN
        }
    })
}

/// Background loop: every 30 s, start due schedules as agent jobs. Runs once immediately (catch-up on launch/wake).
pub fn start(rt: Arc<Runtime>, spaces: Arc<Spaces>, app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tick(&rt, &spaces, &app).await;
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    });
}

pub async fn tick(rt: &Arc<Runtime>, spaces: &Arc<Spaces>, app: &tauri::AppHandle) -> usize {
    let now = osar_core::now_ms();
    let due = spaces.schedule_due(now);
    for (id, space_id, title, prompt, rule) in &due {
        let next = next_run(rule, now).unwrap_or(now + DAY);
        // overlap guard: never stack a second run while the previous one is still going
        let (last_status, last_job) = spaces.schedule_last(id);
        if last_status == "running" && !last_job.is_empty() {
            if let Ok(j) = rt.store.job(&last_job) {
                if matches!(j.status, osar_core::JobStatus::Planning | osar_core::JobStatus::Running | osar_core::JobStatus::WaitingUser) {
                    spaces.schedule_set_next(id, next);
                    continue;
                }
            }
        }
        let mut text = format!("[Scheduled run: {title}]\n{prompt}");
        if is_signal_pack(title, prompt) {
            let sid_hint = space_id.as_deref().unwrap_or("");
            text.push_str(&format!(
                "\n\n[Signal-Pack Hook]\nRun this pack's rules over connected MCP/connector tools (discover via `tools.discover` if needed). \
                 For every genuine lead, signal, or opportunity found:\n\
                 1. Save it into the target Space via `space.create_item` with `kind: \"opportunity\"`{}.\n\
                 2. For high-priority items that warrant immediate user action, queue an approval card via `proactive.propose`.",
                if sid_hint.is_empty() { String::new() } else { format!(" and `space_id: \"{sid_hint}\"`") }
            ));
        }
        if let Some(sid) = space_id {
            if let Ok(v) = spaces.get(sid) {
                let s = &v["space"];
                text = format!("[Space: {}]\n{}\n\n{text}", s["name"].as_str().unwrap_or(""), s["instructions"].as_str().unwrap_or("").chars().take(4000).collect::<String>());
            }
        }
        let origin = Thread { kind: SurfaceKind::Chat, id: format!("schedule:{id}"), parent: None };
        match rt.submit(WorkRequest { text, principal: crate::me(), origin, ..Default::default() }).await {
            Ok(job) => {
                spaces.schedule_mark(id, "running", &job.id, next);
                let _ = app.emit("schedule://run", json!({"schedule_id": id, "job_id": job.id, "title": title, "next_run": next}));
            }
            Err(e) => {
                spaces.schedule_mark(id, &format!("error: {e}"), "", next);
                let _ = app.emit("schedule://run", json!({"schedule_id": id, "error": e.to_string(), "title": title, "next_run": next}));
            }
        }
    }
    due.len()
}

pub fn is_signal_pack(title: &str, prompt: &str) -> bool {
    let t = title.to_lowercase();
    let p = prompt.to_lowercase();
    t.starts_with("[pack:") || t.starts_with("pack:") || t.contains("signal pack") || p.contains("signal_pack:") || p.contains("signal pack")
}

/// After an agent job ends, distil 0–3 reusable lessons (what worked / what failed and how to avoid it).
/// Stored in arh-memory namespace `lessons`; chat retrieves the relevant ones per question.
pub async fn reflect(rt: Arc<Runtime>, mem: Arc<arh_memory::MemoryEngine>, app: tauri::AppHandle, job_id: String, failed: bool) {
    let Ok(view) = rt.job_view(&job_id) else { return };
    let mut digest = serde_json::to_string(&view).unwrap_or_default();
    if digest.len() < 80 { return; }
    if digest.len() > 8000 { digest = digest.chars().take(8000).collect(); }
    let schema = json!({"type": "object", "properties": {"lessons": {"type": "array", "items": {"type": "string"}}}, "required": ["lessons"]});
    let prompt = format!(
        "This agent task {}. Write 0-3 short, reusable lessons for future tasks: concrete do/don't rules about approach, tools, \
         or pitfalls (e.g. 'For ECharts artifacts, validate JSON before writing the file'). No lessons about this task's specific \
         content, no user facts, no praise. Return an empty list if nothing generalises.\n\nTASK RECORD (JSON):\n{digest}",
        if failed { "FAILED" } else { "finished" });
    let agent = Agent { id: "arh-reflect".into(), name: "Reflect".into(), ..Default::default() };
    let req = LlmRequest {
        messages: vec![Message::system("You review finished agent tasks and extract reusable lessons. Output only JSON matching the schema."), Message::user(prompt)],
        json_schema: Some(schema), max_tokens: Some(600), timeout_secs: Some(120), ..Default::default()
    };
    let cx = Ctx { principal: crate::me(), ..Default::default() };
    let Ok(resp) = rt.llm.chat(&agent, req, &cx).await else { return };
    let Some(arr) = resp.json.as_ref().and_then(|v| v["lessons"].as_array().cloned()) else { return };
    let mut saved = vec![];
    for l in arr.iter().filter_map(|x| x.as_str()).take(3) {
        let l = l.trim();
        if l.len() < 12 || l.len() > 400 { continue; }
        // skip near-duplicates of an existing lesson; reinforce it instead
        if let Ok(hits) = mem.search(LESSONS_NS, l, 1, false).await {
            if let Some(h) = hits.first() { if h.score > 0.85 { let _ = mem.reinforce(&h.node.id, 0.2); continue; } }
        }
        let opts = arh_memory::AddOpts { importance: Some(if failed { 0.8 } else { 0.6 }), ..Default::default() };
        if mem.add(LESSONS_NS, arh_memory::Kind::Fact, l, opts).await.is_ok() { saved.push(l.to_string()); }
    }
    if !saved.is_empty() {
        let _ = app.emit("chat://context", json!({"chat_id": "", "kind": "memory", "learned": saved.iter().map(|t| json!({"text": format!("Lesson: {t}")})).collect::<Vec<_>>(), "updated": []}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T0: i64 = 1_796_150_000_000; // fixed instant

    #[test]
    fn parses_rules() {
        assert_eq!(parse_rule("every 15").unwrap(), Rule::Every(15));
        assert_eq!(parse_rule("every 5m").unwrap(), Rule::Every(5));
        assert_eq!(parse_rule("daily 09:30 +240").unwrap(), Rule::Daily { minute_of_day: 570, tz: 240 });
        assert!(parse_rule("every 0").is_err());
        assert!(parse_rule("daily 25:00").is_err());
        assert!(parse_rule("weekly").is_err());
    }

    #[test]
    fn every_is_relative() { assert_eq!(next_run("every 10", T0).unwrap(), T0 + 10 * MIN); }

    #[test]
    fn daily_lands_on_local_time_and_is_strictly_future() {
        let n = next_run("daily 09:00 +240", T0).unwrap();
        assert!(n > T0 && n - T0 <= DAY);
        assert_eq!((n + 240 * MIN).rem_euclid(DAY), 9 * 60 * MIN); // 09:00 Dubai
        // exactly at the slot -> next day, not now
        assert_eq!(next_run("daily 09:00 +240", n).unwrap(), n + DAY);
    }

    #[test]
    fn missed_slots_collapse() {
        // app asleep for 3 days: next run is computed from 'now', so one catch-up run then back on schedule
        let first = next_run("daily 09:00 +240", T0).unwrap();
        let now = first + 3 * DAY + 5 * MIN;
        let n = next_run("daily 09:00 +240", now).unwrap();
        assert!(n > now && n - now < DAY);
    }

    #[test]
    fn detects_signal_packs() {
        assert!(is_signal_pack("[pack:sales] Morning scan", "check hubspot"));
        assert!(is_signal_pack("Morning scan", "signal_pack: hiring alerts"));
        assert!(!is_signal_pack("Daily standup", "summarize yesterday's commits"));
    }
}
