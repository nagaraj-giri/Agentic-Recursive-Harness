# Architecture Snapshot

## Repository Map

| Module | Language | Symbols | Exported |
|--------|----------|---------|----------|
| `arh-memory/src` | rust | 38 | 30 |
| `osar-eval` | python | 29 | 29 |
| `src-tauri` | rust | 1 | 0 |
| `src-tauri/src` | rust | 62 | 0 |
| `ui` | typescript | 33 | 0 |
| `ui-react` | typescript | 1 | 1 |
| `ui-react/src` | typescript | 139 | 23 |

## Extraction Quality

- Files parsed: **36** / 83 seen (0 file(s) + 8 directory tree(s) skipped by ignore globs)
- Parse errors: 0

## Architecture Pattern

_No specific architecture pattern detected._

## Entry Points

- **main**: `osar-eval/dream_e2e.main` (osar-eval/dream_e2e.py)
- **main**: `osar-eval/faithful_e2e.main` (osar-eval/faithful_e2e.py)
- **main**: `osar-eval/live_test.main` (osar-eval/live_test.py)
- **main**: `osar-eval/mem_e2e.main` (osar-eval/mem_e2e.py)
- **main**: `osar-eval/reasoning_e2e.main` (osar-eval/reasoning_e2e.py)
- **main**: `osar-eval/reasoning_e2e_v2.main` (osar-eval/reasoning_e2e_v2.py)
- **main**: `osar-eval/task_e2e.main` (osar-eval/task_e2e.py)
- **main**: `osar-eval/ui_e2e.main` (osar-eval/ui_e2e.py)
- **main**: `osar-eval/ui_e2e_react.main` (osar-eval/ui_e2e_react.py)
- **main**: `osar-eval/ui_refine_e2e.main` (osar-eval/ui_refine_e2e.py)
- **main**: `src-tauri.main` (src-tauri/build.rs)
- **main**: `src-tauri/src.main` (src-tauri/src/main.rs)

## Dependency Rules

_No internal dependency rules detected._

## Critical Modules

_No cross-module dependencies detected._

---

*Generated at 2026-12-01T11:34:43Z in 1.032334s. 511 facts, 26 insights.*
