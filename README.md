# ARH — Agentic Recursive Harness

ARH is an open-source **agent harness and terminal coding agent** written in Rust. It wraps any LLM
(cloud API, local model, or your existing Claude Code / Codex / Gemini CLI subscription) with the
loop, tools, context management and self-improvement machinery that turn a model into an agent that
can read code, run commands, edit files and verify its own work.

Its design follows recent harness research: **Microsoft FreeHand** (the best harness for a frontier
model decides the least), **Microsoft SkillOpt** (skills as trainable parameters behind a validation
gate) and **Google RRSI / Harness²** (regularized, overfitting-resistant self-improvement).
ARH runs on **OSAR Runtime**, which provides the LLM gateway, tool/policy gateway, audit log and telemetry.

> **Status: alpha.** ARH has **not yet been scored on an external benchmark** (Terminal-Bench,
> SWE-bench). `arh bench` (default suite) is a synthetic smoke test with a scripted provider, not
> evidence of task performance. Compare harnesses only with the same model, the same tasks and the
> same number of attempts.

---

## Contents

- [Features](#features)
- [How a turn works](#how-a-turn-works)
- [Architecture](#architecture)
- [Install and quick start](#install-and-quick-start)
- [Commands](#commands)
- [Providers and models](#providers-and-models)
- [Self-improvement (SkillOpt + RRSI)](#self-improvement-skillopt--rrsi)
- [Tuning](#tuning)
- [Benchmarking](#benchmarking)
- [Security](#security)
- [Research credits](#research-credits)
- [License](#license)

---

## Features

| Area | What ARH does |
|---|---|
| **Adaptive harness** | Frontier models get a FreeHand-style setup: a short, purely descriptive runtime prompt with no workflow rules and a **lean** tool set (shell + context control). Local/small models get a **core** tool set (7 tools) plus a short checklist, because presets still help weaker models. |
| **Per-message cost** | A greeting or acknowledgement ("hi", "thanks") is sent with a ~30-token prompt and no tool schemas. Any work cue gets the full profile. Measured on a CPU laptop with a 2B local model: "hi" went from 64 s to 9 s. |
| **Model-owned execution** | `shell.exec` with model-chosen timeouts (up to 3600 s), detached `background: true` jobs with a log file, and a stateful shell per session. The model prunes its own context (`context.prune`) and sees a per-turn meter (turns, context size, tokens, cache share, cost, elapsed time). |
| **Coding tools** | Line-numbered `code.read`, exact-match `code.edit` with instant diagnostics, `files.write`, `code.search`, `code.glob`, plus optional web fetch, tasks, memory, and a Code Mode JS/TS sandbox (`code.exec`) in the **full** profile. |
| **Robust loop** | Parallel read-only tool calls, deterministic tool ordering for prompt caching, recovery from malformed tool-call JSON, stuck-loop detection, a runaway turn guard (150/60) that reports "stopped" instead of pretending to be done, and context trimming that never leaves an orphaned tool result. |
| **Local models done right** | Context budget matched to the real Ollama window (and requested via `num_ctx`), reasoning off by default for local thinking models (unbounded thinking can take minutes per turn on a CPU), 30-minute request timeout, native Ollama tool-call format. |
| **Self-improving skills** | Versioned skill files edited in bounded steps. An edit is promoted **only** on measured held-out results, past a noise band and a cost rule; rejected edits are remembered. See [below](#self-improvement-skillopt--rrsi). |
| **Any provider** | Anthropic, OpenAI, Gemini, DeepSeek, Groq, xAI, Mistral, OpenRouter, Together, Fireworks, Ollama (local and cloud), LM Studio, llama.cpp, vLLM and more, plus subscription CLIs. One policy and audit trail for all of them. |
| **Terminal UI** | Full-screen TUI with `/provider` connect flow and `/models` switcher (Ctrl+P), tabs, git-worktree team mode, plan mode, undo/redo with workspace snapshots, approvals, sessions, skins, and Markdown/diff/Mermaid rendering. |
| **Observability** | Every LLM call and tool call is recorded with tokens, cost and latency in a local SQLite store with a tamper-evident audit chain; OpenTelemetry export via OSAR. |
| **Local memory** | Temporal knowledge graph on SQLite (FTS5 + optional Ollama embeddings) for durable facts and preferences. |
| **Headless mode** | `arh serve` exposes an HTTP + SSE API; `arh attach` connects a thin terminal client to it. |

## How a turn works

```
 user message
     │
     ▼
 ① route ─── "hi" / "thanks" ──────────────► ~30-token prompt, no tools, reasoning off
     │ work
     ▼
 ② pick profile ── frontier model ─► LEAN  (shell.exec, context.prune [+ read/edit/write on Windows])
     │            └ local/small   ─► CORE  (shell, read, edit, write, search, glob, prune)
     │            └ ARH_TOOLS=full ─► every registered tool
     ▼
 ③ build prompt ── FreeHand: descriptive only, names exactly the offered tools
     │            └ Structured (small models): + a 5-step "how to work" checklist
     │            + workspace checks (cargo/tsc/pytest/go test) + matching skills
     ▼
 ④ loop  model ⇄ tools   (parallel reads · approvals · meter after every round ·
     │                     context.prune · malformed-call recovery · turn guard)
     ▼
 ⑤ record  tokens, cost, latency, spans, audit entry  →  osar.db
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
│  RUNTIME LAYER    OSAR Runtime (separate repo, sibling checkout)     │
│  LLM gateway (streaming, caching, retries, budgets) · tool & MCP     │
│  gateway · policy & approvals · sandbox · SQLite store · telemetry   │
└──────────────────────────────────────────────────────────────────────┘
```

| Crate | Purpose |
|---|---|
| `arh-core` | Headless traits shared by CLI, desktop and cloud runners |
| `arh-harness` | The agent loop (`run_tool_loop`), tool profiles and per-message routing, FreeHand/structured prompts and meter, workspace tools, shell sessions, snapshots and worktrees, SkillOpt/RRSI skill store and optimizer |
| `arh-memory` | Local temporal knowledge graph (SQLite FTS5 + embeddings + typed edges) |
| `arh-eval` | Eval suites, `real` task benchmark runner, replay worlds, synthetic smoke benchmark |
| `arh-cli` | The `arh` binary: TUI, REPL, one-shot runs and all subcommands |

## Install and quick start

**Requirements:** Rust (stable), Git, and the OSAR Runtime repository checked out **next to** this one:

```
app/
  OSAR Runtime/                 ← https://github.com/Musaid-ai/osar-framework
  Agentic Recursive Harness/    ← this repo
```

```bash
cargo install --path crates/arh-cli      # installs the `arh` binary
arh                                       # open the terminal UI
```

First run inside the TUI:

1. `/provider` → pick a provider → choose how to sign in (API key, an env var it found, your existing CLI subscription login, or a local server).
2. `/models` (or **Ctrl+P**) → pick a model from the providers you connected.
3. Type a task, e.g. `fix the failing test in src/lib.rs`.

One-shot, no TUI:

```bash
arh --provider ollama --model qwen3:8b run "add a README section on configuration"
```

> **Windows:** folder names contain spaces; if your toolchain complains, set
> `$env:CARGO_TARGET_DIR = "$env:USERPROFILE\.cargo-targets\arh"`.

## Commands

### CLI

| Command | What it does |
|---|---|
| `arh` | Full-screen terminal UI (`--plain` for a line REPL) |
| `arh run "<task>"` | Run one task autonomously and exit |
| `arh providers [list\|use <id> [model]\|catalog [preset]\|setup <preset> --key ...]` | List, select, browse or register providers |
| `arh doctor` | Check providers, selected model, tools, skills, probes, memory and audit chain |
| `arh skills [list\|show <id>\|probes]` | Inspect skills and the workspace's verification probes |
| `arh optimize [--dry-run]` | Propose skill edits from recent failures (promotion needs validation; see below) |
| `arh eval run <suite.json>` · `arh eval capture <job>` | Run an eval suite, or turn a past job into an eval case |
| `arh replay export <job>` · `arh replay eval` | Freeze a past job as a replay world; evaluate policies offline |
| `arh bench [--suite real --file tasks.jsonl] [--out report.json]` | `real`: run coding tasks in isolated temp workspaces and check each with its `verify_cmd`. Default: synthetic smoke test |
| `arh memory [add\|search\|profile]` | Local knowledge graph |
| `arh tasks [list\|next\|add\|done <id>\|reset]` | Workspace task list in `.arh/tasks.json` |
| `arh approvals` | List, approve or deny pending policy-gated actions |
| `arh serve` · `arh attach <url>` | Headless HTTP + SSE server, and a terminal client for it |
| `arh skin [name] [--pin] [--calm true\|false]` | Terminal colour themes and Calm Mode |

**Global flags:** `--provider <id>` · `--model <name>` · `--mode auto|freehand|structured` · `-C/--workdir <dir>` · `--data-dir <dir>` (`ARH_HOME`) · `--user <id>` · `--plain`.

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
| System | `/tools` · `/mcp` · `/agents` · `/mode auto\|freehand\|structured` · `/approve` · `/deny` · `/bench` · `/help` · `/quit` |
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
other OpenAI-compatible servers can be added with `arh providers setup`.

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
| `ARH_TOOLS=lean\|core\|full` | Force a tool profile (default: lean for frontier models, core for local/small). Use for A/B runs. |
| `ARH_MAX_TURNS=<n>` | Runaway guard (default 150 frontier / 60 other). |
| `ARH_LOCAL_REASONING=low\|medium\|high` | Let local thinking models think on task turns (default off). |
| `ARH_LOCAL_CONTEXT=<tokens>` (or `OLLAMA_CONTEXT_LENGTH`) | Local context window (default 8192). ARH budgets for it and requests it from Ollama. |
| `ARH_HOME` | Data directory (SQLite store, memory, skills). |
| `ARH_GIT` | Path to `git` if it is not on `PATH`. |

See what ARH sends per turn on each route:
`cargo test -p arh-harness --test prompt_budget -- --nocapture`

## Benchmarking

- **Your own tasks:** `arh bench --suite real --file tasks.jsonl --out report.json`. Each task has a
  `prompt`, fixture `files` or a `repo_dir`, and a `verify_cmd` whose exit code decides pass/fail.
  The report includes pass rate, turns, tool calls, tokens, cost and latency.
- **Fair comparisons:** run the same model and tasks through each harness; vary one thing at a time
  (for example `ARH_TOOLS=lean` vs `ARH_TOOLS=full`) and report several attempts per task.
- **Terminal-Bench / SWE-bench:** not wired up yet; it needs a Harbor agent adapter that runs
  `arh run` inside each task container. Contributions welcome.

## Security

ARH runs commands and edits files **with your user's permissions** inside the working directory.
Actions are classified by risk and can require approval (`/approve`, `/deny`, Ctrl+Y/N); file, web
and tool output is treated as data, not instructions. Run untrusted tasks inside a container or VM.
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
