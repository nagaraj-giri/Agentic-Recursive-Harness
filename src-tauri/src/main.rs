#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use async_trait::async_trait;
use osar_core::{Agent, Ctx, Host, ItemRef, Job, JobItems, LlmRequest, Mention, Message, Principal, Risk, Role, SurfaceKind, Thread, Tool, ToolResult, WorkRequest};
use osar_runtime::Runtime;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

struct ArhState {
    rt: Arc<Runtime>,
    mem: Arc<arh_memory::MemoryEngine>,
}

/// ARH is the Host: job items live in the app, replies post into the UI thread.
struct ArhHost {
    app: tauri::AppHandle,
}

#[async_trait]
impl Host for ArhHost {
    fn name(&self) -> &str {
        "arh"
    }
    async fn materialize(&self, job: &Job, _cx: &Ctx) -> osar_core::Result<JobItems> {
        Ok(JobItems {
            job: ItemRef { kind: "task".into(), id: job.id.clone(), url: None },
            phases: job.plan.phases.iter().enumerate().map(|(i, _)| ItemRef { kind: "phase".into(), id: format!("{}:{}", job.id, i), url: None }).collect(),
            requirement_doc: None,
        })
    }
    async fn sync(&self, job: &Job, _items: &JobItems, _cx: &Ctx) -> osar_core::Result<()> {
        let _ = self.app.emit("osar://job", json!({"id": job.id, "status": job.status.as_str(), "title": job.title, "current_phase": job.current_phase}));
        Ok(())
    }
    async fn write_requirement(&self, items: &JobItems, markdown: &str, _cx: &Ctx) -> osar_core::Result<()> {
        let _ = self.app.emit("osar://requirement", json!({"job": items.job.id, "markdown": markdown}));
        Ok(())
    }
    async fn post(&self, thread: &Thread, text: &str, _mentions: &[Mention], _cx: &Ctx) -> osar_core::Result<()> {
        let _ = self.app.emit("osar://post", json!({"thread": thread, "text": text}));
        Ok(())
    }
    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        vec![
            osar_tools::fn_tool(
                "design.list",
                "List OpenDesign reference files (skills, design-templates, craft, design-systems, templates). Optional area filter.",
                json!({"type":"object","properties":{"area":{"type":"string","description":"skills | design-templates | craft | design-systems | templates | prompt-templates"}}}),
                Risk::Read,
                |a: Value, _cx: Ctx| async move {
                    let root = opendesign_root();
                    let areas = ["skills", "design-templates", "craft", "design-systems", "templates", "prompt-templates"];
                    let filter = a["area"].as_str().unwrap_or("");
                    let mut out: Vec<String> = vec![];
                    for area in areas {
                        if !filter.is_empty() && !area.contains(filter) { continue; }
                        let mut stack = vec![(root.join(area), area.to_string())];
                        while let Some((dir, rel)) = stack.pop() {
                            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                            for e in rd.flatten() {
                                let p = e.path();
                                let name = e.file_name().to_string_lossy().to_string();
                                let r = format!("{rel}/{name}");
                                if p.is_dir() {
                                    if r.matches('/').count() < 5 { stack.push((p, r)); }
                                } else if out.len() < 600 {
                                    out.push(r);
                                }
                            }
                        }
                    }
                    out.sort();
                    Ok(ToolResult::ok(json!({"files": out}), format!("{} reference files", out.len())))
                },
            ),
            osar_tools::fn_tool(
                "design.ref",
                "Read one OpenDesign reference file by relative path, e.g. design-templates/html-ppt-taste-editorial/SKILL.md or craft/typography.md.",
                json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}}),
                Risk::Read,
                |a: Value, _cx: Ctx| async move {
                    let root = opendesign_root();
                    let p = a["path"].as_str().unwrap_or("");
                    let full = root.join(p);
                    let Ok(real) = std::fs::canonicalize(&full) else { return Ok(ToolResult::fail(format!("no such reference: {p}"))); };
                    let Ok(rroot) = std::fs::canonicalize(&root) else { return Ok(ToolResult::fail("OpenDesign reference folder missing")); };
                    if !real.starts_with(&rroot) { return Ok(ToolResult::fail("path escapes the OpenDesign folder")); }
                    let Ok(meta) = std::fs::metadata(&real) else { return Ok(ToolResult::fail("unreadable")); };
                    if meta.len() > 200_000 { return Ok(ToolResult::fail("reference too large (>200 KB)")); }
                    match std::fs::read_to_string(&real) {
                        Ok(text) => Ok(ToolResult::ok(json!({"path": p, "text": text}), format!("{} bytes", text.len()))),
                        Err(e) => Ok(ToolResult::fail(e.to_string())),
                    }
                },
            ),
        ]
    }
    async fn context(&self, _cx: &Ctx) -> osar_core::Result<String> {
        Ok(ARTIFACT_CONVENTIONS.into())
    }
}

fn opendesign_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vendor/opendesign")
}

const ARTIFACT_CONVENTIONS: &str = "ARH artifact conventions — files written in the job folder appear in the user's Artifacts panel:\n\
- Charts: write <name>.echarts.json containing a valid Apache ECharts option object (pure JSON, no JS functions).\n\
- Slides: write <name>.slides.html — a self-contained 16:9 HTML deck with .slide sections and keyboard/wheel navigation. Use design.ref to read OpenDesign html-ppt skills (design-templates/html-ppt-*/SKILL.md + example.html) and follow their rules.\n\
- Design prototypes: write <name>.html — self-contained; follow OpenDesign craft rules (design.ref craft/...).\n\
- Documents: write <name>.md.\n\
Browse references with design.list, read one with design.ref. Prefer these formats over plain files when the user asks for charts, slides or designs.";

const DESIGNER_INSTRUCTIONS: &str = "You are the Designer. You produce visual artifacts: charts (<name>.echarts.json, a valid ECharts option), slide decks (<name>.slides.html following OpenDesign html-ppt skills) and HTML prototypes (<name>.html following OpenDesign craft rules). Always browse design.list and read the relevant design.ref skill/template before building. Self-contained files only; no external assets unless the user provides them.";

fn me() -> Principal {
    Principal::user("local")
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ---------------------------------------------------------------- commands

#[tauri::command]
async fn health(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!({
        "ok": true, "version": env!("CARGO_PKG_VERSION"),
        "providers": s.rt.llm.list().len(),
        "default_provider": s.rt.llm.default_provider(),
        "agents": s.rt.store.all_agents().map_err(err)?.len(),
        "tools": s.rt.tools.specs().len(),
    }))
}

#[tauri::command]
async fn list_providers(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!({"default": s.rt.llm.default_provider(), "providers": s.rt.llm.list()}))
}

#[tauri::command]
async fn provider_presets() -> Result<Value, String> {
    Ok(osar_llm::presets_json())
}

#[tauri::command]
async fn add_provider(s: State<'_, ArhState>, id: String, preset: Option<String>, kind: Option<String>, base_url: Option<String>, model: Option<String>, key: Option<String>, make_default: Option<bool>) -> Result<Value, String> {
    let cfg = osar_llm::ProviderConfig {
        id: id.clone(),
        preset: preset.clone().unwrap_or_else(|| id.clone()),
        kind: kind.unwrap_or_default(),
        base_url: base_url.unwrap_or_default(),
        default_model: model.unwrap_or_default(),
        ..Default::default()
    };
    s.rt.llm.add_provider(cfg, key.as_deref().filter(|k| !k.trim().is_empty())).map_err(err)?;
    if make_default.unwrap_or(false) {
        s.rt.store.set_setting("default_provider", &id).map_err(err)?;
    }
    Ok(json!({"ok": true, "id": id}))
}

#[tauri::command]
async fn remove_provider(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    s.rt.llm.remove_provider(&id).map_err(err)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn set_default_provider(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    s.rt.store.set_setting("default_provider", &id).map_err(err)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn test_provider(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    let cx = Ctx { principal: me(), ..Default::default() };
    match s.rt.llm.test(&id, &cx).await {
        Ok((reply, secs)) => Ok(json!({"ok": true, "reply": reply, "seconds": secs})),
        Err(e) => Ok(json!({"ok": false, "error": e.to_string()})),
    }
}

#[tauri::command]
async fn list_models(s: State<'_, ArhState>, provider: String) -> Result<Value, String> {
    Ok(json!(s.rt.llm.models(&provider).await.map_err(err)?))
}

#[tauri::command]
async fn list_agents(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!(s.rt.store.all_agents().map_err(err)?))
}

#[tauri::command]
async fn save_agent(s: State<'_, ArhState>, mut agent: Agent) -> Result<Value, String> {
    if agent.id.trim().is_empty() {
        agent.id = osar_core::new_id("agt");
    }
    s.rt.store.save_agent(&agent).map_err(err)?;
    Ok(json!(agent))
}

#[tauri::command]
async fn delete_agent(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    s.rt.store.delete_agent(&id).map_err(err)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn submit_job(s: State<'_, ArhState>, text: String, agent: Option<String>, chat: Option<String>) -> Result<Value, String> {
    let agent_id = match agent {
        Some(name) if !name.is_empty() => s.rt.store.all_agents().map_err(err)?.into_iter().find(|a| a.name.eq_ignore_ascii_case(&name) || a.id == name).map(|a| a.id),
        _ => None,
    };
    let origin = Thread { kind: SurfaceKind::Chat, id: chat.unwrap_or_else(|| "arh".into()), parent: None };
    let job = s.rt.submit(WorkRequest { text, principal: me(), origin, agent: agent_id, ..Default::default() }).await.map_err(err)?;
    Ok(json!(job))
}

#[tauri::command]
async fn list_jobs(s: State<'_, ArhState>, status: Option<String>, limit: Option<u32>) -> Result<Value, String> {
    Ok(json!(s.rt.store.jobs(status.as_deref(), limit.unwrap_or(50)).map_err(err)?))
}

#[tauri::command]
async fn job_view(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    s.rt.job_view(&id).map_err(err)
}

#[tauri::command]
async fn cancel_job(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    Ok(json!(s.rt.cancel(&id, &me()).await.map_err(err)?))
}

#[tauri::command]
async fn reply_job(s: State<'_, ArhState>, id: String, text: String) -> Result<Value, String> {
    Ok(json!(s.rt.reply(&id, &text, &me()).await.map_err(err)?))
}

#[tauri::command]
async fn list_approvals(s: State<'_, ArhState>, status: Option<String>) -> Result<Value, String> {
    Ok(json!(s.rt.store.approvals(status.as_deref().unwrap_or("pending")).map_err(err)?))
}

#[tauri::command]
async fn decide_approval(s: State<'_, ArhState>, id: String, approve: bool) -> Result<Value, String> {
    s.rt.decide(&id, approve, &me()).await.map_err(err)
}

#[tauri::command]
async fn list_memory(s: State<'_, ArhState>, agent: Option<String>) -> Result<Value, String> {
    Ok(json!(s.rt.store.memories(agent.as_deref()).map_err(err)?))
}

#[tauri::command]
async fn search_memory(s: State<'_, ArhState>, query: String) -> Result<Value, String> {
    Ok(json!(s.rt.store.recall(None, &query, 10).map_err(err)?))
}

#[tauri::command]
async fn save_memory(s: State<'_, ArhState>, text: String) -> Result<Value, String> {
    s.rt.store.remember(None, &text, "user").map_err(err)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn list_tools(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!(s.rt.tools.specs()))
}

#[tauri::command]
async fn usage(s: State<'_, ArhState>, group: Option<String>, days: Option<i64>) -> Result<Value, String> {
    let from = osar_core::now_ms() - days.unwrap_or(30) * 86_400_000;
    Ok(json!({"rows": s.rt.store.usage_by(&group.unwrap_or_else(|| "provider".into()), from, i64::MAX).map_err(err)?}))
}

#[tauri::command]
async fn traces(s: State<'_, ArhState>, limit: Option<u32>) -> Result<Value, String> {
    Ok(json!(s.rt.store.traces(None, None, None, None, limit.unwrap_or(100)).map_err(err)?))
}

#[tauri::command]
async fn audit(s: State<'_, ArhState>, limit: Option<u32>) -> Result<Value, String> {
    let (chain_ok, n) = s.rt.store.verify_audit().map_err(err)?;
    Ok(json!({"chain_ok": chain_ok, "entries": n, "log": s.rt.store.audit_log(limit.unwrap_or(50)).map_err(err)?}))
}

/// Read a job artifact, confined to the job's workdir.
#[tauri::command]
async fn read_artifact(s: State<'_, ArhState>, job_id: String, path: String) -> Result<Value, String> {
    let wd = s.rt.workdir(&job_id);
    let full = wd.join(&path);
    let real = std::fs::canonicalize(&full).map_err(err)?;
    let root = std::fs::canonicalize(&wd).map_err(err)?;
    if !real.starts_with(&root) {
        return Err("artifact path escapes the job folder".into());
    }
    let meta = std::fs::metadata(&real).map_err(err)?;
    if meta.len() > 2_000_000 {
        return Err("artifact too large to preview (>2 MB)".into());
    }
    let bytes = std::fs::read(&real).map_err(err)?;
    Ok(json!({"path": path, "bytes": meta.len(), "text": String::from_utf8_lossy(&bytes)}))
}

/// Stream a chat completion. Deltas arrive as `chat://delta`, finish as `chat://done` / `chat://error`.
/// One active stream per chat: overlapping streams would interleave into the same message.
static ACTIVE_CHATS: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);

#[tauri::command]
async fn chat_stream(s: State<'_, ArhState>, app: tauri::AppHandle, chat_id: String, messages: Vec<Message>, provider: Option<String>, model: Option<String>, effort: Option<String>) -> Result<Value, String> {
    {
        let mut g = ACTIVE_CHATS.lock().unwrap_or_else(|e| e.into_inner());
        let set = g.get_or_insert_with(Default::default);
        if set.contains(&chat_id) {
            return Err("a reply is already streaming in this chat".into());
        }
        set.insert(chat_id.clone());
    }
    let rt = s.rt.clone();
    let agent = Agent {
        id: "arh-chat".into(),
        name: "Chat".into(),
        provider: provider.unwrap_or_default(),
        model: model.unwrap_or_default(),
        ..Default::default()
    };
    let mut msgs = messages;
    let last_user = msgs.iter().rev().find(|m| m.role == Role::User).map(|m| m.content.clone()).unwrap_or_default();
    let mut sys = String::from("You are ARH, a helpful assistant running locally in the user's agent harness. You share one unified memory with the user's agents. Use markdown. Default to SHORT & CRISP answers to save tokens; offer to explain in long form, and only give detailed or comprehensive answers when the user explicitly asks. For reasoning questions, give the answer with the brief key steps; show full step-by-step reasoning only when asked. Watch for hidden real-world constraints and false premises instead of answering literally.");
    // Reasoning scaffolds: lift answer quality regardless of the underlying model.
    sys.push_str("\n\nREASONING DISCIPLINE:\n- Quantitative: define quantities, compute step by step, sanity-check the result. Beware classic traps: parallelism (N machines make N widgets in the SAME time, not scaled), asymmetric percentages (+20% then -20% does NOT return to the original), unit mismatches (minutes vs seconds), and greedy-vs-optimal strategies.\n- Real-world: identify hidden physical prerequisites before answering literally (e.g. to wash a car you must bring the car; a dead phone cannot screenshot; a spare key locked inside is unreachable).\n- Logic: track state carefully; infer what each statement implies rather than guessing.\n- Lead with the answer, then a brief justification. If unsure, say so rather than fabricating.");
    let effort = effort.unwrap_or_else(|| "Medium".into());
    let high_effort = effort == "High" || effort == "Max";
    // Memory-augmented prompting: always-on profile + only-relevant memories.
    if let Ok(profile) = s.mem.profile("local") {
        if !profile.trim().is_empty() { sys.push_str("\n\nUSER PROFILE (always-on):\n"); sys.push_str(&profile); }
    }
    let mut ctx_mem: Vec<Value> = vec![];
    let profile_used = s.mem.profile("local").map(|p| !p.trim().is_empty()).unwrap_or(false);
    if !last_user.trim().is_empty() {
        if let Ok(hits) = s.mem.search("local", &last_user, 5, false).await {
            if !hits.is_empty() {
                sys.push_str("\n\nRELEVANT MEMORIES (use if helpful, ignore if not):\n");
                for h in &hits {
                    sys.push_str(&format!("- [{}] {}\n", h.node.kind.as_str(), h.node.text));
                    ctx_mem.push(json!({"id": h.node.id, "kind": h.node.kind.as_str(), "text": h.node.text, "score": h.score}));
                }
            }
        }
        // episodic capture (decays unless reinforced); dreaming worker refines later
        if last_user.trim().len() > 20 {
            let _ = s.mem.add("local", arh_memory::Kind::Episode, &last_user, arh_memory::AddOpts { significance: Some(0.4), ..Default::default() }).await;
        }
    }
    if !matches!(msgs.first().map(|m| m.role.clone()), Some(Role::System)) {
        msgs.insert(0, Message::system(sys));
    }
    let req = LlmRequest { messages: msgs, max_tokens: Some(4096), timeout_secs: Some(300), ..Default::default() };
    let cx = Ctx { principal: me(), ..Default::default() };
    let ret_id = chat_id.clone();
    // Session ledger for the side panel: what this turn drew on.
    let _ = app.emit_to("main", "chat://context", json!({
        "chat_id": chat_id, "kind": "turn",
        "memory_used": ctx_mem, "profile_used": profile_used,
        "links": links_in(&last_user), "effort": effort,
    }));
    let mem = s.mem.clone();
    let dream_user = last_user.clone();
    let high = high_effort;
    let question = last_user.clone();
    tauri::async_runtime::spawn(async move {
        let cid = chat_id.clone();
        let h = app.clone();
        let on_chunk = move |t: String| {
            let _ = h.emit("chat://delta", json!({"chat_id": cid, "text": t}));
        };
        // High/Max effort: generate -> verify/reflect -> emit corrected final. Else: stream directly.
        let result = if high {
            match rt.llm.chat(&agent, req.clone(), &cx).await {
                Ok(resp) => {
                    let text = verify_answer(&rt, &agent, &cx, &question, &resp.text).await.unwrap_or(resp.text.clone());
                    let chars: Vec<char> = text.chars().collect();
                    for chunk in chars.chunks(40) {
                        on_chunk(chunk.iter().collect::<String>());
                    }
                    Ok(osar_core::LlmResponse { text, model: resp.model, json: None, usage: resp.usage })
                }
                Err(e) => Err(e),
            }
        } else {
            rt.llm.chat_stream(&agent, req, &cx, &on_chunk).await
        };
        match result {
            Ok(resp) => {
                let _ = app.emit("chat://done", json!({"chat_id": chat_id, "text": resp.text, "model": resp.model, "usage": resp.usage}));
                // Dreaming: asynchronously extract durable memories from this exchange.
                let rt2 = rt.clone();
                let mem2 = mem.clone();
                let u = dream_user.clone();
                let a = resp.text.clone();
                let notify = (app.clone(), chat_id.clone());
                tauri::async_runtime::spawn(async move { dream(rt2, mem2, u, a, Some(notify)).await; });
            }
            Err(e) => {
                let _ = app.emit("chat://error", json!({"chat_id": chat_id, "error": e.to_string()}));
            }
        }
        if let Some(set) = ACTIVE_CHATS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            set.remove(&chat_id);
        }
    });
    Ok(json!({"ok": true, "chat_id": ret_id}))
}

/// Reasoning scaffold: a verifier pass that checks an answer for arithmetic/logic/constraint errors
/// and returns a corrected version (or the original if already correct). Used at High/Max effort.
async fn verify_answer(rt: &Arc<Runtime>, agent: &Agent, cx: &Ctx, question: &str, answer: &str) -> Option<String> {
    let prompt = format!(
        "You are a rigorous verifier. Check the ANSWER to the QUESTION for correctness: arithmetic, logic, hidden real-world constraints, and false premises. If it is correct, return it UNCHANGED. If it has an error, return a corrected, concise answer. Return ONLY the final answer text, no preamble or explanation of your verification.\n\nQUESTION: {question}\n\nANSWER: {answer}"
    );
    let req = LlmRequest {
        messages: vec![Message::system("You verify and correct answers. Output only the final answer."), Message::user(prompt)],
        max_tokens: Some(2048),
        timeout_secs: Some(120),
        ..Default::default()
    };
    match rt.llm.chat(agent, req, cx).await {
        Ok(r) if !r.text.trim().is_empty() => Some(r.text),
        _ => None,
    }
}

/// Dreaming worker: extract atomic facts/preferences from an exchange, link relations, rebuild profile.
/// Fire-and-forget; failures are silent (memory is best-effort, never blocks chat).
async fn dream(rt: Arc<Runtime>, mem: Arc<arh_memory::MemoryEngine>, user: String, assistant: String, notify: Option<(tauri::AppHandle, String)>) {
    let mut learned: Vec<Value> = vec![];
    let mut updated: Vec<Value> = vec![];
    if user.trim().len() < 12 || assistant.trim().len() < 12 { return; }
    let schema = json!({
        "type": "object",
        "properties": {
            "memories": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": ["fact", "preference", "episode"] },
                        "text": { "type": "string" },
                        "importance": { "type": "number" },
                        "supersedes": { "type": "string" }
                    },
                    "required": ["kind", "text"]
                }
            }
        },
        "required": ["memories"]
    });
    let prompt = format!(
        "Extract durable, atomic memories about the USER from this exchange. Rules: only specific lasting facts/preferences (name, location, role, goals, habits, stated likes/dislikes); skip casual chatter, questions, and time-sensitive trivia; each memory is one short declarative sentence; if a new fact replaces an older one, put the older fact's wording in 'supersedes'. Return 0-4 memories.\n\nUSER: {user}\n\nASSISTANT: {assistant}"
    );
    let agent = Agent { id: "arh-dream".into(), name: "Dream".into(), ..Default::default() };
    let req = LlmRequest {
        messages: vec![Message::system("You are a memory extraction engine. Output only valid JSON matching the schema. No prose."), Message::user(prompt)],
        json_schema: Some(schema),
        max_tokens: Some(1024),
        timeout_secs: Some(120),
        ..Default::default()
    };
    let cx = Ctx { principal: me(), ..Default::default() };
    let Ok(resp) = rt.llm.chat(&agent, req, &cx).await else { return };
    let Some(v) = resp.json else { return };
    let Some(arr) = v["memories"].as_array() else { return };
    for m in arr.iter().take(4) {
        let Some(text) = m["text"].as_str() else { continue };
        if text.trim().len() < 6 { continue; }
        let kind = arh_memory::Kind::parse(m["kind"].as_str().unwrap_or("fact"));
        let importance = m["importance"].as_f64().unwrap_or(0.6);
        // supersede an older fact if specified
        if let Some(old) = m["supersedes"].as_str() {
            if !old.trim().is_empty() {
                if let Ok(hits) = mem.search("local", old, 1, false).await {
                    if let Some(h) = hits.first() {
                        if h.score > 0.5 {
                            if mem.update_fact("local", &h.node.id, text, arh_memory::AddOpts { importance: Some(importance), ..Default::default() }).await.is_ok() {
                                updated.push(json!({"text": text, "was": h.node.text}));
                            }
                            continue;
                        }
                    }
                }
            }
        }
        if let Ok(node) = mem.add("local", kind, text, arh_memory::AddOpts { importance: Some(importance), ..Default::default() }).await {
            learned.push(json!({"id": node.id, "kind": node.kind.as_str(), "text": text}));
            // link an extends edge to the most similar existing memory
            if let Ok(hits) = mem.search("local", text, 3, false).await {
                for h in hits.iter().filter(|h| h.node.id != node.id && h.score > 0.6).take(1) {
                    let _ = mem.relate(&node.id, &h.node.id, arh_memory::EdgeKind::Extends);
                }
            }
        }
    }
    let _ = mem.rebuild_profile("local");
    if let Some((app, chat_id)) = notify {
        if !learned.is_empty() || !updated.is_empty() {
            let _ = app.emit_to("main", "chat://context", json!({"chat_id": chat_id, "kind": "memory", "learned": learned, "updated": updated}));
        }
    }
}

/// http(s) links the user pasted into a message (shown under Context → Links).
fn links_in(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.split_whitespace()
        .filter(|w| w.starts_with("http://") || w.starts_with("https://"))
        .map(|w| w.trim_end_matches(|c: char| matches!(c, ')' | ']' | '>' | ',' | '.' | ';' | '"' | '\'')).to_string())
        .collect();
    v.dedup();
    v.truncate(20);
    v
}

// ---------------------------------------------------------------- built-in browser (child webview in the side panel)

const BROWSER: &str = "arh-browser";

/// Turn what the user typed into a safe http(s) URL: full URL, bare domain, or a search.
fn browser_url(raw: &str) -> Result<tauri::Url, String> {
    let t = raw.trim();
    if t.is_empty() { return Err("type an address or a search".into()); }
    let s = if t.contains("://") {
        t.to_string()
    } else if t.contains('.') && !t.contains(char::is_whitespace) {
        format!("https://{t}")
    } else {
        let q: String = t.bytes().map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        }).collect();
        format!("https://duckduckgo.com/?q={q}")
    };
    let u = tauri::Url::parse(&s).map_err(|e| format!("not a valid address: {e}"))?;
    if !matches!(u.scheme(), "http" | "https") { return Err("only http and https pages can be opened".into()); }
    Ok(u)
}

fn sane(v: f64, min: f64) -> f64 { if v.is_finite() { v.max(min) } else { min } }

#[tauri::command]
async fn browser_open(app: tauri::AppHandle, url: String, x: f64, y: f64, w: f64, h: f64) -> Result<Value, String> {
    let u = browser_url(&url)?;
    let pos = tauri::LogicalPosition::new(sane(x, 0.0), sane(y, 0.0));
    let size = tauri::LogicalSize::new(sane(w, 1.0), sane(h, 1.0));
    if let Some(wv) = app.get_webview(BROWSER) {
        wv.navigate(u.clone()).map_err(err)?;
        wv.set_position(pos).map_err(err)?;
        wv.set_size(size).map_err(err)?;
        wv.show().map_err(err)?;
        return Ok(json!({"url": u.as_str()}));
    }
    let win = app.get_window("main").ok_or("main window missing")?;
    let nav = app.clone();
    let load = app.clone();
    let builder = tauri::webview::WebviewBuilder::new(BROWSER, tauri::WebviewUrl::External(u.clone()))
        .on_navigation(move |u| {
            let ok = matches!(u.scheme(), "http" | "https" | "about" | "blob" | "data");
            if ok && matches!(u.scheme(), "http" | "https") {
                let _ = nav.emit_to("main", "browser://nav", json!({"url": u.as_str()}));
            }
            ok
        })
        .on_page_load(move |_wv, p| {
            let done = matches!(p.event(), tauri::webview::PageLoadEvent::Finished);
            let _ = load.emit_to("main", "browser://load", json!({"url": p.url().as_str(), "done": done}));
        });
    win.add_child(builder, pos, size).map_err(err)?;
    Ok(json!({"url": u.as_str()}))
}

/// Keep the browser glued to its slot in the side panel; hide it when the slot is not visible.
#[tauri::command]
async fn browser_bounds(app: tauri::AppHandle, x: f64, y: f64, w: f64, h: f64, visible: bool) -> Result<Value, String> {
    let Some(wv) = app.get_webview(BROWSER) else { return Ok(json!({"open": false})) };
    if visible && w >= 2.0 && h >= 2.0 {
        wv.set_position(tauri::LogicalPosition::new(sane(x, 0.0), sane(y, 0.0))).map_err(err)?;
        wv.set_size(tauri::LogicalSize::new(sane(w, 1.0), sane(h, 1.0))).map_err(err)?;
        wv.show().map_err(err)?;
    } else {
        wv.hide().map_err(err)?;
    }
    Ok(json!({"open": true}))
}

/// back | forward | reload | url | close | external (open the current page in the system browser)
#[tauri::command]
async fn browser_cmd(app: tauri::AppHandle, cmd: String) -> Result<Value, String> {
    let Some(wv) = app.get_webview(BROWSER) else { return Ok(json!({"open": false})) };
    match cmd.as_str() {
        "back" => wv.eval("history.back()").map_err(err)?,
        "forward" => wv.eval("history.forward()").map_err(err)?,
        "reload" => wv.reload().map_err(err)?,
        "close" => { wv.close().map_err(err)?; return Ok(json!({"open": false})); }
        "external" => {
            let u = wv.url().map_err(err)?;
            open_in_system_browser(u.as_str());
        }
        "url" => {}
        _ => return Err(format!("unknown browser command: {cmd}")),
    }
    let url = wv.url().map(|u| u.to_string()).unwrap_or_default();
    Ok(json!({"open": true, "url": url}))
}

// ---------------------------------------------------------------- memory engine (arh-memory)

#[tauri::command]
async fn mem_add(s: State<'_, ArhState>, text: String, kind: Option<String>, importance: Option<f64>, expires_at: Option<i64>) -> Result<Value, String> {
    let k = arh_memory::Kind::parse(&kind.unwrap_or_else(|| "fact".into()));
    let n = s.mem.add("local", k, &text, arh_memory::AddOpts { importance, expires_at, ..Default::default() }).await.map_err(err)?;
    let _ = s.mem.rebuild_profile("local");
    Ok(json!(n))
}

#[tauri::command]
async fn mem_search(s: State<'_, ArhState>, query: String, limit: Option<usize>, include_history: Option<bool>) -> Result<Value, String> {
    let hits = s.mem.search("local", &query, limit.unwrap_or(8), include_history.unwrap_or(false)).await.map_err(err)?;
    Ok(json!(hits))
}

#[tauri::command]
async fn mem_list(s: State<'_, ArhState>, kind: Option<String>, limit: Option<usize>) -> Result<Value, String> {
    let k = kind.map(|x| arh_memory::Kind::parse(&x));
    Ok(json!(s.mem.list("local", k, limit.unwrap_or(100)).map_err(err)?))
}

#[tauri::command]
async fn mem_profile(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!({"profile": s.mem.profile("local").map_err(err)?, "stats": s.mem.stats("local").map_err(err)?}))
}

#[tauri::command]
async fn mem_rebuild_profile(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!({"profile": s.mem.rebuild_profile("local").map_err(err)?}))
}

#[tauri::command]
async fn mem_relate(s: State<'_, ArhState>, src: String, dst: String, kind: String) -> Result<Value, String> {
    let ek = match kind.as_str() { "updates" => arh_memory::EdgeKind::Updates, "derives" => arh_memory::EdgeKind::Derives, _ => arh_memory::EdgeKind::Extends };
    s.mem.relate(&src, &dst, ek).map_err(err)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn mem_update(s: State<'_, ArhState>, old_id: String, text: String) -> Result<Value, String> {
    let n = s.mem.update_fact("local", &old_id, &text, arh_memory::AddOpts::default()).await.map_err(err)?;
    let _ = s.mem.rebuild_profile("local");
    Ok(json!(n))
}

#[tauri::command]
async fn mem_reinforce(s: State<'_, ArhState>, id: String, amount: Option<f64>) -> Result<Value, String> {
    s.mem.reinforce(&id, amount.unwrap_or(0.1)).map_err(err)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn mem_forget(s: State<'_, ArhState>, id: String) -> Result<Value, String> {
    s.mem.forget(&id).map_err(err)?;
    let _ = s.mem.rebuild_profile("local");
    Ok(json!({"ok": true}))
}

#[tauri::command]
async fn mem_decay(s: State<'_, ArhState>) -> Result<Value, String> {
    Ok(json!({"removed": s.mem.decay("local").map_err(err)?}))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?.join("osar");
            std::fs::create_dir_all(data_dir.join("plugins"))?;
            let host = Arc::new(ArhHost { app: handle.clone() });
            let rt = tauri::async_runtime::block_on(async {
                Runtime::builder().data_dir(&data_dir).host(host).build().await
            })
            .map_err(|e| format!("OSAR runtime: {e}"))?;
            let _ = tauri::async_runtime::block_on(osar_plugin::load_all(&data_dir.join("plugins"), &rt.tools, &rt.llm));

            // Bridge every runtime event to the UI.
            let h = handle.clone();
            let mut ev = rt.subscribe();
            tauri::async_runtime::spawn(async move {
                loop {
                    match ev.recv().await {
                        Ok(e) => {
                            let _ = h.emit("osar://event", &e);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });
            if let Ok(agents) = rt.store.all_agents() {
                if !agents.iter().any(|a| a.name.eq_ignore_ascii_case("Designer")) {
                    let d = Agent {
                        id: osar_core::new_id("agt"),
                        name: "Designer".into(),
                        role: "designer".into(),
                        skills: vec!["design".into(), "slides".into(), "charts".into(), "prototypes".into()],
                        instructions: DESIGNER_INSTRUCTIONS.into(),
                        ..Default::default()
                    };
                    let _ = rt.store.save_agent(&d);
                }
            }
            let mem = Arc::new(arh_memory::MemoryEngine::with_embedder(data_dir.join("memory.db"), Box::new(arh_memory::OllamaEmbedder::new("nomic-embed-text"))).map_err(|e| format!("memory engine: {e}"))?);
            let _ = mem.decay("local");
            app.manage(ArhState { rt, mem });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            health, list_providers, provider_presets, add_provider, remove_provider, set_default_provider,
            test_provider, list_models, list_agents, save_agent, delete_agent,
            submit_job, list_jobs, job_view, cancel_job, reply_job,
            list_approvals, decide_approval, list_memory, search_memory, save_memory,
            list_tools, usage, traces, audit, read_artifact, chat_stream,
            browser_open, browser_bounds, browser_cmd,
            open_external, detect_providers, signin_apps, signin_app, openrouter_signin,
            mem_add, mem_search, mem_list, mem_profile, mem_rebuild_profile, mem_relate, mem_update, mem_reinforce, mem_forget, mem_decay
        ])
        .build(tauri::generate_context!())?
        .run(|_app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                osar_plugin::shutdown_all();
            }
        });
    Ok(())
}

// ---------------------------------------------------------------- providers: sign-in, detection, links

/// Open an http(s) page in the user's default browser.
fn open_in_system_browser(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) { return; }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x08000000).spawn();
    }
}

#[tauri::command]
async fn open_external(url: String) -> Result<Value, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) { return Err("only web links can be opened".into()); }
    open_in_system_browser(&url);
    Ok(json!({"ok": true}))
}

/// Re-run provider detection (signed-in CLIs, local Ollama) after the user signs in or starts Ollama.
#[tauri::command]
async fn detect_providers(s: State<'_, ArhState>) -> Result<Value, String> {
    let problems = s.rt.llm.load().await;
    Ok(json!({"providers": s.rt.llm.list(), "problems": problems}))
}

const SIGNIN_APPS: &[(&str, &str, &str, &str)] = &[
    // (tool, binary, sign-in args, install command)
    ("claude-code", "claude", "", "npm install -g @anthropic-ai/claude-code"),
    ("codex", "codex", "login", "npm install -g @openai/codex"),
    ("gemini-cli", "gemini", "", "npm install -g @google/gemini-cli"),
    ("kimi", "kimi", "", "uv tool install --python 3.13 kimi-cli"),
    ("qwen-code", "qwen", "", "npm install -g @qwen-code/qwen-code"),
];

fn on_path(bin: &str) -> bool {
    let exts = ["", ".exe", ".cmd", ".bat"];
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| exts.iter().any(|e| d.join(format!("{bin}{e}")).is_file()))).unwrap_or(false)
        || dirs_home().map(|h| exts.iter().any(|e| h.join(".local").join("bin").join(format!("{bin}{e}")).is_file())).unwrap_or(false)
}
fn dirs_home() -> Option<std::path::PathBuf> { std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from) }

#[tauri::command]
async fn signin_apps() -> Result<Value, String> {
    Ok(json!(SIGNIN_APPS.iter().map(|(t, b, _, i)| json!({"tool": t, "bin": b, "installed": on_path(b), "install": i})).collect::<Vec<_>>()))
}

/// Open a visible console that runs the app's own sign-in (or its installer). The user completes it there;
/// ARH never sees the password or the token.
#[tauri::command]
async fn signin_app(tool: String, install: Option<bool>) -> Result<Value, String> {
    let (_, bin, args, inst) = SIGNIN_APPS.iter().find(|a| a.0 == tool).ok_or("unknown app")?;
    let line = if install.unwrap_or(false) { inst.to_string() } else if args.is_empty() { bin.to_string() } else { format!("{bin} {args}") };
    #[cfg(windows)]
    {
        std::process::Command::new("cmd").args(["/c", "start", "ARH sign-in", "cmd", "/k", &line]).spawn().map_err(err)?;
    }
    Ok(json!({"ok": true, "ran": line}))
}

/// OpenRouter OAuth (PKCE): opens OpenRouter in the browser, catches the redirect on localhost:3000,
/// exchanges the code for a key and saves it to the Windows credential store.
#[tauri::command]
async fn openrouter_signin(s: State<'_, ArhState>) -> Result<Value, String> {
    use base64::Engine;
    use rand::RngCore;
    use sha2::Digest;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut raw = [0u8; 48];
    rand::rng().fill_bytes(&mut raw);
    let verifier = b64.encode(raw);
    let challenge = b64.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await
        .map_err(|e| format!("Port 3000 is in use ({e}). Close the program using it, or paste an OpenRouter key instead."))?;
    let callback = "http://localhost:3000/arh/openrouter";
    open_in_system_browser(&format!("https://openrouter.ai/auth?callback_url={}&code_challenge={challenge}&code_challenge_method=S256",
        callback.replace(':', "%3A").replace('/', "%2F")));
    let wait = async {
        loop {
            let (mut sock, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await?;
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("").to_string();
            if !path.starts_with("/arh/openrouter") {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let code = path.split_once('?').map(|(_, q)| q).unwrap_or("").split('&')
                .find_map(|kv| kv.strip_prefix("code=")).map(|c| c.to_string());
            let body = if code.is_some() { "<h3>Signed in. You can close this tab and go back to ARH.</h3>" } else { "<h3>Sign-in was cancelled.</h3>" };
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = sock.write_all(resp.as_bytes()).await;
            return Ok::<Option<String>, std::io::Error>(code);
        }
    };
    let code = tokio::time::timeout(std::time::Duration::from_secs(300), wait).await
        .map_err(|_| "Sign-in timed out after 5 minutes.".to_string())?
        .map_err(err)?
        .ok_or("Sign-in was cancelled.")?;
    let v: Value = reqwest::Client::new().post("https://openrouter.ai/api/v1/auth/keys")
        .json(&json!({"code": code, "code_verifier": verifier, "code_challenge_method": "S256"}))
        .timeout(std::time::Duration::from_secs(30)).send().await.map_err(err)?
        .json().await.map_err(err)?;
    let key = v["key"].as_str().ok_or_else(|| format!("OpenRouter did not return a key: {}", v.to_string().chars().take(200).collect::<String>()))?;
    let cfg = osar_llm::ProviderConfig { id: "openrouter".into(), preset: "openrouter".into(), ..Default::default() };
    s.rt.llm.add_provider(cfg, Some(key)).map_err(err)?;
    Ok(json!({"ok": true, "id": "openrouter"}))
}
