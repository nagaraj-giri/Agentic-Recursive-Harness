//! # arh-eval — ARH evaluation, dataset regression runner, trace capture, benchmarks & DREAM-RSI replay
//! Runs JSON evaluation suites against live or scripted OSAR runtimes with deterministic assertions
//! (`expect_contains`, `expect_not_contains`, `expect_status`, `max_ms`) and optional LLM-as-judge rubrics.
pub mod bench;
pub mod harbor;
pub mod real_bench;
pub mod replay;

use crate::osar_core::{Ctx, Error, JobStatus, LlmRequest, Message, Principal, Result, WorkRequest};
use crate::osar_runtime::Runtime;
use crate::osar_store::Store;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalSuite {
    pub name: String,
    #[serde(default)] pub agent: Option<String>,
    pub cases: Vec<EvalCase>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EvalCase {
    pub id: String,
    pub prompt: String,
    #[serde(default)] pub agent: Option<String>,
    #[serde(default)] pub expect_contains: Vec<String>,
    #[serde(default)] pub expect_not_contains: Vec<String>,
    #[serde(default)] pub expect_status: Option<String>,
    #[serde(default)] pub judge_rubric: Option<String>,
    #[serde(default)] pub max_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseResult {
    pub id: String,
    pub job_id: String,
    pub passed: bool,
    pub status: String,
    pub ms: u64,
    pub output: String,
    pub failures: Vec<String>,
    #[serde(default)] pub judge_score: Option<f64>,
    #[serde(default)] pub judge_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalReport {
    pub suite: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub pass_rate: f64,
    pub avg_ms: u64,
    pub results: Vec<CaseResult>,
}

/// Capture any historical job from `osar.db` into a reproducible [`EvalCase`] regression fixture.
pub fn capture_job(store: &Store, job_id: &str) -> Result<EvalCase> {
    let job = store.job(job_id)?;
    let snippet: Vec<String> = job.result.as_deref()
        .map(|r| r.lines().filter(|l| !l.trim().is_empty()).take(1).map(|l| l.chars().take(60).collect()).collect())
        .unwrap_or_default();
    Ok(EvalCase {
        id: format!("capture_{}", job.id),
        prompt: job.request,
        agent: None,
        expect_contains: snippet,
        expect_not_contains: vec![],
        expect_status: Some("done".into()),
        judge_rubric: None,
        max_ms: None,
    })
}

/// Run every case in `suite` sequentially against `rt`, scoring deterministic checks and optional LLM-as-judge rubrics.
pub async fn run_suite(rt: &Arc<Runtime>, suite: &EvalSuite, user_id: &str, timeout_secs: u64) -> Result<EvalReport> {
    let mut results = Vec::with_capacity(suite.cases.len());
    for case in &suite.cases {
        let t0 = Instant::now();
        let target_agent = case.agent.clone().or_else(|| suite.agent.clone());
        let job = rt.submit(WorkRequest {
            text: case.prompt.clone(),
            principal: Principal::user(user_id),
            agent: target_agent,
            ..Default::default()
        }).await?;
        let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
        let final_job = loop {
            let j = rt.store.job(&job.id)?;
            if matches!(j.status, JobStatus::Done | JobStatus::Failed | JobStatus::Review | JobStatus::Cancelled | JobStatus::WaitingUser) {
                break j;
            }
            if Instant::now() >= deadline {
                let _ = rt.cancel(&job.id, &Principal::user(user_id)).await;
                break rt.store.job(&job.id)?;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        };
        let ms = t0.elapsed().as_millis() as u64;
        let output = final_job.result.clone().unwrap_or_default();
        let status = final_job.status.as_str().to_string();
        let mut failures = vec![];
        let want_status = case.expect_status.as_deref().unwrap_or("done");
        if status != want_status {
            failures.push(format!("expected status '{want_status}', got '{status}'"));
        }
        for needle in &case.expect_contains {
            if !output.to_lowercase().contains(&needle.to_lowercase()) {
                failures.push(format!("output missing expected substring '{needle}'"));
            }
        }
        for bad in &case.expect_not_contains {
            if output.to_lowercase().contains(&bad.to_lowercase()) {
                failures.push(format!("output contained forbidden substring '{bad}'"));
            }
        }
        if let Some(lim) = case.max_ms {
            if ms > lim { failures.push(format!("latency {ms}ms exceeded max_ms {lim}ms")); }
        }
        let mut judge_score = None;
        let mut judge_reason = None;
        if let Some(rubric) = &case.judge_rubric {
            let reviewer = rt.route("reviewer", None).or_else(|_| rt.orchestrator())?;
            let schema = json!({"type":"object","required":["pass","score","reason"],"properties":{"pass":{"type":"boolean"},"score":{"type":"number"},"reason":{"type":"string"}}});
            let req = LlmRequest {
                messages: vec![
                    Message::system("You are a strict evaluation judge. Grade the agent output against the rubric. Score from 0.0 to 1.0."),
                    Message::user(format!("Prompt:\n{}\n\nRubric:\n{rubric}\n\nAgent Output:\n{output}", case.prompt)),
                ],
                json_schema: Some(schema),
                ..Default::default()
            };
            let cx = Ctx { principal: Principal::user(user_id).as_agent(&reviewer.id), trace_id: format!("eval_{}", case.id), ..Default::default() };
            match rt.llm.chat(&reviewer, req, &cx).await {
                Ok(r) => {
                    let v = r.json.unwrap_or_default();
                    let pass = v["pass"].as_bool().unwrap_or(false);
                    judge_score = v["score"].as_f64();
                    judge_reason = v["reason"].as_str().map(String::from);
                    if !pass { failures.push(format!("judge failed rubric: {}", judge_reason.as_deref().unwrap_or("no reason"))); }
                }
                Err(e) => failures.push(format!("judge error: {e}")),
            }
        }
        results.push(CaseResult {
            id: case.id.clone(),
            job_id: job.id,
            passed: failures.is_empty(),
            status,
            ms,
            output,
            failures,
            judge_score,
            judge_reason,
        });
    }
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = total - passed;
    let avg_ms = if total == 0 { 0 } else { results.iter().map(|r| r.ms).sum::<u64>() / total as u64 };
    let pass_rate = if total == 0 { 1.0 } else { passed as f64 / total as f64 };
    Ok(EvalReport { suite: suite.name.clone(), total, passed, failed, pass_rate, avg_ms, results })
}

pub fn load_suite_file(path: &std::path::Path) -> Result<EvalSuite> {
    let raw = std::fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|e| Error::Invalid(format!("invalid eval suite JSON: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osar_llm::{adapters::Scripted, ProviderConfig};

    #[tokio::test]
    async fn eval_suite_deterministic_judge_and_capture() {
        let dir = std::env::temp_dir().join(format!("osar-eval-{}", crate::osar_core::new_id("t")));
        let rt = Runtime::builder().data_dir(&dir).autodetect(false)
            .provider(Arc::new(Scripted::new("script", vec![], |r| {
                let s = r.messages.first().map(|m| m.content.as_str()).unwrap_or("");
                if s.contains("strict evaluation judge") {
                    return json!({"pass": true, "score": 0.95, "reason": "Accurate and concise"}).to_string();
                }
                if r.messages.iter().any(|m| m.content.contains("capital of UAE")) {
                    return json!({"mode":"answer","title":"UAE","answer":"Abu Dhabi is the capital of the UAE."}).to_string();
                }
                json!({"mode":"answer","title":"Other","answer":"unknown"}).to_string()
            })), ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() })
            .build().await.unwrap();
        let suite = EvalSuite {
            name: "smoke".into(),
            agent: None,
            cases: vec![
                EvalCase { id: "uae".into(), prompt: "What is the capital of UAE?".into(), expect_contains: vec!["Abu Dhabi".into()], expect_not_contains: vec!["error".into()], judge_rubric: Some("Must name Abu Dhabi".into()), ..Default::default() },
                EvalCase { id: "fail_case".into(), prompt: "Something else".into(), expect_contains: vec!["expected-missing".into()], ..Default::default() },
            ],
        };
        let report = run_suite(&rt, &suite, "raj", 15).await.unwrap();
        assert_eq!(report.total, 2);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 1);
        assert_eq!(report.results[0].judge_score, Some(0.95));
        let captured = capture_job(&rt.store, &report.results[0].job_id).unwrap();
        assert_eq!(captured.prompt, "What is the capital of UAE?");
        assert!(captured.expect_contains[0].contains("Abu Dhabi"));
    }
}
