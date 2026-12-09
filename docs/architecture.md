# Agentic Recursive Harness (ARH) Architecture

## Clean 3-Layer Boundary Contract

1. **OSAR Runtime (`../OSAR Runtime`)** — *Execution plumbing only:*
   - Multi-provider LLM gateway (`osar-llm`): streaming with tool-call deltas (OpenAI, Anthropic, Gemini), `cache_control: ephemeral` prompt caching with cache-read (0.1x) & cache-write (1.25x) pricing, HTTP 429 `Retry-After` honoring, Gemini JSON Schema sanitization, BYOK OS keychain, budgets, fallback.
   - Tool & MCP gateway (`osar-tools`) + default-deny policy (`osar-policy`) + taint tracking.
   - Pure-Rust Boa JS/TS Code Mode VM & OpenSandbox client (`osar-sandbox`).
   - Supervised cross-language plugins (`osar-plugin`: `is_alive`, `status_all`, `health_check_and_restart`).
   - Durable SQLite store (`osar-store`) + OpenTelemetry GenAI spans (`osar-telemetry`).

2. **Agentic Recursive Harness (`this repo`)** — *Autonomous intelligence & reliability:*
   - **Unified Agent Loop (`arh_harness::run_tool_loop`)**: shared by `arh-cli` and embedders (`Musaid Coworker`). Supports native tool calling, prompted ```tool_call``` protocol for CLI subscriptions, parallel `Risk::Read` batching, deterministic sorted tool prefixes for prompt caching, stuck-loop circuit breaking, and rich `[meter: ...]` telemetry.
   - **Microsoft FreeHand Discipline (`context.rs`, `workspace_tools.rs`)**: `HarnessMode::Auto` gives frontier models a lean ~160-word prompt, model-chosen dynamic `shell.exec` timeouts (`1..=300s`), self-managed editable `.arh_scratchpad.md`, and model-managed `context.prune`.
   - **Microsoft SkillOpt + Google RRSI (`skill_opt.rs`)**: versioned `SkillStore` updated via atomic edits, temporally annealed edit budgets (`annealed_edit_budget`), overfit/specificity Critic (`critique_patch`), and held-out Pareto validation gates (`evaluate_skill_promotion`).
   - **Google Harness² Open-World Probes (`skill_opt.rs`)**: zero-answer-key local probe detection (`cargo check`, `tsc --noEmit`, `pytest`, `go test`) + instant syntax diagnostics in `code.edit`.
   - **Local Temporal Knowledge Graph (`arh-memory`)**: hybrid FTS5 + Ollama neural embeddings + graph edges bridged into OSAR via `ArhMemoryAdapter`.
   - **Evaluation & DREAM-RSI Replay (`arh-eval`)**: regression suites, frozen `ReplayWorld` Pareto sweeps (`replay.rs`), and reproducible 5-pillar ablation benchmarks (`bench.rs`).

3. **Host Applications (`Musaid Coworker`, custom apps, or `arh-cli`)**:
   - Register domain tools on `rt.tools`, pass a lightweight `ToolHook` into `arh_harness::run_tool_loop`, and render UI/terminal events—zero duplicated loop logic.
