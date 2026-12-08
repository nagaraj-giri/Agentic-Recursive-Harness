# Architecture Snapshot

## Repository Map

| Module | Language | Symbols | Exported |
|--------|----------|---------|----------|
| `arh-memory/src` | rust | 62 | 42 |
| `arh-sandbox/src` | rust | 20 | 14 |
| `osar-eval` | python | 44 | 44 |
| `src-tauri` | rust | 1 | 0 |
| `src-tauri/src` | rust | 330 | 124 |
| `ui` | typescript | 33 | 0 |
| `ui-react` | typescript | 1 | 1 |
| `ui-react/src` | typescript | 305 | 76 |

## Extraction Quality

- Files parsed: **64** / 143 seen (0 file(s) + 10 directory tree(s) skipped by ignore globs)
- Parse errors: 0

## Architecture Pattern

_No specific architecture pattern detected._

## Entry Points

- **main**: `osar-eval/crud_e2e.main` (osar-eval/crud_e2e.py)
- **main**: `osar-eval/dream_e2e.main` (osar-eval/dream_e2e.py)
- **main**: `osar-eval/faithful_e2e.main` (osar-eval/faithful_e2e.py)
- **main**: `osar-eval/live_test.main` (osar-eval/live_test.py)
- **main**: `osar-eval/mem_e2e.main` (osar-eval/mem_e2e.py)
- **main**: `osar-eval/reasoning_e2e.main` (osar-eval/reasoning_e2e.py)
- **main**: `osar-eval/reasoning_e2e_v2.main` (osar-eval/reasoning_e2e_v2.py)
- **main**: `osar-eval/reasoning_eval.main` (osar-eval/reasoning_eval.py)
- **main**: `osar-eval/reasoning_eval_baseline_runner.main` (osar-eval/reasoning_eval_baseline_runner.py)
- **main**: `osar-eval/space_guard_e2e.main` (osar-eval/space_guard_e2e.py)
- **main**: `osar-eval/task_e2e.main` (osar-eval/task_e2e.py)
- **main**: `osar-eval/ui_e2e.main` (osar-eval/ui_e2e.py)
- **main**: `osar-eval/ui_e2e_react.main` (osar-eval/ui_e2e_react.py)
- **main**: `osar-eval/ui_refine_e2e.main` (osar-eval/ui_refine_e2e.py)
- **main**: `src-tauri.main` (src-tauri/build.rs)
- **main**: `src-tauri/src.main` (src-tauri/src/main.rs)

## Dependency Rules

- `src-tauri/src` -> `src-tauri`

## Critical Modules

| Module | Fan-In | Fan-Out | Criticality |
|--------|--------|---------|-------------|
| `src-tauri` | 12 | 0 | high |
| `src-tauri/src` | 0 | 12 | high |

---

*Generated at 2026-12-06T20:52:23Z in 3.015091s. 1228 facts, 75 insights.*
