"""Write REPORT.md from results/*/results.jsonl, and copy a redacted snapshot into the ARH repo.

usage: python make_report.py [repo_dir]
"""
import json, os, pathlib, re, shutil, statistics, sys

HERE = pathlib.Path(__file__).parent
RES = HERE / "results"
AED_PER_USD = 3.6725
TOTAL_TASKS = 12
NAMES = {
    "claude-code-sonnet": "Claude Code · Sonnet",
    "antigravity-gemini4-neon": "Antigravity · Gemini 4 Neon (Medium)",
    "ollama-qwen2b": "Ollama · c5-qwen35-2b (local)",
}
HOW = {
    "claude-code-sonnet": "subscription CLI; its own agent edits files",
    "antigravity-gemini4-neon": "subscription CLI; its own agent edits files",
    "ollama-qwen2b": "local model; ARH's own tools do the work",
}


def load():
    out = {}
    for jl in sorted(RES.glob("*/results.jsonl")):
        out[jl.parent.name] = [json.loads(l) for l in jl.read_text(encoding="utf-8").splitlines() if l.strip()]
    return out


def fmt_int(v):
    return "—" if v in (None, "") else f"{int(v):,}"


def report(data):
    L = ["# ARH local benchmark v1", "",
         "12 small coding tasks in 6 categories, run once per model on a Windows PC in host mode with "
         "`arh run --no-persist --auto-approve`. Each task starts from seed files; a separate Python check decides "
         "pass/fail afterwards, and every check fails on the untouched seed files.", ""]
    L += ["## Results by model", "",
          "| Model | How it runs | Passed | Median time (s) | Tokens | ARH tool calls | Cost (AED, API-equivalent) | Status |",
          "|---|---|---|---|---|---|---|---|"]
    for label, rows in data.items():
        passed = sum(r["passed"] for r in rows)
        med = statistics.median(r["wall_s"] for r in rows) if rows else 0
        tok = sum((r.get("input_tokens") or 0) + (r.get("output_tokens") or 0) for r in rows)
        tools = sum(r.get("tool_calls") or 0 for r in rows)
        cost = sum(r.get("cost_usd") or 0 for r in rows) * AED_PER_USD
        status = "complete" if len(rows) >= TOTAL_TASKS else f"running ({len(rows)}/{TOTAL_TASKS} done)"
        L.append(f"| {NAMES.get(label, label)} | {HOW.get(label, '')} | **{passed}/{len(rows)}** | {med:.0f} | {tok:,} | {tools} | {cost:.2f} | {status} |")
    cats = []
    for rows in data.values():
        for r in rows:
            if r["category"] not in cats:
                cats.append(r["category"])
    L += ["", "## Passed by category", "", "| Category | " + " | ".join(NAMES.get(l, l).split(" · ")[0] for l in data) + " |",
          "|---|" + "---|" * len(data)]
    for c in cats:
        cells = []
        for rows in data.values():
            rs = [r for r in rows if r["category"] == c]
            cells.append(f"{sum(r['passed'] for r in rs)}/{len(rs)}" if rs else "—")
        L.append(f"| {c} | " + " | ".join(cells) + " |")
    L += ["", "## Every run", "",
          "| Model | Category | Task | Result | Time (s) | Turns | ARH tool calls | Input tokens | Output tokens | Check |",
          "|---|---|---|---|---|---|---|---|---|---|"]
    for label, rows in data.items():
        for r in rows:
            msg = r["verify_msg"].replace("|", "/")[:90]
            L.append(f"| {NAMES.get(label, label).split(' · ')[0]} | {r['category']} | `{r['task']}` | {'Pass' if r['passed'] else '**Fail**'} | "
                     f"{r['wall_s']:.1f} | {fmt_int(r.get('turns'))} | {fmt_int(r.get('tool_calls'))} | {fmt_int(r.get('input_tokens'))} | {fmt_int(r.get('output_tokens'))} | {msg} |")
    L += ["", "## How to read this", "",
          "- Claude Code and Antigravity are subscription command-line agents. Inside ARH they make the edits with their own built-in tools "
          "(0 ARH tool calls), so their scores mostly measure those agents, not ARH's tool loop.",
          "- Only the local Ollama runs use ARH's own tools end to end. A 2B model is too small for most of these edits: it passed only the two data tasks and otherwise repeated the same failed edit until the time limit.",
          "- Measuring ARH's own loop with a frontier model needs an API-key provider (Anthropic, OpenAI, OpenRouter). That is the next run to do.",
          "- Gemini CLI was dropped: Google has retired it for personal accounts (\"migrate to Antigravity\").",
          "- Each task ran once, so a one-task difference is noise. Cost is the API-equivalent cost each CLI reports, at 3.6725 AED per USD; subscriptions bill the plan, and the local model costs nothing.",
          "- Time limit: 300 s per task; the local model got 150 s after its first task because it was looping. A run stopped at the limit has no turn or token figures.",
          "- SWE-bench and Terminal-Bench are not included: they need Docker or WSL2, which this PC does not have. The Harbor adapter in `harbor/` runs them on a Linux host.",
          "", "## Files", "",
          "- `tasks.py` — the 12 tasks, their seed files and their checks.",
          "- `run_bench.py` — runs one model over the tasks and records each run.",
          "- `results/<model>/results.jsonl` — one row per run.",
          "- `results/<model>/<task>/` — `prompt.txt`, `stdout.txt` (agent output), `stderr.txt` (tool trace), `diff.txt` (what changed), `verify.txt` (check result), `report.json` (ARH run report).",
          "", "## Reproduce", "",
          "```",
          "python run_bench.py claude-code-sonnet cli:claude-code sonnet",
          "python run_bench.py ollama-qwen2b ollama c5-qwen35-2b:latest",
          "python make_report.py",
          "```", ""]
    return "\n".join(L)


REDACT = [(re.compile(re.escape(os.path.expanduser("~")), re.I), "%USERPROFILE%"),
          (re.compile(r"C:\\\\Users\\\\[^\\\\\"]+", re.I), r"%USERPROFILE%"),
          (re.compile(r"C:/Users/[^/\"'\s)]+", re.I), "%USERPROFILE%"),
          (re.compile(r"C:\\Users\\[^\\\"'\s)]+", re.I), r"%USERPROFILE%"),
          (re.compile(r"(sk-[A-Za-z0-9_-]{8})[A-Za-z0-9_-]+"), r"\1…"),
          (re.compile(r"(ghp_|gho_|AKIA)[A-Za-z0-9]{8,}"), "<redacted>")]


def redact(text):
    for rx, rep in REDACT:
        text = rx.sub(rep, text)
    return text


data = load()
md = report(data)
(HERE / "REPORT.md").write_text(md, encoding="utf-8")
print("REPORT.md written:", sum(len(v) for v in data.values()), "runs")

if len(sys.argv) > 1:
    dst = pathlib.Path(sys.argv[1]) / "benchmarks" / "local-v1"
    if dst.exists():
        shutil.rmtree(dst)
    (dst / "results").mkdir(parents=True)
    (dst / "README.md").write_text(md, encoding="utf-8")
    for f in ("tasks.py", "run_bench.py", "build_data.py", "make_report.py"):
        shutil.copy2(HERE / f, dst / f)
    n = 0
    for p in RES.rglob("*"):
        if p.is_dir() or p.name.startswith("console"):
            continue
        rel = p.relative_to(RES)
        if len(rel.parts) > 1 and rel.parts[1] not in {"results.jsonl"} and len(rel.parts) == 3:
            pass
        t = dst / "results" / rel
        t.parent.mkdir(parents=True, exist_ok=True)
        t.write_text(redact(p.read_text(encoding="utf-8", errors="replace")), encoding="utf-8")
        n += 1
    print("copied", n, "result files to", dst)
