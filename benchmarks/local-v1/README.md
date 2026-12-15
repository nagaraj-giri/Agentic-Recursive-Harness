# ARH local benchmark v1

12 small coding tasks in 6 categories, run once per model on a Windows PC in host mode with `arh run --no-persist --auto-approve`. Each task starts from seed files; a separate Python check decides pass/fail afterwards, and every check fails on the untouched seed files.

## Results by model

| Model | How it runs | Passed | Median time (s) | Tokens | ARH tool calls | Cost (AED, API-equivalent) | Status |
|---|---|---|---|---|---|---|---|
| Antigravity · Gemini 4 Neon (Medium) | subscription CLI; its own agent edits files | **11/12** | 39 | 289,205 | 0 | 0.00 | complete |
| Claude Code · Sonnet | subscription CLI; its own agent edits files | **12/12** | 43 | 3,940,612 | 0 | 18.21 | complete |
| Ollama · c5-qwen35-2b (local) | local model; ARH's own tools do the work | **2/12** | 150 | 5,402 | 2 | 0.00 | complete |

## Passed by category

| Category | Antigravity | Claude Code | Ollama |
|---|---|---|---|
| Config edit | 1/2 | 2/2 | 0/2 |
| Bug fix | 3/3 | 3/3 | 0/3 |
| Multi-file refactor | 2/2 | 2/2 | 0/2 |
| New feature | 2/2 | 2/2 | 0/2 |
| Data processing | 2/2 | 2/2 | 2/2 |
| File operations | 1/1 | 1/1 | 0/1 |

## Every run

| Model | Category | Task | Result | Time (s) | Turns | ARH tool calls | Input tokens | Output tokens | Check |
|---|---|---|---|---|---|---|---|---|---|
| Antigravity | Config edit | `config-retry` | Pass | 44.8 | 1 | 0 | 20,550 | 544 | ok |
| Antigravity | Config edit | `env-port` | **Fail** | 24.5 | 1 | 0 | 13,785 | 252 | AssertionError: {'PORT': '3000', 'DB_HOST': 'localhost'} |
| Antigravity | Bug fix | `py-mean-bug` | Pass | 57.4 | 1 | 0 | 20,795 | 749 | ok |
| Antigravity | Bug fix | `js-even-sum` | Pass | 137.4 | 1 | 0 | 30,543 | 1,049 | ok |
| Antigravity | Bug fix | `py-mutable-default` | Pass | 46.8 | 1 | 0 | 21,262 | 1,001 | ok |
| Antigravity | Multi-file refactor | `version-bump` | Pass | 36.6 | 1 | 0 | 35,144 | 1,251 | ok |
| Antigravity | Multi-file refactor | `rename-function` | Pass | 47.5 | 1 | 0 | 21,585 | 946 | ok |
| Antigravity | New feature | `slugify` | Pass | 41.9 | 1 | 0 | 23,885 | 1,321 | ok |
| Antigravity | New feature | `cli-name-arg` | Pass | 26.5 | 1 | 0 | 20,906 | 823 | ok |
| Antigravity | Data processing | `csv-summary` | Pass | 20.6 | 1 | 0 | 30,876 | 904 | ok |
| Antigravity | Data processing | `log-errors` | Pass | 31.2 | 1 | 0 | 20,594 | 693 | ok |
| Antigravity | File operations | `organize-files` | Pass | 28.5 | 1 | 0 | 18,930 | 817 | ok |
| Claude Code | Config edit | `config-retry` | Pass | 23.7 | 1 | 0 | 99,417 | 335 | ok |
| Claude Code | Config edit | `env-port` | Pass | 47.5 | 1 | 0 | 118,902 | 463 | ok |
| Claude Code | Bug fix | `py-mean-bug` | Pass | 59.6 | 1 | 0 | 236,457 | 987 | ok |
| Claude Code | Bug fix | `js-even-sum` | Pass | 42.7 | 1 | 0 | 234,718 | 834 | ok |
| Claude Code | Bug fix | `py-mutable-default` | Pass | 59.6 | 1 | 0 | 377,619 | 1,180 | ok |
| Claude Code | Multi-file refactor | `version-bump` | Pass | 29.5 | 1 | 0 | 212,635 | 1,040 | ok |
| Claude Code | Multi-file refactor | `rename-function` | Pass | 44.1 | 1 | 0 | 524,575 | 1,614 | ok |
| Claude Code | New feature | `slugify` | Pass | 60.8 | 1 | 0 | 464,003 | 1,370 | ok |
| Claude Code | New feature | `cli-name-arg` | Pass | 40.0 | 1 | 0 | 327,013 | 939 | ok |
| Claude Code | Data processing | `csv-summary` | Pass | 35.9 | 1 | 0 | 359,364 | 1,061 | ok |
| Claude Code | Data processing | `log-errors` | Pass | 33.6 | 1 | 0 | 166,711 | 566 | ok |
| Claude Code | File operations | `organize-files` | Pass | 53.4 | 1 | 0 | 807,280 | 1,529 | ok |
| Ollama | Config edit | `config-retry` | **Fail** | 300.0 | — | — | — | — | AssertionError: retries=0 |
| Ollama | Config edit | `env-port` | **Fail** | 150.5 | — | — | — | — | AssertionError: {'PORT': '3000', 'DB_HOST': 'localhost'} |
| Ollama | Bug fix | `py-mean-bug` | **Fail** | 150.5 | — | — | — | — | AssertionError: 6.0 |
| Ollama | Bug fix | `js-even-sum` | **Fail** | 150.5 | — | — | — | — | AssertionError: node printed '9' |
| Ollama | Bug fix | `py-mutable-default` | **Fail** | 150.5 | — | — | — | — | AssertionError: state leaks between calls |
| Ollama | Multi-file refactor | `version-bump` | **Fail** | 150.5 | — | — | — | — | AssertionError |
| Ollama | Multi-file refactor | `rename-function` | **Fail** | 150.4 | — | — | — | — | AssertionError: compute_total missing |
| Ollama | New feature | `slugify` | **Fail** | 150.4 | — | — | — | — | NotImplementedError |
| Ollama | New feature | `cli-name-arg` | **Fail** | 150.4 | — | — | — | — | AssertionError: Hello, World |
| Ollama | Data processing | `csv-summary` | Pass | 150.5 | — | — | — | — | ok |
| Ollama | Data processing | `log-errors` | Pass | 121.0 | 3 | 2 | 5,253 | 149 | ok |
| Ollama | File operations | `organize-files` | **Fail** | 150.4 | — | — | — | — | FileNotFoundError: [WinError 3] The system cannot find the path specified: 'docs' |

## How to read this

- Claude Code and Antigravity are subscription command-line agents. Inside ARH they make the edits with their own built-in tools (0 ARH tool calls), so their scores mostly measure those agents, not ARH's tool loop.
- Only the local Ollama runs use ARH's own tools end to end. A 2B model is too small for most of these edits: it passed only the two data tasks and otherwise repeated the same failed edit until the time limit.
- Measuring ARH's own loop with a frontier model needs an API-key provider (Anthropic, OpenAI, OpenRouter). That is the next run to do.
- Gemini CLI was dropped: Google has retired it for personal accounts ("migrate to Antigravity").
- Each task ran once, so a one-task difference is noise. Cost is the API-equivalent cost each CLI reports, at 3.6725 AED per USD; subscriptions bill the plan, and the local model costs nothing.
- Time limit: 300 s per task; the local model got 150 s after its first task because it was looping. A run stopped at the limit has no turn or token figures.
- SWE-bench and Terminal-Bench are not included: they need Docker or WSL2, which this PC does not have. The Harbor adapter in `harbor/` runs them on a Linux host.

## Files

- `tasks.py` — the 12 tasks, their seed files and their checks.
- `run_bench.py` — runs one model over the tasks and records each run.
- `results/<model>/results.jsonl` — one row per run.
- `results/<model>/<task>/` — `prompt.txt`, `stdout.txt` (agent output), `stderr.txt` (tool trace), `diff.txt` (what changed), `verify.txt` (check result), `report.json` (ARH run report).

## Reproduce

```
python run_bench.py claude-code-sonnet cli:claude-code sonnet
python run_bench.py ollama-qwen2b ollama c5-qwen35-2b:latest
python make_report.py
```
