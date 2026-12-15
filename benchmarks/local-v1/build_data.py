"""Combine the per-model results.jsonl files + per-run logs into one dashboard data file {rows, meta}."""
import json, pathlib, sys

SRC = pathlib.Path(sys.argv[1])          # results/ folder
OUT = pathlib.Path(sys.argv[2])
AED_PER_USD = 3.6725                     # AED is pegged to USD at this rate

MODEL_NAMES = {
    "claude-code-sonnet": ("Claude Code · Sonnet", "Subscription CLI (its own agent edits files)"),
    "antigravity-gemini4-neon": ("Antigravity · Gemini 4 Neon (Medium)", "Subscription CLI (its own agent edits files)"),
    "ollama-qwen2b": ("Ollama · c5-qwen35-2b (local)", "Local model; ARH's own tools do the work"),
}


def read(p, limit=None):
    try:
        t = p.read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError:
        return ""
    return t if limit is None or len(t) <= limit else t[-limit:]


rows = []
for jl in sorted(SRC.glob("*/results.jsonl")):
    label = jl.parent.name
    name, how = MODEL_NAMES.get(label, (label, ""))
    for line in jl.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        r = json.loads(line)
        d = jl.parent / r["task"]
        cost = r.get("cost_usd") or 0.0
        rows.append({
            "run": f"{label}/{r['task']}",
            "model": name,
            "how": how,
            "provider": r["provider"],
            "model_id": r["model"],
            "category": r["category"],
            "task": r["task"],
            "prompt": r["prompt"],
            "result": "Pass" if r["passed"] else "Fail",
            "passed": 1 if r["passed"] else 0,
            "status": r["status"],
            "seconds": r["wall_s"],
            "turns": r.get("turns"),
            "arh_tool_calls": r.get("tool_calls"),
            "input_tokens": r.get("input_tokens"),
            "output_tokens": r.get("output_tokens"),
            "cached_tokens": r.get("cached_tokens"),
            "cost_aed": round(cost * AED_PER_USD, 4),
            "mode": r.get("mode"),
            "tool_profile": r.get("tool_profile"),
            "files_changed": r.get("files_changed"),
            "check": r["verify_msg"],
            "final_answer": (r.get("final_text") or "").strip(),
            "error": r.get("error") or "",
            "diff": read(d / "diff.txt", 2500),
            "transcript_tail": read(d / "stdout.txt", 2500),
            "trace_tail": read(d / "stderr.txt", 1500),
        })

here = pathlib.Path(__file__).parent
meta = [
    {"label": "What ran", "value": "12 tasks × 3 models on the user's Windows PC (host mode, arh run --no-persist --auto-approve). Each task starts from seed files; a Python check run afterwards decides pass/fail. Every check fails on the untouched seed files."},
    {"label": "Cost", "value": "API-equivalent cost reported by each CLI, converted at 3.6725 AED per USD. Subscription CLIs bill the plan, not per call. Local Ollama costs nothing."},
    {"label": "Time limit", "value": "Claude Code and Antigravity: 300 s per task. Ollama: 300 s for the first task, 150 s for the rest (it was looping)."},
]
for f in ("tasks.py", "run_bench.py", "build_data.py"):
    p = SRC.parent / f if (SRC.parent / f).exists() else here / f
    if p.exists():
        meta.append({"label": f, "value": p.read_text(encoding="utf-8"), "type": "code", "lang": "python"})

OUT.write_text(json.dumps({"rows": rows, "meta": meta}, ensure_ascii=False), encoding="utf-8")
print(len(rows), "rows ->", OUT, OUT.stat().st_size, "bytes")
