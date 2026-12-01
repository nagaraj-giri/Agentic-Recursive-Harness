# OSAR Capability Evaluation — for ARH

- **Date:** 2026-12-01
- **Subject:** `Spacz Agent Farmework Harness` — OSAR (OneSpace Agent Runtime) 0.1.0, Rust workspace, 11 crates
- **Method:** full workspace build + test suite on this PC (windows-gnu), then a live throwaway instance
  (`OSAR_HOME = arh/osar-eval/home`, port 7499) driven through the HTTP API with **real providers**:
  Claude Code CLI (subscription/OAuth), Qwen Code CLI, Ollama (`c5-qwen35-2b`, local CPU).
- **Isolation:** no live app touched (OneSpace port 7311 untouched; separate data folder; no OSAR source modified).

## Verdict

**Build ARH on OSAR.** The harness core is real, not a demo: multi-provider gateway, unified memory,
orchestrator with QA loop, default-deny policy + approvals, durable jobs, audit chain, telemetry —
all verified working end-to-end with live providers, including a real Claude-subscription build job
that planned, wrote, QA-checked and delivered an HTML artifact.

It is **not yet Claude-Desktop-grade** in four areas that ARH must add: token streaming, in-app OAuth
for Pro plans, browser/computer-use tools, and a proactive scheduler. One Windows transport bug
(Python plugins) needs a fix before plugins are usable.

## 1. Test suite (cargo test --workspace)

Cold build: 7m22s. **13 of 14 tests pass.**

| Area | Test | Result |
|---|---|---|
| core | JSON extract + validate | PASS |
| llm | fallback chain + JSON repair + usage accounting | PASS |
| runtime E2E | full job: requirements → build → QA fail → loop back → deliver | PASS |
| runtime E2E | answer mode (no tasks created) | PASS |
| runtime E2E | @mention routing + destructive tool waits for approval + audit | PASS |
| runtime E2E | job resumes after process restart | PASS |
| runtime | acks | PASS |
| server API | auth 401, jobs, OpenAI proxy, agent routing, MCP, usage, traces, Prometheus | PASS |
| store | agents/scopes/audit/memory/usage | PASS |
| telemetry | spans nest + secret redaction | PASS |
| tools | gateway policy/approval/usage + path confinement blocks escape | PASS |
| plugin | Python echo plugin (tool + provider) | PASS but **396s** (see bug B1) |
| policy | rules | **FAIL on Windows** (see B2) |

## 2. Live API checks (real providers) — 17/17 PASS

| Check | Result |
|---|---|
| health (no auth), version/providers/agents/tools | PASS |
| auth enforced (401 without token) | PASS |
| default team seeded (Analyst, Builder, Orchestrator, Reviewer) | PASS |
| providers autodetected: `cli:claude-code`, `cli:qwen-code`, `ollama` | PASS |
| builtin tools: files.list/read/write, memory.save/search, web.fetch | PASS |
| provider test endpoint (ollama) | PASS (reply empty — thinking model, see B3) |
| OpenAI-compatible proxy via ollama | PASS ("PONG") |
| OpenAI proxy via `agent:Builder` (subscription CLI) | PASS ("READY") |
| MCP over HTTP `tools/list` | PASS |
| answer-mode job (subscription): "What is 2+2?" | PASS → done, result "4" |
| project-mode job (subscription): build hello.html | PASS → plan(acceptance criteria) → Build → QA → Deliver |
| artifact written in job workdir | PASS — `hello.html`, h1 "Hello ARH", footer "built by osar" |
| unified memory populated after delivery | PASS |
| telemetry usage per provider | PASS — claude-code: 8 calls / 134,010 in / 2,385 out tok; ollama: 3 calls |
| telemetry traces | PASS — 19 spans |
| audit hash chain | PASS — chain_ok, 4 entries |
| approvals endpoint | PASS |
| SSE live events | PASS — `job.created`, `message` delivered over HTTP (verified with curl capture) |

Notes: `POST /v1/agents` requires a client-generated `id` (CLI generates `agt_…`); without it the
create is rejected. SSE auth accepts `?token=` as documented.

Project job evidence (`job_01a22e34fe45717a953f2964cf5e7cee`): orchestrator produced 4 acceptance
criteria, routed Build→Builder and QA→Reviewer (different agents), QA read the file + listed the
folder and reported per-criterion verdicts **including what it did not check** ("did not run an HTML
validator"), delivery summarized with file list. Full step trail with trace ids.

## 3. Verified strengths

1. **Multi-provider + unified memory is exactly the ARH requirement** — one SQLite store, one memory
   trait (local FTS or Cognee graph), all providers/agents share it. BYOK keys in Windows Credential
   Manager; fallback chains and per-agent/per-provider budgets tested.
2. **Subscription works today** via CLI providers (Claude Code / Qwen Code detected automatically;
   OAuth is handled by the CLI itself). Verified live with Raj's Claude plan.
3. **Real orchestration**, not a chat wrapper: structured plans, acceptance criteria, role routing,
   QA loop-back (max 2), durable resume, hand-off loop guards.
4. **Safety model is substantive**: default-deny tool grants, destructive/external approvals,
   untrusted-content fencing (writes after web reads need approval), path confinement, hash-chained
   audit, secret redaction in telemetry.
5. **Integration surface is ready for a UI**: token-auth HTTP API, SSE events, OpenAI-compatible
   proxy, MCP over HTTP, Prometheus metrics.
6. **Clean extension traits** (`Provider`, `Tool`, `Host`, `Memory`) — ARH can add streaming, OAuth,
   browser/computer tools without forking the architecture.

## 4. Bugs & gaps found

| # | Sev | Finding |
|---|---|---|
| B1 | HIGH | **Python plugin stdio transport on Windows**: echo-plugin handshake took **396s** (should be <1s). Test exe + python child both idle (CPU ~0.05s); the 300s request timeout did not fire while blocked. Same plugin responds instantly via anonymous pipes (probe). Killing the child released the test. Also: plugin child orphaned after test exit (`Box::leak` defeats `kill_on_drop`). Fix transport (sync stdio bridge thread or anonymous pipes) before ARH relies on plugins. |
| B2 | MED | **osar-policy test fails on Windows**: assertion uses Unix path `/opt/attached/f.md`; Windows `is_absolute()` rejects it → Deny. Policy fails **closed** (safe); all Windows-path assertions pass. Test needs platform-conditional paths. |
| B3 | MED | **Thinking models on Ollama**: adapter sends no `think:false`/reasoning control; `c5-qwen35-2b` spends ~40–120s reasoning on trivial prompts (~6 tok/s CPU); provider-test reply came back empty. Default request timeout 180s. ARH should expose thinking toggle + use non-thinking local models for fast chat. |
| G1 | HIGH | **No token streaming** anywhere in osar-llm (README admits it). Claude-style UX needs SSE token streaming — add to gateway + adapters. |
| G2 | HIGH | **No in-app OAuth for Pro plans.** Subscription only via installed, signed-in CLIs. Raj wants OAuth inside ARH (Anthropic Claude Pro/Max device flow, OpenAI device flow, etc.). Build as ARH auth module feeding tokens to providers; keep CLI path as fallback. |
| G3 | MED | **No proactive scheduler.** `SurfaceKind::Schedule/Event` exist and policy hardens unattended runs, but nothing fires jobs on a schedule. ARH adds a scheduler (Qoder-style proactive agents). |
| G4 | MED | **No browser-use / computer-use / shell tools.** Built-ins are files/web.fetch/memory only. Add via `Tool` trait / MCP (Playwright-CDP browser tool; screen+input computer-use tool with approval gating). |
| G5 | LOW | **No typed artifacts** beyond job-workdir files + file list. ARH adds artifact detection/preview panel (HTML live preview, code, markdown, images). |
| G6 | LOW | **CLI providers flatten conversation** to one prompt and run their own internal tool loop inside OSAR's loop → token-heavy (134k input tokens for a tiny job). Fine for tasks; ARH chat should use direct provider calls, jobs for real work. |

## 5. Cost/latency observation

Tiny hello.html project job: 8 Claude Code calls, ~3.2 min wall, 134k input tokens (subscription,
AED 0). Orchestrator/Builder/QA each re-send context through the CLI which adds its own system
prompt + tools. **ARH design rule:** conversational chat → direct provider path (cheap, streamable);
multi-step work → job path (orchestrated, QA'd).

## 6. ARH architecture (decided with Raj)

- **Shell:** Tauri 2 (Rust), WebView2 UI — Claude-Desktop-style look. Feasibility build on
  windows-gnu in progress at time of writing (405-crate tree resolved; `tauri-winres` present).
- **Engine:** OSAR embedded in-process via `Runtime::builder().host(ArhHost)`; UI talks to Tauri
  commands/events (no separate server needed; HTTP API kept for MCP/external clients).
- **Milestone 1:** chat UI + streaming + provider switcher (OAuth + CLI + BYOK + Ollama) + unified
  memory view + artifacts panel + approvals UI.
- **Milestone 2:** browser-use, computer-use, proactive scheduler.

## 6a. Fixes applied in the vendored copy (`arh/vendor/osar`) — verified

Original repo untouched. After fixes: **15/15 tests pass** (`cargo test --workspace --no-fail-fast`).

| Item | Fix | Verification |
|---|---|---|
| B1 plugin stdio | Replaced tokio overlapped named pipes with `std::process` anonymous pipes + reader/writer bridge threads; added `Plugin::shutdown`/`Drop` + `shutdown_all()` registry (no more orphaned children) | echo plugin test: **396s → 0.33s** |
| B2 policy test | Platform-native attached-root path in the test (Unix path kept for non-Windows) | `osar-policy::tests::rules` passes on Windows |
| G1 streaming | `Provider::complete_stream` (default = single-chunk fallback); true SSE streaming for OpenAI-compat + Anthropic; `Gateway::call_stream`/`chat_stream` with budgets + fallback-before-first-chunk; telemetry/usage unchanged | new test `stream_delivers_chunks_and_falls_back_before_first_chunk` passes |
| B3 Ollama thinking | OpenAI-compat endpoint ignores `think:false` and `/no_think` on this model (reasoned until the 300s timeout in the first UI E2E). Added native `/api/chat` path for the ollama preset with `think:false` (stream + non-stream) | direct API: 300s timeout → **1.0s**; UI E2E streams PONG; provider test 6.8s→0.6s |

## 6b. Data wired into the app

The validation instance's data was merged into ARH's app database
(`%APPDATA%/com.raj.arh/osar`): 4 jobs (incl. the `hello.html` build with its workdir artifact),
1 memory entry, 7 audit entries, 17 usage rows — plus the app's own 3 chat usage rows preserved.
SQLite WAL sidecars had to be checkpointed (killed server left data in `osar.db-wal`).
Scripts: `wire_data.py`, `wire_wal_fix.py`. UI E2E (`ui_e2e.py`, Playwright over WebView2 CDP)
verifies streaming chat, wired jobs, sandboxed HTML artifact preview, memory, settings, persistence.

ARH UI bug found & fixed by the E2E: `send()` appended the empty streaming placeholder to the chat
*before* snapshotting history, so the model received a trailing empty assistant turn and replied
with role words ("user") instead of answering. History is now snapshotted first (and empty
messages filtered). E2E must `page.reload()` to pick up edited `ui/` assets (debug builds serve
them from disk, but the running page caches the old JS). Also added a backend per-chat stream
guard (`ACTIVE_CHATS`) so overlapping streams can't interleave into one message.

**Final UI E2E: 19/19 PASS** — streaming chat (ollama, PONG, 62 in/3 out tok), completion meta,
memory add+list, providers table + test (0.6s), 4 wired jobs, artifact chip, sandboxed HTML live
preview, wired memory, artifacts panel open/close, chat persistence across reload.
Screenshots: `arh-ui-initial.png`, `arh-ui-chat.png`, `arh-ui-jobs.png`, `arh-ui-final.png`.

## 7. Reproduce

```bat
:: tests
set PATH=<mingw64\bin>;%USERPROFILE%\.cargo\bin;%PATH%
cargo test --workspace --no-fail-fast -- --skip python_echo   :: in Spacz Agent Farmework Harness

:: live instance (isolated)
target\debug\osar.exe --data-dir arh\osar-eval\home init
target\debug\osar.exe --data-dir arh\osar-eval\home serve --port 7499
set PYTHONUTF8=1
python arh\osar-eval\live_test.py --base http://127.0.0.1:7499 --token-file arh\osar-eval\home\token
```

Artifacts: `live_test.py` (API checks), `plugin_probe.py` (B1 diagnosis), `home/` (throwaway data),
`make_icon.py` (Tauri icon generator).
