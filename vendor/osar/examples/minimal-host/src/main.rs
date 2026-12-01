//! Minimal host: shows how an app plugs into OSAR. ~60 lines.
//! The app keeps its own data (here: an in-memory task list) and tells OSAR how to
//! create items, post replies and which actions agents may use.
//!
//!   cargo run -p minimal-host -- "Write a haiku about Dubai and save it as haiku.txt"
use async_trait::async_trait;
use osar_core::*;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MyApp { tasks: Mutex<Vec<Value>> }

#[async_trait]
impl Host for MyApp {
    fn name(&self) -> &str { "minimal" }
    async fn materialize(&self, job: &Job, _cx: &Ctx) -> Result<JobItems> {
        let mut t = self.tasks.lock().unwrap();
        let id = format!("T{}", t.len() + 1);
        t.push(json!({"id": id, "title": job.title, "subtasks": job.plan.phases.iter().map(|p| p.name.clone()).collect::<Vec<_>>()}));
        println!("📋 created task {id}: {} ({} subtasks)", job.title, job.plan.phases.len());
        Ok(JobItems { job: ItemRef { kind: "task".into(), id, url: None }, phases: vec![], requirement_doc: None })
    }
    async fn sync(&self, job: &Job, items: &JobItems, _cx: &Ctx) -> Result<()> {
        println!("🔄 {} → {} (phase {}/{})", items.job.id, job.status.as_str(), job.current_phase.min(job.plan.phases.len()), job.plan.phases.len()); Ok(())
    }
    async fn write_requirement(&self, _items: &JobItems, md: &str, _cx: &Ctx) -> Result<()> { println!("📄 requirement doc:\n{md}\n"); Ok(()) }
    async fn post(&self, thread: &Thread, text: &str, _m: &[Mention], _cx: &Ctx) -> Result<()> { println!("💬 [{}] {text}", thread.id); Ok(()) }
    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        vec![osar_tools::fn_tool("tasks.list", "List the app's tasks", json!({"type": "object"}), Risk::Read, |_a: Value, _cx: Ctx| async move {
            Ok(ToolResult::ok(json!([]), "no other tasks"))
        })]
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let text = std::env::args().nth(1).unwrap_or_else(|| "What is OSAR in one sentence?".into());
    let rt = osar_runtime::Runtime::builder().data_dir(std::env::temp_dir().join("osar-minimal")).host(Arc::new(MyApp::default())).build().await?;
    let job = rt.submit(WorkRequest { text, principal: Principal::user("me"), origin: Thread { kind: SurfaceKind::Chat, id: "main".into(), parent: None }, ..Default::default() }).await?;
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let j = rt.store.job(&job.id)?;
        if !matches!(j.status, JobStatus::Planning | JobStatus::Running) { println!("status: {} · files in {}", j.status.as_str(), rt.workdir(&job.id).display()); break; }
    }
    rt.tel.flush().await;
    Ok(())
}
