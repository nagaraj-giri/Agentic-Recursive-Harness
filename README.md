# ARH — Agentic Recursive Harness

An open-source, model-agnostic **AI Agent Harness & Terminal CLI** built in Rust on top of **[OSAR Runtime](../OSAR%20Runtime)**—synthesizing breakthroughs from **Microsoft FreeHand**, **Microsoft SkillOpt**, **Google RRSI (arXiv:2609.24972)**, **Google Harness² (arXiv:2610.14224)**, **Claude Code**, **OpenCode**, and **DeepSeek Harness**.

---

## Design

> **Benchmark status:** ARH has not yet been scored on an external benchmark (Terminal-Bench, SWE-bench).
> `arh bench` is a synthetic smoke test with a scripted provider, not evidence of task performance.
> Compare harnesses only with the same model, on the same tasks, at the same attempt count.

| Idea | Source | How ARH implements it |
|---|---|---|
| **The harness decides the least** | Microsoft FreeHand (arXiv:2612.02442) | Frontier models get a purely descriptive runtime prompt (no workflow rules, ~150–200 words) and the **lean** tool profile: `shell.exec` + `context.prune` on Linux/macOS (plus read/edit/write on Windows). The model sets its own shell timeouts (up to 3600s) or runs jobs with `background: true`, prunes its own context, and sees a per-turn meter (context, tokens, cache share, cost, time). The turn cap (150) is a runaway guard, not a workflow budget, and hitting it is reported, never presented as done. |
| **Presets are a crutch weaker models still need** | Microsoft FreeHand | Local/small models get the **core** profile (7 tools) and a short "how to work" checklist that only mentions tools actually offered. |
| **Per-message cost** | ARH | Greetings and acknowledgements ("hi", "thanks") go out with a ~30-token prompt and no tool schemas; any work cue gets the full profile. Local thinking models run with reasoning off unless you opt in (see Tuning). |
| **Skills as trainable parameters** | Microsoft SkillOpt (arXiv:2605.23904) | Bounded add/replace/delete edits to versioned skill files. An edit is promoted **only** on measured held-out pass rates of the frozen target model (`apply_validated_patch`), with at least 5 cases per side; rejected edits are remembered and never re-proposed. |
| **Regularized self-improvement** | Google RRSI (arXiv:2609.24972) | Annealed edit budget, a leakage/overfit critic before any validation compute, a noise band (`max(0.05, 1/n)`) so rerun noise is never "improvement", a gain-dependent cost rule, and a within-band rule that only rewards real cost cuts. |
| **Open-world verification** | Google Harness² (arXiv:2610.14224) | Detects the workspace's own checks (`cargo check`, `tsc`, `pytest`, `go test`) and describes them to the model. |
| **Model & CLI portable** | OpenCode, DeepSeek Harness | Anthropic, OpenAI, Gemini, DeepSeek, Groq, xAI, OpenRouter, Ollama, LM Studio, vLLM, and CLI subscriptions (`claude-code`, `codex`, `gemini-cli`, `qwen-code`, `agy`) through one policy and audit trail in **OSAR Runtime**. In the TUI: `/provider` to connect, `/models` (Ctrl+P) to switch. |

## Tuning

| Variable | Effect |
|---|---|
| `ARH_TOOLS=lean\|core\|full` | Force a tool profile (default: lean for frontier models, core for local/small). Use for A/B runs. |
| `ARH_MAX_TURNS=<n>` | Runaway guard (default 150 frontier / 60 other). |
| `ARH_LOCAL_REASONING=low\|medium\|high` | Let local thinking models think on task turns (default off: unbounded thinking on a CPU can take minutes per turn). |
| `ARH_LOCAL_CONTEXT=<tokens>` (or `OLLAMA_CONTEXT_LENGTH`) | Context window for local models (default 8192). ARH both budgets for it and requests it from Ollama (`num_ctx`), so long sessions don't silently lose the system prompt. |

Measure what ARH sends per turn: `cargo test -p arh-harness --test prompt_budget -- --nocapture`.

---

## Clean 3-Layer Stack

```
┌──────────────────────────────────────────────────────────────────────┐
│  APP LAYER      Musaid Coworker (Desktop UI)  │  arh CLI (Terminal)  │
└───────────────────────────────┬──────────────────────────────────────┘
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│  HARNESS LAYER  Agentic Recursive Harness (ARH) — THIS REPO          │
│  • Unified Agent Loop (native + prompted tools, parallel reads)      │
│  • FreeHand Context Engine (adaptive mode, meter, scratchpad, prune) │
│  • Workspace Coding Tools (`shell.exec`, `code.read/edit/search`)    │
│  • RRSI + SkillOpt Self-Evolving `SkillStore` & Harness² Probes      │
│  • Local Temporal Knowledge Graph (`arh-memory`: FTS5 + embeddings)  │
│  • Eval Suites, Ablation Benchmarks & DREAM-RSI Replay (`arh-eval`)  │
└───────────────────────────────┬──────────────────────────────────────┘
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│  RUNTIME LAYER  OSAR Runtime (sibling checkout: `../OSAR Runtime`)   │
│  LLM Gateway (streaming + prompt cache + 429 Retry-After) · Policy   │
│  Tool/MCP Gateway · osar-sandbox · Supervised Plugins · SQLite/OTel  │
└──────────────────────────────────────────────────────────────────────┘
```

## Workspace Crates

| Crate | Purpose |
|---|---|
| `arh-core` | Headless traits (`EventSink`, `NullSink`, `SpaceStore`) for CLI, desktop, and cloud runners |
| `arh-memory` | Local-first temporal knowledge graph on SQLite (FTS5 + Ollama neural embeddings + `updates`/`extends`/`derives` edges) |
| `arh-harness` | Unified tool loop (`run_tool_loop`), FreeHand adaptive mode & meter, `workspace_tools`, `skill_opt` (SkillOpt + RRSI + Harness²), prompted tool protocol, Code Mode wiring |
| `arh-eval` | Deterministic + LLM-as-judge eval runner, DREAM-RSI offline replay (`replay.rs`), and 5-pillar reproducible ablation benchmark suite (`bench.rs`) |
| `arh-cli` | The `arh` terminal binary (`arh`, `arh run`, `arh bench`, `arh skills`, `arh eval`, `arh replay`, `arh memory`, `arh doctor`) |

## Quick Start

Checkout `OSAR Runtime` as a sibling folder alongside `Agentic Recursive Harness`:

```
app/
  OSAR Runtime/
  Agentic Recursive Harness/
```

Run tests and the synthetic smoke benchmark:

```bash
cargo test --workspace
cargo run -p arh-cli -- bench
cargo run -p arh-cli -- doctor
cargo run -p arh-cli -- skills list
cargo run -p arh-cli --            # interactive terminal REPL
cargo run -p arh-cli -- run "Audit this repo and fix any warnings"
```

> **Windows (GNU toolchain):** Because folder names contain spaces, set a spaceless target directory:
> `$env:CARGO_TARGET_DIR = "$env:USERPROFILE\.cargo-targets\arh"`

## License

Apache-2.0
