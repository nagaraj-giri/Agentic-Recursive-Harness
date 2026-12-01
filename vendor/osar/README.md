# OSAR — OneSpace Agent Runtime

One local runtime for AI agents. Three gateways in one process, one SQLite file, OpenTelemetry built in.

```
            your app (Host)                     any OpenAI SDK / MCP client
                  │                                        │
        ┌─────────▼────────────────────────────────────────▼─────────┐
        │  AGENT GATEWAY  plan → route → run phases → QA loop → reply │
        │  TOOL / MCP GATEWAY  host actions · built-ins · MCP · plugins│
        │  LLM GATEWAY  BYOK keys · CLIs · Ollama · fallback · budgets │
        │  policy (default-deny, approvals) · audit (hash chain)      │
        │  telemetry: OTel GenAI spans, per agent / per user, AED cost│
        └──────────────────────────┬──────────────────────────────────┘
                                   │ osar.db (SQLite) · OTLP export (optional)
```

| You want | You get |
|---|---|
| Bring your own key | Anthropic, OpenAI, Gemini, Groq, DeepSeek, Mistral, xAI, OpenRouter, Together, Ollama, LM Studio, any OpenAI-compatible URL. Keys live in the OS keychain. |
| Use your subscription | Claude Code, Codex and Kimi CLIs are detected and used as providers. |
| Agents that do real work | Orchestrator plans phases (requirements → build → QA → deliver), routes them to agents by role/skill, QA failures loop back (max 2). |
| Humans in control | Destructive/external actions and writes after reading untrusted content wait for approval. Agents can ask the user questions. |
| Agents that collaborate | @mentions start jobs; agents hand work to each other with a loop guard (max hops, no ping-pong). |
| Observability | Every agent run, model call, tool call and MCP call is an OTel span with `gen_ai.*` attributes, user and agent ids. Usage + cost (AED) per agent, user, provider, model, tool, day. Prometheus `/metrics`. |
| Plug in anything | MCP servers (stdio), plugins in any language (JSON-RPC over stdio), custom Rust adapters (`Provider`, `Tool`, `Host`, `Memory` traits). |

## Quick start

```sh
cargo install --path crates/osar-cli         # or download a release binary
osar init                                    # creates the data folder, token, config; detects CLIs/Ollama
osar providers add openai --preset openai --key-env OPENAI_API_KEY --budget-aed 100 --default
osar run "Create a one-page website for a bakery in Dubai"
osar usage --group agent                     # cost in AED per agent
osar serve --port 7400                       # local API (token in <data>/token)
```

Data folder: `%LOCALAPPDATA%\osar` (Windows), `~/Library/Application Support/osar` (macOS), `~/.local/share/osar` (Linux). Override with `OSAR_HOME`.

## Embed it in your app

```rust
let rt = osar_runtime::Runtime::builder().host(Arc::new(MyApp::new())).build().await?;
let job = rt.submit(WorkRequest { text: "Plan the Q3 launch".into(), principal: Principal::user("raj"), origin, ..Default::default() }).await?;
let mut events = rt.subscribe();       // live plan updates for your UI
```

Implement [`Host`](crates/osar-core/src/lib.rs) (create task + subtasks, write the requirement doc, post replies, expose your actions as tools). See [`examples/minimal-host`](examples/minimal-host/src/main.rs) — about 60 lines.

## Crates

| Crate | What it does |
|---|---|
| `osar-core` | Types and traits: `Agent`, `Job`, `Plan`, `Provider`, `Tool`, `Host`, `Ctx`, `Principal`; JSON extraction/validation |
| `osar-telemetry` | OTel GenAI spans, redaction, local sink, OTLP/HTTP JSON export |
| `osar-store` | SQLite: agents, providers, prices, jobs, steps, approvals, inbox, usage, spans, audit chain, memory |
| `osar-llm` | LLM gateway: adapters, presets, BYOK keychain, fallback chains, structured output + repair, budgets |
| `osar-policy` | Default-deny tool grants, approvals, hand-off loop guard, untrusted-content fencing |
| `osar-tools` | Tool/MCP gateway: built-ins (files, web, memory), MCP client + server |
| `osar-memory` | `Memory` trait: local full-text or Cognee knowledge graph |
| `osar-plugin` | Plugins in any language (`osar-plugin/1` over stdio) |
| `osar-runtime` | Orchestrator, planner, router, durable job runner, QA loop, approvals, mentions, hand-offs |
| `osar-server` | Local HTTP API, SSE, OpenAI-compatible proxy, MCP over HTTP, `/metrics` |
| `osar-cli` | The `osar` command |

Docs: [architecture](docs/architecture.md) · [HTTP API](docs/api.md) · [providers & BYOK](docs/providers.md) · [telemetry](docs/telemetry.md) · [plugins](docs/plugins.md) · [security](docs/security.md)

## Status

`0.1` — the runtime, gateways, store, API and CLI work and are tested end to end with scripted models. Not yet: streaming tokens, parallel phases, Windows service install, signed releases.

Licence: Apache-2.0.
