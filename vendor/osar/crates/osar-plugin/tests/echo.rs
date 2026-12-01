use osar_core::{Ctx, LlmRequest, Message, Principal};
use std::sync::Arc;

#[tokio::test]
async fn python_echo_plugin_registers_tool_and_provider() {
    if std::process::Command::new("python3").arg("--version").output().is_err() { eprintln!("python3 missing — skipped"); return; }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let store = Arc::new(osar_store::Store::memory().unwrap());
    let tel = osar_telemetry::Telemetry::disabled();
    let tools = osar_tools::ToolGateway::new(store.clone(), tel.clone());
    let llm = osar_llm::Gateway::new(store, tel);
    let log = osar_plugin::load_all(&dir, &tools, &llm).await;
    assert!(log.iter().any(|l| l.starts_with("echo: 1 tools, 1 providers")), "{log:?}");
    let agent = osar_core::Agent { id: "a".into(), name: "a".into(), tools: vec!["plugin:*".into()], provider: "plugin:echo".into(), enabled: true, ..Default::default() };
    let cx = Ctx { principal: Principal::user("u"), ..Default::default() };
    match tools.call(&agent, "plugin:echo/say", serde_json::json!({"text": "hi"}), &cx).await.unwrap() {
        osar_tools::Outcome::Done { result } => assert_eq!(result.output["text"], "HI"),
        _ => panic!("expected result"),
    }
    let r = llm.chat(&agent, LlmRequest { messages: vec![Message::user("hello")], ..Default::default() }, &cx).await.unwrap();
    assert_eq!(r.text, "ECHO: hello");
}
