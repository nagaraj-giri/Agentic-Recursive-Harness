use osar_llm::{adapters::Scripted, ProviderConfig};
use osar_runtime::Runtime;
use serde_json::{json, Value};
use std::sync::Arc;

#[tokio::test]
async fn api_auth_jobs_openai_proxy_mcp_and_metrics() {
    let dir = std::env::temp_dir().join(format!("osar-api-{}", osar_core::new_id("t")));
    let rt = Runtime::builder().data_dir(&dir).autodetect(false)
        .provider(Arc::new(Scripted::new("script", vec![], |r| if r.json_schema.is_some() { json!({"mode":"answer","title":"Hi","answer":"hello there"}).to_string() } else { "pong".into() })),
            ProviderConfig { id: "script".into(), kind: "scripted".into(), default_model: "m1".into(), ..Default::default() })
        .build().await.unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, osar_server::router(rt, "tok".into())).await.unwrap() });
    let c = reqwest::Client::new();

    assert_eq!(c.get(format!("{base}/v1/health")).send().await.unwrap().status(), 200);
    assert_eq!(c.get(format!("{base}/v1/agents")).send().await.unwrap().status(), 401);
    let agents: Value = c.get(format!("{base}/v1/agents")).bearer_auth("tok").send().await.unwrap().json().await.unwrap();
    assert_eq!(agents.as_array().unwrap().len(), 4, "default team seeded");

    let job: Value = c.post(format!("{base}/v1/jobs")).bearer_auth("tok").header("x-osar-user", "raj").json(&json!({"text": "say hi"})).send().await.unwrap().json().await.unwrap();
    let id = job["id"].as_str().unwrap().to_string();
    let mut done = Value::Null;
    for _ in 0..100 { let v: Value = c.get(format!("{base}/v1/jobs/{id}")).bearer_auth("tok").send().await.unwrap().json().await.unwrap();
        if v["job"]["status"] == "done" { done = v; break; } tokio::time::sleep(std::time::Duration::from_millis(30)).await; }
    assert_eq!(done["job"]["result"], "hello there");

    let r: Value = c.post(format!("{base}/v1/llm/chat/completions")).bearer_auth("tok").header("x-osar-user", "raj")
        .json(&json!({"model": "script", "messages": [{"role": "user", "content": "ping"}]})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["choices"][0]["message"]["content"], "pong");
    let r: Value = c.post(format!("{base}/v1/llm/chat/completions")).bearer_auth("tok").json(&json!({"model": "agent:Builder", "messages": [{"role": "user", "content": "ping"}]})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["choices"][0]["message"]["content"], "pong");

    let t: Value = c.post(format!("{base}/v1/mcp")).bearer_auth("tok").json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).send().await.unwrap().json().await.unwrap();
    assert!(t["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "memory.search"), "{t}");

    tokio::time::sleep(std::time::Duration::from_millis(1200)).await; // span flush
    let u: Value = c.get(format!("{base}/v1/telemetry/usage?group=user")).bearer_auth("tok").send().await.unwrap().json().await.unwrap();
    assert!(u["rows"].as_array().unwrap().iter().any(|r| r["key"] == "raj"), "{u}");
    let tr: Value = c.get(format!("{base}/v1/telemetry/traces?user=raj")).bearer_auth("tok").send().await.unwrap().json().await.unwrap();
    assert!(!tr.as_array().unwrap().is_empty());
    let m = c.get(format!("{base}/metrics")).bearer_auth("tok").send().await.unwrap().text().await.unwrap();
    assert!(m.contains("osar_calls_total{by=\"user\",key=\"raj\",gateway=\"llm\"}"), "{m}");
}
