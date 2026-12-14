//! Per-turn overhead ARH sends before the user's own words (system prompt + tool schemas), per route.
//! Guards the FreeHand budget: lean for frontier models, small for local ones, ~nothing for "hi".
//! Run with output: cargo test -p arh-harness --test prompt_budget -- --nocapture
use arh::arh_harness::{Harness, HarnessMode};
use arh::osar_core::{Agent, Message};

fn agent(provider: &str, model: &str) -> Agent {
    Agent { id: "arh-cli".into(), provider: provider.into(), model: model.into(), tools: vec!["*".into()], ..Default::default() }
}

#[tokio::test]
async fn per_turn_overhead_stays_within_freehand_budgets() {
    if std::env::var("ARH_TOOLS").is_ok() {
        return; // an override changes the profile under test
    }
    let dir = std::env::temp_dir().join(format!("arh_budget_{}", arh::osar_core::new_id("t")));
    let h = Harness::boot(dir, false).await.unwrap();
    let wd = std::env::temp_dir();
    let all = serde_json::to_string(&h.rt.tools.specs()).unwrap().len();
    let cases = [
        // Core set incl. web.fetch + web.search (~+130 tok) and regex/glob search options.
        ("local model, task", agent("ollama", "c5-qwen35-2b:latest"), "fix the failing test in src/lib.rs", 1350usize),
        // Windows adds read/edit/write to the lean set (PowerShell file editing is fragile). The lean
        // set also carries web.fetch, web.search and agent.task (~+250 tok; cached after turn 1).
        ("frontier model, task", agent("anthropic", "claude-opus-5-5"), "fix the failing test in src/lib.rs", if cfg!(windows) { 1200 } else { 850 }),
        ("any model, \"hi\"", agent("ollama", "c5-qwen35-2b:latest"), "hi", 40),
    ];
    println!("before (every turn, every model): {} registered tools, ~{} tok of schemas", h.rt.tools.specs().len(), all / 4);
    for (label, a, msg, budget_tok) in cases {
        let sys = h.build_system_prompt(msg, &a, Some(&wd), HarnessMode::Auto);
        let tools = h.tools_for_message(&a, HarnessMode::Auto, msg, &[Message::user(msg)]);
        let tool_tok = if tools.is_empty() { 0 } else { serde_json::to_string(&tools).unwrap().len() / 4 };
        let total = sys.len() / 4 + tool_tok;
        let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        println!("{label:<22} system ~{:>4} tok + {} tools ~{:>4} tok = ~{total} tok  {names:?}", sys.len() / 4, tools.len(), tool_tok);
        if std::env::var("ARH_SHOW_PROMPT").is_ok() {
            println!("----- {label} -----\n{sys}\n");
        }
        assert!(total <= budget_tok, "{label}: ~{total} tok exceeds budget {budget_tok}\n{sys}");
    }
}
