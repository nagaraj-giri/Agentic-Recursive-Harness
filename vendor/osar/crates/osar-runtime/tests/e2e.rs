//! End-to-end: a scripted model drives the full job loop against an in-memory host.
use async_trait::async_trait;
use osar_core::*;
use osar_llm::{adapters::Scripted, ProviderConfig};
use osar_runtime::Runtime;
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
        vec![osar_tools::fn_tool("tasks.delete", "Delete a task", json!({"type":"object","required":["id"],"properties":{"id":{"type":"string"}}}), Risk::Destructive,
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

#[tokio::test]
async fn resumes_after_restart() {
    let dir = tmp("resume");
    let host = Arc::new(TestHost::default());
    let id = {
        let store = Arc::new(osar_store::Store::open(&dir.join("osar.db")).unwrap());
        let rt0 = Runtime::builder().data_dir(&dir).store(store).autodetect(false).background(false).build().await.unwrap();
        let mut job = Job { id: new_id("job"), title: "Resume me".into(), request: "Create a web page for my bakery".into(), principal: Principal::user("raj"),
            origin: Thread::default(), status: JobStatus::Planning, created_at: now_ms(), updated_at: now_ms(), ..Default::default() };
        job.principal.job_id = Some(job.id.clone());
        rt0.store.save_job(&job).unwrap(); job.id
    };
    let rt = rt(&dir, host).await; // background resume picks it up
    let j = wait(&rt, &id, &[JobStatus::Done, JobStatus::Failed]).await;
    assert_eq!(j.status, JobStatus::Done, "{:?}", j.result);
}
