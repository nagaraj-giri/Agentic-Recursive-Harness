# ARH — Agent Harness

A Claude-Desktop-style desktop app for AI agents, built in **Rust** on **Tauri 2**, powered by
**OSAR** (OneSpace Agent Runtime) — with **multiple providers and one unified memory**.

Target capabilities (Claude Desktop + Qoder parity):

- Chat with streaming, provider/model switcher, approvals in the UI
- **Proactive** agents (scheduled/event-triggered work)
- **Browser use** and **computer use** tools (approval-gated)
- **Artifacts** panel (live HTML preview, code, markdown, images)
- **One unified memory** across every provider and agent (SQLite FTS; optional Cognee graph)
- Sign in with your **Pro plans via OAuth** (or reuse signed-in CLIs, BYOK keys, local Ollama)

## Architecture

```
┌────────────────────────── arh (Tauri 2, Rust) ──────────────────────────┐
│  WebView2 UI (Claude-style chat · artifacts · memory · settings)        │
│        │ Tauri commands + events (no HTTP needed for the UI)            │
│  ArhHost ── embeds ──► OSAR Runtime (in-process)                        │
│                        ├─ Agent gateway: plan → route → QA → deliver    │
│                        ├─ LLM gateway: OAuth · CLI · BYOK · Ollama      │
│                        ├─ Tool/MCP gateway: files · web · memory ·      │
│                        │   browser · computer (added by ARH)            │
│                        ├─ policy: default-deny · approvals · fencing    │
│                        └─ osar.db: jobs · steps · memory · audit · usage│
└──────────────────────────────────────────────────────────────────────────┘
```

- OSAR is **vendored** into `arh/vendor/osar` (original repo stays untouched) and extended with:
  token streaming, OAuth provider auth, browser/computer tools, scheduler, typed artifacts.
- The UI talks to the runtime through Tauri commands/events; OSAR's HTTP API stays available for
  MCP/external clients.

## Status

- [x] OSAR capability evaluation — see [`osar-eval/REPORT.md`](osar-eval/REPORT.md)
- [x] Vendored OSAR + fixes (Windows plugin stdio, streaming, Ollama think) — 15/15 engine tests
- [x] **Faithful Gemini-prototype UI** (`arh-prototype.tsx` ported to React/Vite/Tailwind): Musaid
      branding, 3-pane shell, sidebar nav, home greeting + prompt tabs, model/effort/approval pills,
      AI chat with thinking traces, artifacts/scheduled/plugins/projects/tasks/sheets views.
      Wired to real streaming chat + providers (5/5 faithful-UI E2E).
- [x] **`arh-memory` engine** (local Rust, Supermemory-inspired): multi-tier nodes (fact/preference/
      episode/profile/shared), temporal graph (`updates`/`extends`/`derives`, `isLatest`, history),
      hybrid retrieval (FTS5 + embeddings + graph), profiles, decay/expiry, reinforcement, namespaces.
- [x] **Neural embedder** (Ollama `nomic-embed-text`, offline hash fallback) — semantic recall verified
      ("which city does Raj live in" → "based in Dubai"). 6/6 async unit tests.
- [x] **Dreaming worker** — async LLM extraction of atomic facts/preferences after each chat, links
      `updates`/`extends` relations, rebuilds the always-on profile. Verified: chat → extracted
      "data engineer at Acme Corp" → profile updated (4/4 dream E2E).
- [x] **Space guard** — task requests from Home (no Space) skip the LLM and offer an inline
      "Move this chat to a Space" card (existing Space or + New space); the move re-links the chat and
      replays the request there. Question-style messages ("how do I add a task…?") are not guarded.
      11/11 `osar-eval/space_guard_e2e.py`, 2/2 unit tests.
- [ ] Reasoning scaffolds (verify/reflect, tool-grounded math, effort routing)
- [ ] Proactivity (scheduler, behavior-based suggestions, post-job reflection)
- [ ] OAuth sign-in; artifact suite Phases B/C (Excalidraw, Perspective, OpenCalc, GenOffice); Yrs co-edit

## Artifact suite (engines chosen by Raj)

| Artifact | Engine | Status |
|---|---|---|
| Charts | Apache ECharts 5.6 (vendored `ui/vendor/echarts.min.js`) | **Phase A done** — `<name>.echarts.json` artifacts render live |
| Design / AI slides | OpenDesign (Apache-2.0, `vendor/opendesign`) | **Phase A done** — `design.list`/`design.ref` tools + Designer agent; `<name>.slides.html` decks preview with keyboard/wheel nav |
| Whiteboard | Excalidraw | Phase B |
| Live dashboards | Perspective + ECharts | Phase B |
| Sheets | OpenCalc (CasualOffice, Rust engine + WASM editor) | Phase C |
| Docs | GenOffice Docs engine → OpenDoc later | Phase C |
| Real .pptx editing | GenOffice Slides engine | Phase C |
| Co-edit, comments, @agent | Yrs (Rust CRDT) + one comment store | Phase D |

Artifact conventions are injected into the planner via `Host::context`; the Designer agent is
seeded at startup. Agent-produced files in a job folder route by type in the Artifacts panel
(`.echarts.json` → ECharts, `.slides.html` → deck viewer, `.html` → sandboxed preview, `.md` →
markdown, `.svg` → image, else source).

## Layout

```
arh/
  src-tauri/      Tauri app crate (Rust)
  ui/             WebView frontend (HTML/CSS/JS, no build step)
  vendor/osar/    vendored OSAR workspace (extended by ARH)
  osar-eval/      evaluation evidence: REPORT.md, live_test.py, plugin_probe.py, home/
```

## Build (this PC)

```bat
set PATH=%LOCALAPPDATA%\Temp\WinGet\BrechtSanders.WinLibs.POSIX.UCRT.16.2.0-14.0.0-r3\extracted\mingw64\bin;%USERPROFILE%\.cargo\bin;%PATH%
cd src-tauri && cargo build
```

See `osar-eval/REPORT.md` for the full evaluation, known OSAR bugs (Windows plugin stdio, policy
test portability, thinking-model handling) and the gap list ARH closes.
