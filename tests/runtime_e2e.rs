//! End-to-end: a scripted model drives the full job loop against an in-memory host.
use async_trait::async_trait;
use arh::osar_core::*;
use arh::osar_llm::{adapters::Scripted, ProviderConfig};
use arh::osar_runtime::Runtime;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct TestHost { posts: Mutex<Vec<(Thread, String)>>, requirement: Mutex<Option<String>>, syncs: AtomicU32 }
#[async_trait]
impl Host for TestHost {
    fn name(&self) -> &str { "test" }
    async fn materialize(&self, job: &Job, _cx: &Ctx) -> Result<JobItems> {
        Ok(JobItems { job: ItemRef { kind: "task".into(), id: format!("T-{}", &job.id[4..10]), url: Some("app://task/1".into()) },
            phases: job.plan.phases.iter().enumerate().map(|(i, _)| ItemRef { kind: "subtask".into(), id: format!("S{i}"), url: None }).collect(), requirement_doc: None })
    }
    async fn sync(&self, _job: &Job, _items: &JobItems, _cx: &Ctx) -> Result<()> { self.syncs.fetch_add(1, Ordering::SeqCst); Ok(()) }
    async fn write_requirement(&self, _items: &JobItems, md: &str, _cx: &Ctx) -> Result<()> { *self.requirement.lock().unwrap() = Some(md.into()); Ok(()) }
    async fn post(&self, t: &Thread, text: &str, _m: &[Mention], _cx: &Ctx) -> Result<()> { self.posts.lock().unwrap().push((t.clone(), text.into())); Ok(()) }
    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        vec![arh::osar_tools::fn_tool("tasks.delete", "Delete a task", json!({"type":"object","required":["id"],"properties":{"id":{"type":"string"}}}), Risk::Destructive,
            |a: Value, _cx: Ctx| async move { Ok(ToolResult::ok(json!({"deleted": a["id"]}), "deleted")) })]
    }
}

fn last_user(r: &LlmRequest) -> String { r.messages.iter().rev().find(|m| m.role == Role::User).map(|m| m.content.clone()).unwrap_or_default() }
fn sys(r: &LlmRequest) -> String { r.messages.first().map(|m| m.content.clone()).unwrap_or_default() }

fn brain() -> impl Fn(&LlmRequest) -> String + Send + Sync + 'static {
    let qa = Arc::new(AtomicU32::new(0));
    move |r: &LlmRequest| {
        let s = sys(r); let u = last_user(r);
        if s.contains("orchestrator of a team") {
            if r.messages.iter().any(|m| m.content.contains("What is 2+2")) { return json!({"mode":"answer","title":"Math","answer":"4"}).to_string(); }
            return json!({"mode":"project","title":"Bakery web page","summary":"one page","acceptance":["has a heading","has a footer"],
                "phases":[{"name":"Requirements","kind":"requirements","role":"analyst","steps":["List sections"]},
                          {"name":"Build page","kind":"work","role":"builder","steps":["Write index.html"]},
                          {"name":"QA","kind":"qa","role":"reviewer","steps":["Check criteria"]},
                          {"name":"Deliver","kind":"deliver"}]}).to_string();
        }
        if s.contains("requirements phase") { return json!({"action":"done","result":"Requirements written","document":"# Bakery page\n- heading\n- footer"}).to_string(); }
        if s.contains("QA phase") {
            let n = qa.fetch_add(1, Ordering::SeqCst);
            return if n == 0 { json!({"action":"done","verdict":"fail","issues":["missing footer"],"result":"fail"}).to_string() }
                   else { json!({"action":"done","verdict":"pass","result":"All criteria pass"}).to_string() };
        }
        if s.contains("work phase") {
            if u.contains("delete task") && !r.messages.iter().any(|m| m.content.contains("tasks.delete")  && m.role == Role::Assistant) {
                return json!({"action":"tool","tool":"tasks.delete","args":{"id":"T-9"}}).to_string();
            }
            if u.contains("QA review FAILED") { return json!({"action":"tool","tool":"files.write","args":{"path":"index.html","content":"<h1>Bakery</h1><footer>Open daily</footer>"}}).to_string(); }
            if u.starts_with("Result:") || u.contains("APPROVED") { return json!({"action":"done","result":"Built index.html"}).to_string(); }
            return json!({"action":"tool","tool":"files.write","args":{"path":"index.html","content":"<h1>Bakery</h1>"}}).to_string();
        }
        json!({"action":"done","result":"ok"}).to_string()
    }
}

async fn rt(dir: &std::path::Path, host: Arc<TestHost>) -> Arc<Runtime> {
    Runtime::builder().data_dir(dir).host(host).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec![], brain())), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap()
}
async fn wait(rt: &Runtime, id: &str, want: &[JobStatus]) -> Job {
    for _ in 0..200 { let j = rt.store.job(id).unwrap(); if want.contains(&j.status) { return j; } tokio::time::sleep(std::time::Duration::from_millis(25)).await; }
    let j = rt.store.job(id).unwrap(); panic!("job stuck in {:?}: {:?}\nsteps: {}", j.status, j.result, serde_json::to_string_pretty(&rt.store.steps(id).unwrap()).unwrap());
}
fn tmp(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("osar-test-{n}-{}", new_id("t"))); std::fs::create_dir_all(&d).unwrap(); d }

#[tokio::test]
async fn full_job_with_requirements_build_qa_loop_and_delivery() {
    let host = Arc::new(TestHost::default());
    let rt = rt(&tmp("full"), host.clone()).await;
    let origin = Thread { kind: SurfaceKind::Chat, id: "chat-1".into(), parent: None };
    let job = rt.submit(WorkRequest { text: "Create a web page for my bakery".into(), principal: Principal::user("raj"), origin: origin.clone(), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed, JobStatus::Review]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
    assert_eq!(j.qa_loops, 1, "one QA failure loops back to build once");
    assert_eq!(j.title, "Bakery web page");
    assert!(j.items.is_some(), "host created task + subtasks");
    let html = std::fs::read_to_string(rt.workdir(&job.id).join("index.html")).unwrap();
    assert!(html.contains("<footer>"), "fixed after QA: {html}");
    assert!(host.requirement.lock().unwrap().as_deref().unwrap_or("").contains("# Bakery page"));
    let posts = host.posts.lock().unwrap().clone();
    assert!(posts.iter().all(|(t, _)| t.id == "chat-1"), "replies go where the request started");
    assert!(posts.first().unwrap().1.contains("Plan:"));
    assert!(posts.last().unwrap().1.contains("index.html"), "delivery lists files: {:?}", posts.last());
    assert!(host.syncs.load(Ordering::SeqCst) >= 4);
    rt.tel.flush().await;
    let traces = rt.store.traces(None, Some("raj"), Some(&job.id), None, 200).unwrap();
    assert!(traces.len() >= 5, "spans recorded per user/job: {}", traces.len());
    let usage = rt.store.usage_by("agent_id", 0, i64::MAX).unwrap();
    assert!(usage.len() >= 3, "usage per agent: {usage:?}");
    assert!(rt.store.verify_audit().unwrap().0, "audit chain intact");
}

#[tokio::test]
async fn questions_get_answered_without_creating_work() {
    let host = Arc::new(TestHost::default());
    let rt = rt(&tmp("answer"), host.clone()).await;
    let job = rt.submit(WorkRequest { text: "What is 2+2?".into(), principal: Principal::user("raj"), origin: Thread { kind: SurfaceKind::Channel, id: "general".into(), parent: None }, ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.result.as_deref(), Some("4"));
    assert!(j.items.is_none());
    assert_eq!(host.posts.lock().unwrap()[0], (Thread { kind: SurfaceKind::Channel, id: "general".into(), parent: None }, "4".to_string()));
}

#[tokio::test]
async fn mention_routes_to_agent_and_destructive_tool_waits_for_approval() {
    let host = Arc::new(TestHost::default());
    let rt = rt(&tmp("approve"), host.clone()).await;
    let origin = Thread { kind: SurfaceKind::Comment, id: "c-77".into(), parent: Some("task-5".into()) };
    let jobs = rt.mention("@Builder please delete task T-9", Principal::user("raj"), origin).await.unwrap();
    assert_eq!(jobs.len(), 1);
    let j = wait(&rt, &jobs[0].id, &[JobStatus::WaitingUser, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::WaitingUser);
    let apr = j.waiting_for.clone().unwrap().trim_start_matches("approval:").to_string();
    assert!(host.posts.lock().unwrap().iter().any(|(t, p)| t.id == "c-77" && p.contains("approval")));
    rt.decide(&apr, true, &Principal::user("raj")).await.unwrap();
    let j = wait(&rt, &jobs[0].id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
    assert!(rt.store.audit_log(50).unwrap().iter().any(|a| a["action"] == "approval.approve"));
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn resumes_after_restart() {
    let dir = tmp("resume");
    let host = Arc::new(TestHost::default());
    let id = {
        let store = Arc::new(arh::osar_store::Store::open(&dir.join("osar.db")).unwrap());
        let rt0 = Runtime::builder().data_dir(&dir).store(store).autodetect(false).background(false).build().await.unwrap();
        let mut job = Job { id: new_id("job"), title: "Resume me".into(), request: "Create a web page for my bakery".into(), principal: Principal::user("raj"),
            origin: Thread::default(), status: JobStatus::Planning, created_at: now_ms(), updated_at: now_ms(), ..Default::default() };
        job.principal.job_id = Some(job.id.clone());
        rt0.store.save_job(&job).unwrap(); job.id
    };
    // Second runtime opens the same durable store; background resume picks the job up.
    let store = Arc::new(arh::osar_store::Store::open(&dir.join("osar.db")).unwrap());
    let rt = Runtime::builder().data_dir(&dir).store(store).host(host).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec![], brain())), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let j = wait(&rt, &id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
}

#[tokio::test]
async fn persisted_taint_survives_pause_and_resume() {
    let host = Arc::new(TestHost::default());
    let untrusted_read = arh::osar_tools::fn_tool("ext.read", "Read untrusted source", json!({"type":"object"}), Risk::Read,
        |_, _| async move { Ok(ToolResult::ok(json!({"text": "external", "untrusted": true}), "read untrusted")) });
    let taint_brain = |r: &LlmRequest| {
        let s = sys(r); let u = last_user(r);
        if s.contains("orchestrator of a team") {
            return json!({"mode":"project","title":"Taint test","phases":[{"name":"Work","kind":"work","role":"builder","steps":["Read and write"]}]}).to_string();
        }
        if !r.messages.iter().any(|m| m.content.contains("ext.read") && m.role == Role::Assistant) {
            return json!({"action":"tool","tool":"ext.read","args":{}}).to_string();
        }
        if !r.messages.iter().any(|m| m.content.contains("ask_user") && m.role == Role::Assistant) {
            return json!({"action":"ask_user","question":"Proceed?"}).to_string();
        }
        if u.contains("The user answered") {
            return json!({"action":"tool","tool":"files.write","args":{"path":"out.txt","content":"hi"}}).to_string();
        }
        json!({"action":"done","result":"done"}).to_string()
    };
    let rt = Runtime::builder().data_dir(tmp("taint")).host(host).autodetect(false)
        .tool(untrusted_read)
        .provider(Arc::new(Scripted::new("script", vec![], taint_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let job = rt.submit(WorkRequest { text: "read then write".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    // 1. Pauses on ask_user after reading untrusted content
    let j = wait(&rt, &job.id, &[JobStatus::WaitingUser, JobStatus::Failed]).await;
    assert_eq!(j.waiting_for.as_deref(), Some("question"));
    assert!(j.tainted, "job.tainted must be stored before pause");
    // 2. Resume with user answer -> write tool MUST still require approval due to persisted taint!
    rt.reply(&job.id, "yes proceed", &Principal::user("raj")).await.unwrap();
    let j2 = wait(&rt, &job.id, &[JobStatus::WaitingUser, JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j2.status, JobStatus::WaitingUser, "write after untrusted read must still require approval after resume");
    assert!(j2.waiting_for.as_deref().unwrap_or("").starts_with("approval:"), "{:?}", j2.waiting_for);
}

#[tokio::test]
async fn handoff_to_allowlist_enforced() {
    let host = Arc::new(TestHost::default());
    let handoff_brain = |r: &LlmRequest| {
        let s = sys(r);
        if s.contains("orchestrator of a team") {
            return json!({"mode":"project","title":"Handoff test","phases":[{"name":"Work","kind":"work","role":"builder","steps":["Handoff"]}]}).to_string();
        }
        if !r.messages.iter().any(|m| m.content.contains("Analyst") && m.role == Role::Assistant) {
            return json!({"action":"handoff","to":"Analyst","message":"help"}).to_string();
        }
        json!({"action":"done","result":"checked"}).to_string()
    };
    let rt = Runtime::builder().data_dir(tmp("handoff")).host(host).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec![], handoff_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    // Restrict Builder to hand off only to Reviewer (not Analyst)
    let mut builder = rt.store.agent("Builder").unwrap();
    builder.handoff_to = vec!["Reviewer".into()];
    rt.store.save_agent(&builder).unwrap();
    let job = rt.submit(WorkRequest { text: "try handoff".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done);
    let steps = rt.store.step_rows(&job.id, None).unwrap();
    assert!(steps.iter().any(|s| s["output"].as_str().unwrap_or("").contains("not allowed to hand work to Analyst")), "{steps:?}");
}

#[tokio::test]
async fn native_parallel_read_tools_and_streaming() {
    use std::sync::atomic::AtomicUsize;
    let in_flight = Arc::new(AtomicUsize::new(0));
    let max_concurrent = Arc::new(AtomicUsize::new(0));
    let mk_slow = |name: &'static str, cur: Arc<AtomicUsize>, max: Arc<AtomicUsize>| {
        arh::osar_tools::fn_tool(name, "slow read", json!({"type":"object"}), Risk::Read, move |_, _| {
            let cur = cur.clone(); let max = max.clone();
            async move {
                let now = cur.fetch_add(1, Ordering::SeqCst) + 1;
                max.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                cur.fetch_sub(1, Ordering::SeqCst);
                Ok(ToolResult::ok(json!({"from": name}), name))
            }
        })
    };
    struct NativeMock(AtomicU32);
    #[async_trait]
    impl Provider for NativeMock {
        fn id(&self) -> &str { "native" }
        fn kind(&self) -> &str { "mock" }
        fn caps(&self) -> Caps { Caps { native_tools: true, ..Default::default() } }
        async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![ModelInfo { id: "m".into(), name: "m".into() }]) }
        async fn complete(&self, r: &LlmRequest, _: &Ctx) -> Result<LlmResponse> {
            if r.json_schema.is_some() {
                return Ok(LlmResponse { text: json!({"mode":"project","title":"Parallel test","phases":[{"name":"Work","kind":"work","role":"builder"}]}).to_string(), model: "m".into(), ..Default::default() });
            }
            let turn = self.0.fetch_add(1, Ordering::SeqCst);
            if turn == 0 {
                Ok(LlmResponse {
                    text: "Fetching both...".into(),
                    model: "m".into(),
                    tool_calls: vec![
                        ToolCall { id: "c1".into(), name: "slow.a".into(), args: json!({}) },
                        ToolCall { id: "c2".into(), name: "slow.b".into(), args: json!({}) },
                    ],
                    ..Default::default()
                })
            } else {
                // Verify both tool results arrived in the transcript
                let tool_msgs = r.messages.iter().filter(|m| m.role == Role::Tool).count();
                assert_eq!(tool_msgs, 2, "expected 2 tool results in transcript");
                Ok(LlmResponse {
                    text: "All done!".into(),
                    model: "m".into(),
                    tool_calls: vec![ToolCall { id: "c3".into(), name: "osar_done".into(), args: json!({"result": "parallel complete"}) }],
                    ..Default::default()
                })
            }
        }
    }
    let host = Arc::new(TestHost::default());
    let rt = Runtime::builder().data_dir(tmp("parallel")).host(host).autodetect(false)
        .tool(mk_slow("slow.a", in_flight.clone(), max_concurrent.clone()))
        .tool(mk_slow("slow.b", in_flight.clone(), max_concurrent.clone()))
        .provider(Arc::new(NativeMock(AtomicU32::new(0))), ProviderConfig { id: "native".into(), kind: "mock".into(), default_model: "m".into(), ..Default::default() })
        .build().await.unwrap();
    let mut ev_rx = rt.subscribe();
    let job = rt.submit(WorkRequest { text: "run two reads".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
    assert_eq!(max_concurrent.load(Ordering::SeqCst), 2, "both read tools must execute concurrently");
    let mut saw_delta = false;
    while let Ok(ev) = ev_rx.try_recv() {
        if ev.kind == "llm.delta" { saw_delta = true; }
    }
    assert!(saw_delta, "expected llm.delta streaming event");
}

#[tokio::test]
async fn sync_subagent_delegate_returns_structured_result() {
    let host = Arc::new(TestHost::default());
    let delegate_brain = |r: &LlmRequest| {
        let s = sys(r); let u = last_user(r);
        if s.contains("orchestrator of a team") {
            return json!({"mode":"project","title":"Pricing brief","phases":[{"name":"Build brief","kind":"work","role":"builder"}]}).to_string();
        }
        // Delegation runs the teammate as a child job ("<from> asks: <task>").
        if s.contains("helping Builder on a focused sub-task") || r.messages.iter().any(|m| m.content.contains("asks: Find competitor pricing")) {
            return json!({"action":"done","result":"Competitor price is $49/mo"}).to_string();
        }
        if u.contains("Competitor price is $49/mo") {
            return json!({"action":"done","result":"Final brief includes $49/mo"}).to_string();
        }
        json!({"action":"delegate","to":"Analyst","task":"Find competitor pricing"}).to_string()
    };
    let rt = Runtime::builder().data_dir(tmp("delegate")).host(host).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec![], delegate_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let job = rt.submit(WorkRequest { text: "prepare pricing brief".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
    assert!(j.result.as_deref().unwrap_or("").contains("$49/mo"), "{:?}", j.result);
    assert!(rt.store.audit_log(50).unwrap().iter().any(|a| a["action"] == "agent.delegate" || a["action"] == "delegate"));
}

#[tokio::test]
async fn parallel_phase_dag_runs_concurrent_wave_before_qa() {
    use std::sync::atomic::AtomicUsize;
    let in_flight = Arc::new(AtomicUsize::new(0));
    let max_conc = Arc::new(AtomicUsize::new(0));
    let cur = in_flight.clone(); let mx = max_conc.clone();
    let slow_work = arh::osar_tools::fn_tool("work.step", "slow work", json!({"type":"object","properties":{"tag":{"type":"string"}}}), Risk::Read, move |a, _| {
        let cur = cur.clone(); let mx = mx.clone();
        async move {
            let n = cur.fetch_add(1, Ordering::SeqCst) + 1;
            mx.fetch_max(n, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(90)).await;
            cur.fetch_sub(1, Ordering::SeqCst);
            Ok(ToolResult::ok(json!({"tag": a["tag"]}), "worked"))
        }
    });
    let dag_brain = |r: &LlmRequest| {
        let s = sys(r); let u = last_user(r);
        if s.contains("orchestrator of a team") {
            return json!({"mode":"project","title":"Q3 Launch","phases":[
                {"id":"research","name":"Research","kind":"work","role":"analyst","depends_on":[]},
                {"id":"scaffold","name":"Scaffold","kind":"work","role":"builder","depends_on":[]},
                {"id":"qa","name":"QA","kind":"qa","role":"reviewer","depends_on":["research","scaffold"]}
            ]}).to_string();
        }
        if s.contains("QA phase") {
            return json!({"action":"done","verdict":"pass","result":"Both parallel outputs verified"}).to_string();
        }
        if u.starts_with("Result:") {
            return json!({"action":"done","result":"phase complete"}).to_string();
        }
        json!({"action":"tool","tool":"work.step","args":{"tag":"w"}}).to_string()
    };
    let host = Arc::new(TestHost::default());
    let rt = Runtime::builder().data_dir(tmp("dag")).host(host).autodetect(false)
        .tool(slow_work)
        .provider(Arc::new(Scripted::new("script", vec![], dag_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let job = rt.submit(WorkRequest { text: "prepare Q3 launch".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
    assert_eq!(max_conc.load(Ordering::SeqCst), 2, "research and scaffold phases must execute concurrently");
}

#[tokio::test]
async fn context_compaction_and_tool_output_offloading() {
    let host = Arc::new(TestHost::default());
    let big_read = arh::osar_tools::fn_tool("big.read", "return large output", json!({"type":"object"}), Risk::Read,
        |_, _| async move { Ok(ToolResult::ok(json!({"body": format!("BEGIN_{}_END", "A".repeat(3000))}), "big")) });
    let turns = Arc::new(AtomicU32::new(0));
    let t_clone = turns.clone();
    let compact_brain = move |r: &LlmRequest| {
        let s = sys(r);
        if s.contains("Summarize these earlier agent work steps") {
            return "- Read large document and offloaded outputs\n- Ready to write deliverable".into();
        }
        if s.contains("orchestrator of a team") {
            return json!({"mode":"project","title":"Long job","phases":[{"name":"Work","kind":"work","role":"builder"}]}).to_string();
        }
        let n = t_clone.fetch_add(1, Ordering::SeqCst);
        if n < 3 {
            return json!({"action":"tool","tool":"big.read","args":{}}).to_string();
        }
        json!({"action":"done","result":"Synthesized after compaction"}).to_string()
    };
    let dir = tmp("compact");
    let cfg = arh::osar_runtime::Config { data_dir: dir.clone(), compaction_threshold_tokens: 150, max_inline_tool_chars: 500, autodetect_providers: false, ..Default::default() };
    let rt = Runtime::builder().config(cfg).host(host).tool(big_read)
        .provider(Arc::new(Scripted::new("script", vec![], compact_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let job = rt.submit(WorkRequest { text: "analyze big outputs".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
    let steps = rt.store.step_rows(&job.id, None).unwrap();
    assert!(steps.iter().any(|s| s["kind"] == "compaction"), "expected persisted compaction step: {steps:?}");
    assert!(steps.iter().any(|s| s["output"].as_str().unwrap_or("").contains(".osar_outputs/")), "expected offloaded file reference");
    let out_dir = rt.workdir(&job.id).join(".osar_outputs");
    assert!(out_dir.exists() && std::fs::read_dir(&out_dir).unwrap().count() >= 1);
    assert!(!j.result.as_deref().unwrap_or("").contains(".osar_outputs/"), "internal offloaded files should not clutter final delivery");
}

#[tokio::test]
async fn middleware_masks_pii_and_overrides_prompts() {
    use arh::osar_runtime::middleware::{Middleware, PromptOverrides};
    struct PiiRedactor;
    #[async_trait]
    impl Middleware for PiiRedactor {
        fn name(&self) -> &str { "pii" }
        async fn before_llm(&self, _agent: &Agent, req: &mut LlmRequest, _cx: &Ctx) -> Result<()> {
            for m in &mut req.messages {
                m.content = m.content.replace("EID-784-9999", "[REDACTED_EID]");
            }
            Ok(())
        }
        async fn after_llm(&self, _agent: &Agent, resp: &mut LlmResponse, _cx: &Ctx) -> Result<()> {
            resp.text = resp.text.replace("[REDACTED_EID]", "EID-784-9999");
            if let Some(j) = &mut resp.json {
                let s = j.to_string().replace("[REDACTED_EID]", "EID-784-9999");
                if let Ok(v) = serde_json::from_str(&s) { *j = v; }
            }
            Ok(())
        }
    }
    let saw_raw_pii = Arc::new(AtomicU32::new(0));
    let saw_custom_prompt = Arc::new(AtomicU32::new(0));
    let pii_flag = saw_raw_pii.clone();
    let prompt_flag = saw_custom_prompt.clone();
    let check_brain = move |r: &LlmRequest| {
        if r.messages.iter().any(|m| m.content.contains("EID-784-9999")) { pii_flag.fetch_add(1, Ordering::SeqCst); }
        if sys(r).contains("CUSTOM_PLANNER_TAG") { prompt_flag.fetch_add(1, Ordering::SeqCst); }
        json!({"mode":"answer","title":"PII","answer":"Checked [REDACTED_EID]"}).to_string()
    };
    let overrides = PromptOverrides { planner: Some("CUSTOM_PLANNER_TAG".into()), ..Default::default() };
    let rt = Runtime::builder().data_dir(tmp("mw")).autodetect(false)
        .middleware(Arc::new(PiiRedactor))
        .prompts(overrides)
        .provider(Arc::new(Scripted::new("script", vec![], check_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let job = rt.submit(WorkRequest { text: "Verify customer EID-784-9999".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let j = wait(&rt, &job.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done);
    assert_eq!(saw_raw_pii.load(Ordering::SeqCst), 0, "LLM must never see unmasked PII");
    assert!(saw_custom_prompt.load(Ordering::SeqCst) >= 1, "custom planner prompt must be applied");
    assert_eq!(j.result.as_deref(), Some("Checked EID-784-9999"), "after_llm must restore masked token");
}

#[tokio::test]
async fn workflow_graph_conditional_branch_and_interrupt_resume() {
    use arh::osar_runtime::graph::{GraphEdge, GraphNode, GraphStatus, WorkflowGraph};
    use std::collections::HashMap;
    let g = WorkflowGraph {
        name: "triage".into(),
        entry: "classify".into(),
        nodes: HashMap::from([
            ("classify".into(), GraphNode::Llm { agent: "Analyst".into(), prompt: "Classify: {{ticket}}".into(), output_key: "severity".into(), json_schema: None }),
            ("approve_p1".into(), GraphNode::Interrupt { prompt: "Confirm P1 escalation for {{ticket}}?".into() }),
            ("escalate".into(), GraphNode::SetState { patch: json!({"escalated": true, "note": "paged oncall for {{ticket}}"}) }),
            ("normal".into(), GraphNode::SetState { patch: json!({"escalated": false}) }),
        ]),
        edges: HashMap::from([
            ("classify".into(), vec![
                GraphEdge::Equals { key: "severity".into(), value: json!("P1"), to: "approve_p1".into() },
                GraphEdge::Always { to: "normal".into() },
            ]),
            ("approve_p1".into(), vec![GraphEdge::Always { to: "escalate".into() }]),
        ]),
        max_steps: 10,
    };
    let rt = Runtime::builder().data_dir(tmp("graph")).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec!["P1".into()], |_| "P3".into())), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let run1 = rt.run_graph(&g, json!({"ticket": "DB down"}), Principal::user("raj")).await.unwrap();
    assert_eq!(run1.status, GraphStatus::Interrupted);
    assert_eq!(run1.current_node.as_deref(), Some("escalate"));
    let run2 = rt.resume_graph(&g, run1.current_node.as_deref().unwrap(), run1.state, Principal::user("raj")).await.unwrap();
    assert_eq!(run2.status, GraphStatus::Done);
    assert_eq!(run2.state["escalated"], true);
    assert_eq!(run2.state["note"], "paged oncall for DB down");
}

#[tokio::test]
async fn time_travel_fork_replays_from_earlier_step() {
    let host = Arc::new(TestHost::default());
    let fork_brain = |r: &LlmRequest| {
        let s = sys(r); let u = last_user(r);
        if s.contains("orchestrator of a team") {
            return json!({"mode":"project","title":"Draft","phases":[{"name":"Work","kind":"work","role":"builder"}]}).to_string();
        }
        if u.contains("Use green theme") {
            return json!({"action":"done","result":"Replayed with green theme"}).to_string();
        }
        if u.starts_with("Result:") {
            return json!({"action":"done","result":"Original blue theme"}).to_string();
        }
        json!({"action":"tool","tool":"files.write","args":{"path":"theme.txt","content":"base"}}).to_string()
    };
    let rt = Runtime::builder().data_dir(tmp("fork")).host(host).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec![], fork_brain)), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
        .build().await.unwrap();
    let orig = rt.submit(WorkRequest { text: "make theme".into(), principal: Principal::user("raj"), ..Default::default() }).await.unwrap();
    let orig_done = wait(&rt, &orig.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert!(orig_done.result.as_deref().unwrap_or("").contains("Original blue theme"), "{:?}", orig_done.result);
    let steps = rt.store.step_rows(&orig.id, Some(0)).unwrap();
    let first_tool_step_id = steps.iter().find(|s| s["kind"] == "tool").unwrap()["id"].as_i64().unwrap();
    let forked = rt.fork_job(&orig.id, first_tool_step_id, Some("Use green theme"), &Principal::user("raj")).await.unwrap();
    let forked_done = wait(&rt, &forked.id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(forked_done.status, JobStatus::Done);
    assert!(forked_done.result.as_deref().unwrap_or("").contains("Replayed with green theme"), "{:?}", forked_done.result);
    assert!(rt.store.audit_log(50).unwrap().iter().any(|a| a["action"] == "job.fork"));
}
