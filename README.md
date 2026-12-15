# ARH — Agentic Recursive Harness

ARH is an open-source **agent harness and terminal coding agent** written in Rust. It wraps any LLM
(cloud API, local model, or your existing Claude Code / Codex / Gemini CLI subscription) with the
loop, tools, context management and self-improvement machinery that turn a model into an agent that
can read code, run commands, edit files and verify its own work.

Its design follows recent harness research: **Microsoft FreeHand** (the best harness for a frontier
model decides the least), **Microsoft SkillOpt** (skills as trainable parameters behind a validation
gate) and **Google RRSI / Harness²** (regularized, overfitting-resistant self-improvement).
ARH is **one standalone Cargo package**: the full **OSAR runtime** (LLM gateway, tool/policy gateway, audit log, telemetry, memory and sandbox) is integrated as internal modules. No private repository, sibling checkout, workspace setup or database is needed — clone, build, run. State **persists automatically** in embedded SQLite (still zero setup — no database server or configuration); `--no-persist` gives a session-only in-memory run.

> **Status: alpha.** ARH has **not yet been scored on an external benchmark** (Terminal-Bench,
> SWE-bench). `arh bench` (default suite) is a synthetic smoke test with a scripted provider, not
> evidence of task performance. Compare harnesses only with the same model, the same tasks and the
> same number of attempts.

---

<p align="center"><img src="docs/images/arh-cli-overview.png" alt="ARH terminal UI — live session view" width="100%"></p>

<p align="center"><img src="docs/images/arh-architecture.svg" alt="ARH and OSAR architecture" width="100%"></p>

## Contents

- [Features](#features)
- [How a turn works](#how-a-turn-works)
- [Architecture](#architecture)
- [Get started](#get-started) (install, connect a model, types of instructions, ways to run)
- [Commands](#commands)
- [Providers and models](#providers-and-models)
- [Self-improvement (SkillOpt + RRSI)](#self-improvement-skillopt--rrsi)
- [Tuning](#tuning)
- [Benchmarking](#benchmarking)
- [Security](#security)
- [Research credits](#research-credits)
- [License](#license)
- [Author, contact and contributions](#author-contact-and-contributions)

---

## Features

| Area | What ARH does |
|---|---|
| **Adaptive harness** | Frontier models get a FreeHand-style setup: a short, purely descriptive runtime prompt with no workflow rules and a **lean** tool set (shell, context control, `web.fetch`, `web.search`, `agent.task` sub-agents). Local/small models get a **core** tool set (shell, read, edit, write, search, glob, web) plus a short checklist, because presets still help weaker models. `ARH_TOOLS=minimal` restores the strict paper setup (shell + context only) for A/B runs. |
| **Per-message cost** | A greeting or acknowledgement ("hi", "thanks") is sent with a ~30-token prompt and no tool schemas. Any work cue gets the full profile. Measured on a CPU laptop with a 2B local model: "hi" went from 64 s to 9 s. |
| **Model-owned execution** | `shell.exec` with model-chosen timeouts (up to 3600 s), detached `background: true` jobs with a log file, and a stateful shell per session. The model prunes its own context (`context.prune`) and sees a per-turn meter (turns, context size, tokens, cache share, cost, elapsed time). |
| **Coding tools** | Line-numbered `code.read`, exact-match `code.edit` with instant diagnostics, `files.write`, ripgrep-style `code.search` (regex, `.gitignore`-aware, globs, context lines, no file cap) and `code.glob` (glob patterns, newest first). Web: `web.search` (DuckDuckGo, or Brave with `BRAVE_API_KEY`) and `web.fetch`. Task-board tools are added while the board is on; memory and a Code Mode JS/TS sandbox (`code.exec`) are in the **full** profile. |
| **Sub-agents** | `agent.task` hands a self-contained sub-task to a sub-agent with its own fresh context (read-only unless `allow_write`); several in one turn run in parallel, and only their reports come back, so exploration doesn't fill the main context. |
| **Streaming and long replies** | The model's reply streams live inside the tool loop (reasoning blocks hidden). Reply budget is per model (32K for Claude 4.x, GPT-5, Gemini 2.5/3; 8K safe default) and steps down automatically if a provider rejects it, so large file writes are not cut off. |
| **Real context windows** | Each model's own window (model catalog, then family, then 128K) drives trimming, the TUI meter and compaction: a summary is prepared at 60% and applied at 85%, and long tasks auto-compact mid-loop with a checkpoint first. |
| **Permissions and hooks** | Per-tool `allow`/`ask`/`deny` rules and `pre_tool`/`post_tool` hooks in `.arh/settings.json` (Claude Code-style). Risky shell commands (`rm -rf`, `git push --force`, `git reset --hard`, `curl … \| sh`, …) ask for approval by default. See [Security](#security). |
| **Robust loop** | Parallel read-only tool calls and sub-agents, deterministic tool ordering for prompt caching, recovery from malformed tool-call JSON, stuck-loop detection, a runaway turn guard (150/60) that reports "stopped" instead of pretending to be done, and context trimming that never leaves an orphaned tool result. |
| **Local models done right** | Context budget matched to the real Ollama window (and requested via `num_ctx`), reasoning off by default for local thinking models (unbounded thinking can take minutes per turn on a CPU), 30-minute request timeout, native Ollama tool-call format. |
| **Self-improving skills** | Versioned skill files edited in bounded steps. An edit is promoted **only** on measured held-out results, past a noise band and a cost rule; rejected edits are remembered. See [below](#self-improvement-skillopt--rrsi). |
| **Any provider** | Anthropic, OpenAI, Gemini, DeepSeek, Groq, xAI, Mistral, OpenRouter, Together, Fireworks, Ollama (local and cloud), LM Studio, llama.cpp, vLLM and more, plus subscription CLIs. One policy and audit trail for all of them. |
| **Terminal UI** | Full-screen TUI with `/provider` connect flow and `/models` switcher (Ctrl+P), tabs, git-worktree team mode, plan mode, undo/redo with workspace snapshots, approvals, sessions, skins, and Markdown/diff/Mermaid rendering. |
| **Observability** | Every LLM call and tool call is recorded with tokens, cost and latency in the runtime store (durable embedded SQLite by default) with a tamper-evident audit chain; OpenTelemetry export via OSAR. |
| **Local memory** | Temporal knowledge graph (hybrid keyword + optional Ollama embeddings) for facts and preferences — durable SQLite FTS5 by default, remembered across restarts. |
| **Zero-setup storage** | No database to install or configure — SQLite is embedded in the binary and state persists automatically. Use `--no-persist` for a forget-on-exit session, or build with `--no-default-features` for a pure in-memory binary. |
| **Headless mode** | `arh serve` exposes an HTTP + SSE API; `arh attach` connects a thin terminal client to it. |

## How a turn works

```
 user message
     │
     ▼
 ① route ─── "hi" / "thanks" ──────────────► ~30-token prompt, no tools, reasoning off
     │ work
     ▼
 ② pick profile ── frontier model ─► LEAN  (shell, prune, web.fetch/search, agent.task [+ read/edit/write on Windows])
     │            └ local/small   ─► CORE  (shell, read, edit, write, search, glob, prune, web.fetch/search)
     │            └ ARH_TOOLS=full ─► every registered tool  · ARH_TOOLS=minimal ─► shell + prune
     ▼
 ③ build prompt ── FreeHand: descriptive only, names exactly the offered tools
     │            └ Structured (small models): + a 5-step "how to work" checklist
     │            + workspace checks (cargo/tsc/pytest/go test) + matching skills
     ▼
 ④ loop  model ⇄ tools   (streamed reply · permission rules + hooks · parallel reads ·
     │                     sub-agents · approvals · meter · context.prune · auto-compaction ·
     │                     malformed-call recovery · turn guard)
     ▼
 ⑤ record  tokens, cost, latency, spans, audit entry  →  runtime store
           (osar.db by default · RAM-only with --no-persist)
```

## Architecture

```
┌──────────────────────────────────────────────────────────────────────┐
│  APP LAYER        arh CLI / TUI  ·  arh serve (HTTP+SSE)  ·  your app │
└───────────────────────────────┬──────────────────────────────────────┘
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│  HARNESS LAYER    ARH (this repo)                                    │
│  tool loop · tool profiles & routing · FreeHand prompts & meter      │
│  workspace tools · SkillOpt/RRSI skill store · probes · memory · eval│
└───────────────────────────────┬──────────────────────────────────────┘
                                ▼
┌──────────────────────────────────────────────────────────────────────┐
│  RUNTIME LAYER    OSAR runtime (integrated modules, same package)    │
│  LLM gateway (streaming, caching, retries, budgets) · tool & MCP     │
│  gateway · policy & approvals · sandbox · store · telemetry          │
│  storage: embedded SQLite (default) · in-memory via --no-persist     │
└──────────────────────────────────────────────────────────────────────┘
```

One package (`arh`), one binary. The former crates are now internal modules:

| Module | Purpose |
|---|---|
| `arh_core` | Headless traits shared by CLI, desktop and cloud runners |
| `arh_harness` | The agent loop (`run_tool_loop`), tool profiles and per-message routing, FreeHand/structured prompts and meter, workspace tools, shell sessions, snapshots and worktrees, SkillOpt/RRSI skill store and optimizer |
| `arh_memory` | Local temporal knowledge graph (hybrid keyword/vector retrieval + typed edges; durable SQLite FTS5 by default, in-memory variant for `--no-persist`) |
| `arh_eval` | Eval suites, `real` task benchmark runner, replay worlds, synthetic smoke benchmark |
| `osar_*` | The integrated OSAR runtime: core types, LLM gateway, tools/MCP, policy, sandbox, store, telemetry, memory, job runtime |
| `src/cli` | The `arh` binary: TUI, REPL, one-shot runs and all subcommands |

## Get started

ARH is self-contained: clone this repository once, then build the CLI. No other repository,
runtime installation or database is required.

```bash
git clone https://github.com/nagaraj-giri/Agentic-Recursive-Harness.git
cd Agentic-Recursive-Harness
cargo build --release --locked
```

Run `target/release/arh` (Windows: `target/release/arh.exe`). After a verified release and lockfile are published, install from Git with:

```bash
cargo install --git https://github.com/nagaraj-giri/Agentic-Recursive-Harness --locked
```



### 1. Prerequisites

| Need | Windows | macOS | Linux |
|---|---|---|---|
| Rust 1.82+ | [rustup-init.exe](https://rustup.rs) | `curl https://sh.rustup.rs -sSf \| sh` | `curl https://sh.rustup.rs -sSf \| sh` |
| C/C++ build tools (linker; a C compiler is additionally needed only for the optional `sqlite` feature) | Visual Studio Build Tools, workload "Desktop development with C++" | `xcode-select --install` | `sudo apt install build-essential pkg-config` (or your distro's equivalent) |
| Git | [git-scm.com](https://git-scm.com) | included with Xcode tools | `sudo apt install git` |
| A model (any one) | an API key, [Ollama](https://ollama.com), or a vendor CLI you already use (Claude Code, Codex, Gemini CLI, Qwen Code) | same | same |

### 2. Install

**Option A: install from source (recommended).** Puts `arh` on your PATH (`~/.cargo/bin`).

```bash
git clone https://github.com/nagaraj-giri/Agentic-Recursive-Harness.git
cd Agentic-Recursive-Harness
cargo install --path .
arh doctor
```

**Option B: build without installing.** The binary lands in `target/release/arh` (`arh.exe` on Windows).

```bash
cargo build --release
./target/release/arh doctor
```

**Option C: run straight from the source tree** (slower start, good while developing ARH itself).

```bash
cargo run --              # terminal UI
cargo run -- run "hi"     # one-shot
```

**Update:** `git pull`, then `cargo install --path . --force`.
If Windows says "Access is denied" while replacing `arh.exe`, close running `arh` sessions first.
**Uninstall:** `cargo uninstall arh`, then delete the data folder shown by `arh doctor`.

#### Storage: automatic persistence, zero setup

SQLite is **embedded in the binary** — there is no database server to install, configure or
migrate. On first run ARH creates `osar.db` (runtime state) and `memory.db` (memory graph) in the
data directory, and everything you do is remembered across restarts: jobs resume, facts and
preferences survive, provider setup sticks. Skills, terminal preferences and replay worlds are
plain files in the same directory.

Want a forget-on-exit session (nothing kept, e.g. for a quick demo or a shared machine)?

```bash
arh --no-persist        # state + memory live in RAM only for this session
```

Want a binary with no SQLite at all (smaller, pure Rust)?

```bash
cargo build --release --no-default-features   # persistence falls back to in-memory automatically
```

> Prebuilt binaries are not published yet. If your toolchain trips over the spaces in the folder
> names, set a spaceless target dir: `export CARGO_TARGET_DIR=~/.cargo-targets/arh`
> (PowerShell: `$env:CARGO_TARGET_DIR = "$env:USERPROFILE\.cargo-targets\arh"`).

### 3. Connect a model

Pick whichever you have. In the TUI, `/provider` walks you through all three.

| You have | Do this |
|---|---|
| **An API key** (Anthropic, OpenAI, Gemini, OpenRouter, DeepSeek, Groq, …) | `arh` → `/provider` → choose the provider → **API key** → paste. Or set the usual env var (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, …) and pick **Use $VAR**. CLI: `arh providers setup openai --key sk-...` |
| **A local model** | Install [Ollama](https://ollama.com), run `ollama pull qwen3:8b`; ARH finds it automatically. CLI: `arh providers use ollama qwen3:8b` |
| **A subscription CLI** (Claude Pro/Max, ChatGPT Plus/Pro, Google account) | Install and sign in to that vendor's CLI (`claude`, `codex`, `gemini`), then `/provider` → the vendor → **subscription**. ARH reuses that login. |

Then pick the model: `/models` or **Ctrl+P**. `arh doctor` confirms what is selected.

### 4. Give it instructions

ARH reads each message and decides how much machinery it needs. You can steer it with these forms:

| Type of instruction | Example | What ARH does |
|---|---|---|
| **Chat / acknowledgement** | `hi` · `thanks, that's great` | Answers directly with a tiny prompt and no tools (fast, near-zero cost). |
| **Question about the code** | `where is the retry logic?` · `explain src/lib.rs` | Searches and reads files, then answers with file/line references. |
| **Change request** | `rename parse_cfg to parse_config everywhere` | Reads, edits with exact diffs, then runs the project's build/tests to prove it works. |
| **Run and fix** | `run the tests and fix what fails` | Runs commands (long ones in the background), reads output, iterates until green or blocked. |
| **Goal (keeps going)** | `/goal make cargo clippy pass with no warnings` | Works autonomously until the workspace checks pass. |
| **Plan first (read-only)** | `/plan migrate the store from JSON to SQLite` | Inspects only; no writes or commands, and returns a step-by-step plan. |
| **With file context** | `review @src/loop.rs for race conditions` | Attaches the file to your message (type `@` to pick). |
| **Side question** | `/btw what does "idempotent" mean?` | Answers outside the main conversation, so the task context stays clean. |
| **Big task, split up** | `/prd docs/spec.md` then `/next` | Breaks a spec into dependency-ordered tasks and works through them. |
| **Parallel team** | `/teamwork add OAuth login` | Architect, Builder and Reviewer tabs, each in its own git worktree. |

Tips: say what "done" means (`...and the tests pass`), name files when you know them, and use
`/undo` if a turn went the wrong way. Actions that need approval pause until you press **Ctrl+Y** (approve) or **Ctrl+N** (deny).

### 5. Ways to run ARH

| Mode | Command | Use it for |
|---|---|---|
| Terminal UI | `arh` | Day-to-day work: tabs, approvals, model picker, undo |
| Plain REPL | `arh --plain` | Basic terminals, screen readers, logging a session |
| One-shot | `arh run "<task>"` | Scripts and CI: prints the answer, exit code 0 on success, 1 on error |
| Headless server | `arh serve` + `arh attach http://127.0.0.1:4096` | Run on one machine, drive it from another terminal |
| Different folder | `arh -C path/to/repo run "<task>"` | Work on a repo without `cd` |
| Benchmarks | `arh bench --suite real --file tasks.jsonl` | Measure pass rate, cost and latency on your own tasks |

## Commands

### CLI

| Command | What it does |
|---|---|
| `arh` | Full-screen terminal UI (`--plain` for a line REPL) |
| `arh run ["<task>"] [-f file] [--report out.json] [--auto-approve]` | Run one task autonomously and exit (`--no-skills` for baseline A/B runs) |
| `arh providers [list\|use <id> [model]\|catalog [preset]\|setup <preset> --key ...]` | List, select, browse or register providers |
| `arh doctor` | Check providers, selected model, tools, skills, probes, memory and audit chain |
| `arh skills [list\|show <id>\|probes]` | Inspect skills and the workspace's verification probes |
| `arh optimize [--dry-run]` | Propose skill edits from recent failures (promotion needs validation; see below) |
| `arh eval run <suite.json>` · `arh eval capture <job>` | Run an eval suite, or turn a past job into an eval case |
| `arh replay export <job>` · `arh replay eval` | Freeze a past job as a replay world; evaluate policies offline |
| `arh bench [--suite real\|ab --ab mode\|memory\|skills\|tools] [--file tasks.jsonl] [--attempts k] [--out report.json]` | `real`: run ARH, Terminal-Bench, or SWE-bench tasks (host or `--sandbox docker\|opensandbox`); `ab`: paired A/B lift (`pass@1`, `pass@k`, tokens, cost). Default: synthetic smoke test |
| `arh memory [add\|search\|profile\|list\|show\|confirm\|dispute\|correct]` | Local knowledge graph. Relevant memories are attached to each task message automatically |
| `arh memory links [--accept 1,2\|all] [--reject N]` | Review proposed duplicate merges and same-entity links; nothing changes until you accept |
| `arh memory impact [--json]` | Success rate of task runs with vs without recalled memory |
| `arh learn [add\|list\|confirm\|reject\|signal\|promote]` | Learned lessons: weighted signals, confidence lifecycle, promotion to memory |
| `arh tasks [list\|next\|add\|done <id>\|reset]` | Workspace task list in `.arh/tasks.json` |
| `arh approvals` | List, approve or deny pending policy-gated actions |
| `arh serve` · `arh attach <url>` | Headless HTTP + SSE server, and a terminal client for it |
| `arh skin [name] [--pin] [--calm true\|false]` | Terminal colour themes and Calm Mode |

**Global flags:** `--provider <id>` · `--model <name>` · `--mode auto|freehand|structured` · `--sandbox host|docker|opensandbox` · `--sandbox-image <img >` · `--sandbox-network <bridge|none|host>` · `-C/--workdir <dir>` · `--data-dir <dir>` (`ARH_HOME`) · `--user <id>` · `--plain` · `--no-persist` (session-only in-memory state; persistence is on by default).

### Terminal UI: slash commands

| Group | Commands |
|---|---|
| Models | `/provider [id]` connect a provider · `/models [search]` switch model (Ctrl+P) · `/model [id]` show or set |
| Work modes | `/goal <objective>` run until checks pass · `/plan` read-only planning · `/boost <task>` deep multi-angle pass · `/grill-me <topic>` requirements interview · `/btw <question>` side question outside the main history |
| Code | `/diff` · `/review` · `/undo` · `/redo` · `/init` (generate ARH.md/AGENTS.md) · `/worktree [list\|diff\|merge\|clean]` · `/teamwork <goal>` (Architect/Builder/Reviewer tabs in git worktrees) |
| Tasks | `/tasks` · `/prd <file\|brief>` (break a PRD into tasks) · `/next` · `/schedule [every] 5m <prompt>` |
| Context & cost | `/context` · `/compact [focus]` · `/cost` (tokens, cache %, spend, latency) · `/clear` |
| Knowledge | `/memory [query\|add <text>]` · `/learn <rule>` · `/skills` · `/probes` · `/optimize [dry-run]` |
| Sessions | `/sessions [save\|resume\|delete <tag>]` · `/export [path]` · `/search <query>` · `/copy [last\|code]` · `/tab [new\|next\|close\|<name>]` |
| System | `/tools` · `/mcp` · `/agents` · `/mode auto\|freehand\|structured` · `/sandbox [host\|docker\|opensandbox] [image]` · `/approve` · `/deny` · `/bench` · `/help` · `/quit` |
| Look | `/layout minimal\|studio` · `/view live\|table\|board\|gallery` · `/skin` · `/calm` · `/demo` |

### Terminal UI: keys

| Key | Action |
|---|---|
| Ctrl+P | Switch model |
| Ctrl+K | Skin picker |
| Ctrl+B | Toggle Studio layout (tabs + inspector) |
| Ctrl+T / Ctrl+Tab / Ctrl+W | New tab / next tab / close tab |
| Ctrl+Y / Ctrl+N | Approve / deny the next pending action |
| Alt+1..4 | Live / Table / Board / Gallery view |
| ↓ / ↑, Enter (empty prompt) | Pick a recent chat on the home screen or in Table / Board / Gallery, then open it and keep chatting |
| Ctrl+← | All saved chats |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo (input, or last turn when the input is empty) |
| Ctrl+L / Ctrl+U | Clear the feed / clear the input |
| Ctrl+C / Ctrl+Q | Copy selection (or quit) / quit |
| `@path` | Attach a workspace file to your message |

## Providers and models

Connect with `/provider` in the TUI or `arh providers setup <preset> --key <key>`. API keys are
stored in the OS keychain (Windows Credential Manager, macOS Keychain; a user-only file elsewhere),
never in config, logs or traces. Standard env vars (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`,
`GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `OLLAMA_API_KEY`, …) are picked up automatically.

Subscription logins are reused from each vendor's own CLI when installed: Claude Code (`claude`),
Codex (`codex`), Gemini CLI (`gemini`), Qwen Code (`qwen`), Kimi CLI (`kimi`), Antigravity (`agy`).
Ollama, LM Studio, llama.cpp, vLLM and Jan are auto-detected on their default ports; LocalAI and
other OpenAI-compatible servers can be added with `arh providers setup`. To see what a connected provider offers, run `arh providers models <id>` (for example `arh providers models cli:antigravity`); `/models` in the TUI shows the same list and remembers it between runs.

ARH never falls back silently to a different provider than the one you selected.

## Self-improvement (SkillOpt + RRSI)

Skills are short, versioned Markdown rule sets injected into the prompt when a task matches their triggers.

| Step | Rule |
|---|---|
| Propose | `arh optimize` turns recent failure traces into a candidate patch of bounded add/replace/delete edits (annealed edit budget). Edits rejected before are never proposed again. |
| Screen | A critic rejects patches that leak task names, paths, IDs or answers, add bloat, or exceed the edit budget, before any validation compute is spent. |
| Validate | A patch is promoted only from **measured** held-out pass rates of the frozen target model, baseline vs candidate, at least 5 cases each (`apply_validated_patch`). |
| Gate | The gain must exceed a noise band `max(0.05, 1/n)`; extra cost is allowed only in proportion to the gain; inside the band a candidate wins only by cutting cost. Regressions are rejected. |
| Fit | Skills that mention tools the current profile doesn't offer are not injected. |

`arh optimize` therefore **proposes**; it does not promote on its own. Wire it to `arh eval`/`arh bench --suite real` results to close the loop.

## Tuning

| Variable | Effect |
|---|---|
| `ARH_TOOLS=lean\|core\|full\|minimal` | Force a tool profile (default: lean for frontier models, core for local/small; `minimal` = shell + context only). Use for A/B runs. |
| `ARH_MAX_OUTPUT=<tokens>` | Reply budget per model turn (default per model: 32K for Claude 4.x / GPT-5 / Gemini 2.5+, 8K otherwise, half the window for local). |
| `ARH_CONTEXT=<tokens>` | Override the cloud model's context window (default: model catalog, then model family, then 128K). |
| `ARH_WORKING_CONTEXT=<tokens>` | Cap for the working context used for compaction (default 200K, so 1M-token models don't run every turn at full size). |
| `BRAVE_API_KEY` | Use the Brave Search API for `web.search` instead of DuckDuckGo. |
| `ARH_MAX_TURNS=<n>` | Runaway guard (default 150 frontier / 60 other). |
| `ARH_LOCAL_REASONING=low\|medium\|high` | Let local thinking models think on task turns (default off). |
| `ARH_LOCAL_CONTEXT=<tokens>` (or `OLLAMA_CONTEXT_LENGTH`) | Local context window (default 8192). ARH budgets for it and requests it from Ollama. |
| `ARH_MEMORY_RECALL=off` | Stop attaching recalled memories to task messages (default on; chit-chat never gets them). |
| `ARH_MEMORY_BUDGET=<tokens>` | Token budget for recalled memories per message (default 400). |
| `ARH_MEMORY_HOLDOUT=0.1` | Withhold relevant memories on ~10% of task runs, a fair control group for `arh memory impact` (default 0, max 0.5). |
| `ARH_SKILLS=off` | Suppress SkillStore injection for baseline vs SkillOpt-promoted A/B benchmark runs (default on). |
| `ARH_SANDBOX=host\|docker\|opensandbox` | Workspace command execution backend (`host` default; `docker` binds `<workdir>` at `/workspace` in an isolated session container; `opensandbox` uses `OPENSANDBOX_URL`). |
| `ARH_SANDBOX_IMAGE=<image>` | Container image for `docker`/`opensandbox` workspace mode (default `python:3.12-slim`). |
| `ARH_HOME` | Data directory (SQLite state, memory graph, skills, prefs, replay worlds). |
| `ARH_GIT` | Path to `git` if it is not on `PATH`. |

See what ARH sends per turn on each route:
`cargo test --test prompt_budget -- --nocapture`

## Benchmarking

- **Real coding tasks (ARH, Terminal-Bench & SWE-bench JSON/JSONL):**
  `arh bench --suite real --file tasks.jsonl --attempts 3 --out report.json` (add `--sandbox docker` or `--sandbox opensandbox` for isolated container execution, using per-task `docker_image` when present).
- **Paired A/B comparisons:** run the exact same model, tasks and attempt count across two harness arms:
  `arh bench --suite ab --ab mode|memory|skills|tools --file tasks.jsonl --attempts 3 --out ab_report.json`
  (`mode`: `structured` vs `freehand`; `memory`: `memory_off` vs `memory_on`; `skills`: `baseline_no_skills` vs `promoted_skills`; `tools`: `full_tools` vs `lean_tools`).
- **Harbor (Terminal-Bench 2.0 / SWE-bench Verified):** use the built-in `BaseInstalledAgent` adapter in `harbor/`:
  ```bash
  harbor run -d terminal-bench@2.0 -m anthropic/claude-sonnet-4-5 -a harbor.arh_agent:ArhAgent --ak mode=freehand
  python -m harbor.run_ab -d terminal-bench@2.0 -m anthropic/claude-sonnet-4-5 --axis mode
  ```

## Security

By default (`--sandbox host`), ARH runs commands and edits files **with your user's permissions** inside the working directory. Pass `--sandbox docker` (or `/sandbox docker [image]` in the TUI before `/goal`) or `--sandbox opensandbox` to isolate `shell.exec` inside a resource-capped Linux session container with no host environment secrets forwarded.
Actions are classified by risk and can require approval (`/approve`, `/deny`, Ctrl+Y/N); file, web
and tool output is treated as data, not instructions. Run untrusted tasks inside a container or VM.

**Permission rules and hooks.** Put a `settings.json` in `<workspace>/.arh/` (or in your ARH data
folder for all workspaces):

```json
{
  "permissions": {
    "allow": ["shell.exec(cargo *)", "shell.exec(git push --force origin feature-*)"],
    "ask":   ["files.write(*.env)", "web.fetch(*internal*)"],
    "deny":  ["shell.exec(cargo publish*)"]
  },
  "hooks": {
    "pre_tool":  [{"match": "shell.exec", "command": "python .arh/check_cmd.py"}],
    "post_tool": [{"match": "code.edit|files.write", "command": "cargo fmt"}]
  }
}
```

Rules are `tool` or `tool(glob)`, matched against the tool's main argument (command, path, URL or
query); precedence is deny > ask > allow. Without an `allow` rule, risky shell commands (`rm -rf`,
`git push --force`, `git reset --hard`, `git clean -fd`, `drop table`, `curl … | sh`, publishing, …)
always ask. Hooks get the call in `ARH_TOOL_NAME` / `ARH_TOOL_ARGS` and on stdin; a pre-hook that
exits with code 2 blocks the call and its message is shown to the model; post-hook output is added
to the tool result.
Please report vulnerabilities privately to the maintainers rather than in a public issue.

## Research credits

- Microsoft Research, *Freehand: The Bitter Lesson Comes to Agent Harnesses*, arXiv:2612.02442
- Microsoft Research, *SkillOpt: Executive Strategy for Self-Evolving Agent Skills*, arXiv:2605.23904
- Google Cloud AI Research et al., *RRSI: Regularized Recursive Self-Improvement of Agent Harnesses*, arXiv:2609.24972
- Northwestern University & Google Cloud AI Research, *Harness²: Recursive Agent Harnessing for an Open World*, arXiv:2610.14224
- Ideas from Claude Code, OpenCode and the DeepSeek harness

ARH is an independent project and is not affiliated with Microsoft, Google, Anthropic or DeepSeek.

## License

Apache-2.0. See [LICENSE](LICENSE).


## Author, contact and contributions

Created and maintained by **Nagaraj Giri** as a personal open-source project. This is not an official product or endorsement of an employer or organization.

Feature suggestions, bug reports, documentation improvements and code contributions are welcome. Please open a GitHub issue or pull request, or email [nagarajgiri.s@gmail.com](mailto:nagarajgiri.s@gmail.com). For feature proposals, include the use case and expected behavior; for code changes, include tests where practical and explain how you verified them.

## Runtime source and attribution

The OSAR runtime required by ARH is integrated into this package as the `src/osar_*` modules, so public users can build the full harness without access to the original private OSAR repository. The included runtime components retain their Apache-2.0 license notices (see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). The original OSAR repository remains separate and private.
