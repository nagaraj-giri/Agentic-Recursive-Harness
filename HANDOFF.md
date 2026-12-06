# ARH — Handoff for any coding agent

Read this first, then `README.md`. Work top to bottom; each item has acceptance tests. Tick items here when done.

## Ground rules
- Windows box. Shell: `cmd` (PowerShell blocks `npm.ps1`). Unset `NODE_ENV` (it is `production` globally).
- Build + run: `powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1 -Run` (UI build + cargo, app starts with CDP on 9223).
- Rust unit tests: same PATH as build.ps1, then `cd src-tauri && cargo test --bin arh <filter>`.
- E2E: `cd osar-eval && set PYTHONIOENCODING=utf-8&& uv run --no-project --with playwright python <file>.py` (app must be running).
  CDP screenshots of the WebView2 window come back blank — assert on DOM (`page.evaluate`, locators), not images.
- UI calls backend via `window.__TAURI__.core.invoke(cmd, args)`; register new commands in `generate_handler![]` in `src-tauri/src/main.rs`.
- Add stable `data-*` hooks for anything an E2E clicks (sidebar and cards repeat the same names).
- Never `confirm()`-free destructive deletes: Space/node deletes use `confirm`; keep that pattern.
- Don't commit unrelated WIP (`arh-memory`, `reasoning.rs` diffs predate this handoff) without the owner's review.

## Done
- [x] Space guard: Home task requests → "Move this chat to a Space" card; move replays in the Space (`space_guard_e2e.py` 11/11).
- [x] Spaces: create/edit/delete (UI `SpaceForm`, `space_save`, `space_delete`).
- [x] Space items (folder/task/doc/sheet nodes): create/edit/delete (`node_save`, `node_delete`, Spaces.tsx menus).
- [x] Space files: add upload/link/folder, remove.

## Backlog (in order)

> **Status 2026-12-02:** #1 and #3 DONE (`osar-eval/crud_e2e.py` 12/12, `space_guard_e2e.py` 11/11).
> Known gaps: chat menu is sidebar-only (not in SpaceView chat list); the Artifacts *view* (`artifactsList` in App.tsx)
> is still mock data — real outputs (with Rename/Delete) live in the right panel. Wire that view to `realArtifacts` next.

### 1. ~~Chat CRUD (UI) — rename, delete, move to/out of Space~~ DONE
- Sidebar + Space chat list: kebab menu per chat → Rename (inline), Move to Space… (list + "No space"), Delete (confirm).
- Delete removes the thread; if it was active, open Home. Move sets `thread.spaceId` (reuse `moveChatToSpace` only when replay is wanted; plain move = no replay).
- Accept: E2E creates chat, renames it, moves it to a temp Space (shows in SpaceView chats), deletes it (gone after reload).

### 2. Chat persistence in backend (fixes silent loss: localStorage keeps only 100 threads)
- New `chats.db` (or table in `spaces.db`): `chat(id, title, space_id, created_at, updated_at)`, `chat_msg(id, chat_id, role, text, meta_json, at)`.
- Commands: `chat_list`, `chat_get`, `chat_save` (upsert thread meta), `chat_msg_append`, `chat_delete`, `chat_rename`, `chat_move`.
- On startup migrate `localStorage['arh.threads.v3']` once into the DB, then stop writing threads to localStorage.
- `space_delete` must set chats' `space_id = NULL` (not delete them).
- Accept: 150 chats survive restart; deleting a Space keeps its chats in Home.

### 3. ~~Artifact CRUD — rename, delete~~ DONE (`artifact_rename`, `artifact_delete`, RightPanel `ArtActions`)
- Commands: `artifact_rename(job_id, path, new_name)`, `artifact_delete(job_id, path)`; both must canonicalize and refuse paths escaping the job folder (copy `read_artifact` checks). Also drop matching `space_file` library refs.
- UI: Artifacts view + right panel item menu → Rename / Delete (confirm). Refresh `realArtifacts`.
- Accept: E2E writes a file into a job dir, renames, deletes; path traversal (`..\\x`) is rejected.

### 4. Chat-driven CRUD inside a Space (replace keyword heuristics with tools)
- Give the chat model a `space.*` tool set when `space_id` is set: `space.list_items`, `space.create_item(kind, title, body?, status?, due?)`,
  `space.update_item(id, fields)`, `space.delete_item(id)` (requires UI approval), `space.find(query)`.
- Keep `try_create_space_tasks` only as an offline fallback when no provider supports tools.
- Docs/sheets: create with body; "add a row to <sheet>" edits CSV body.
- Accept: in a Space, "rename task X to Y", "mark X done", "create a doc called Notes with …", "delete task X" (approval card) all work; same phrases in Home get the Space guard.

### 5. Proactivity (README roadmap)
- Scheduler: `schedule(id, space_id, title, prompt, rule, next_run, enabled, last_run, last_status)`; rule = `daily HH:MM` | `every N m`. Tokio tick 60 s; catch up missed runs on wake (run once, not N times). Wire the existing Scheduled view (currently mock).
- Post-job reflection: on `job.done/failed`, LLM extracts 1–3 lessons → `arh_memory` kind Lesson, retrieved by `reasoning::retrieve_lessons`.
- Accept: schedule "every 1 m" fires a job within 70 s; disabling stops it; lessons appear in memory after a job.

### 6. Signal packs (see chat decision log)
- Pack = connector sync + rules + playbooks + outcome metric. First pack: Gmail (personal). Analysis step has NO tools; every write needs approval.
