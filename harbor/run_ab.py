"""Paired A/B Harbor Runner for ARH (`mode`, `memory`, `skills`, `tools`).

Runs two matched Harbor evaluations with identical dataset, model, and concurrency,
varying only one ARH harness axis (`--ak ...`), then aggregates Harbor `result.json`
trial outputs into a side-by-side comparison report.

Examples:
    python -m harbor.run_ab -d terminal-bench@2.0 -m anthropic/claude-sonnet-4-5 --axis mode
    python -m harbor.run_ab -d swebench-verified -m openai/gpt-5 --axis skills --n-concurrent 4
    python -m harbor.run_ab -d terminal-bench@2.0 -m anthropic/claude-sonnet-4-5 --axis memory --dry-run
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

AB_AXES: dict[str, tuple[tuple[str, dict[str, str]], tuple[str, dict[str, str]]]] = {
    "mode": (
        ("structured", {"mode": "structured"}),
        ("freehand", {"mode": "freehand"}),
    ),
    "memory": (
        ("memory_off", {"memory": "off", "persist": "true"}),
        ("memory_on", {"memory": "on", "persist": "true"}),
    ),
    "skills": (
        ("baseline_no_skills", {"skills": "off"}),
        ("promoted_skills", {"skills": "on"}),
    ),
    "tools": (
        ("full_tools", {"tools": "full"}),
        ("lean_tools", {"tools": "lean"}),
    ),
}


def build_harbor_cmd(
    dataset: str,
    model: str,
    arm_name: str,
    agent_kwargs: dict[str, str],
    jobs_dir: Path,
    n_concurrent: int = 4,
    n_attempts: int = 1,
    extra_ak: list[str] | None = None,
) -> list[str]:
    cmd = [
        "harbor",
        "run",
        "-d",
        dataset,
        "-m",
        model,
        "-a",
        "harbor.arh_agent:ArhAgent",
        "--jobs-dir",
        str(jobs_dir / arm_name),
        "--n-concurrent",
        str(n_concurrent),
        "--n-attempts",
        str(n_attempts),
    ]
    for k, v in sorted(agent_kwargs.items()):
        cmd.extend(["--ak", f"{k}={v}"])
    for item in extra_ak or []:
        cmd.extend(["--ak", item])
    return cmd


def summarize_harbor_jobs_dir(arm_dir: Path) -> dict[str, Any]:
    """Scan Harbor trial `result.json` files inside `arm_dir` and compute aggregate metrics."""
    trials: dict[str, list[dict[str, Any]]] = {}
    if arm_dir.exists():
        for res_file in arm_dir.rglob("result.json"):
            try:
                data = json.loads(res_file.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError):
                continue
            # Skip top-level job summary files that do not represent an individual task trial
            task_name = data.get("task_name") or data.get("task_id")
            if not task_name:
                continue
            verifier = data.get("verifier_result") or {}
            rewards = verifier.get("rewards") or {}
            reward = rewards.get("reward", data.get("reward", 0.0))
            passed = bool(reward and float(reward) >= 1.0)
            agent_res = data.get("agent_result") or {}
            in_tok = int(agent_res.get("n_input_tokens") or 0)
            cache_tok = int(agent_res.get("n_cache_tokens") or 0)
            out_tok = int(agent_res.get("n_output_tokens") or 0)
            cost = float(agent_res.get("cost_usd") or 0.0)
            trials.setdefault(str(task_name), []).append({
                "passed": passed,
                "tokens": in_tok + out_tok,
                "cache_tokens": cache_tok,
                "input_tokens": in_tok,
                "cost_usd": cost,
            })

    total_tasks = len(trials)
    pass_at_k = sum(1 for runs in trials.values() if any(r["passed"] for r in runs))
    pass_at_1 = sum(1 for runs in trials.values() if runs and runs[0]["passed"])
    all_runs = [r for runs in trials.values() for r in runs]
    n_runs = max(len(all_runs), 1)
    total_in = sum(r["input_tokens"] for r in all_runs)
    total_cache = sum(r["cache_tokens"] for r in all_runs)

    return {
        "total_tasks": total_tasks,
        "passed_at_k": pass_at_k,
        "pass_rate": (pass_at_k / total_tasks) if total_tasks else 0.0,
        "pass_at_1": (pass_at_1 / total_tasks) if total_tasks else 0.0,
        "avg_tokens": sum(r["tokens"] for r in all_runs) / n_runs,
        "cache_share": (total_cache / total_in) if total_in else 0.0,
        "total_cost_usd": sum(r["cost_usd"] for r in all_runs),
        "per_task_passed": {t: any(r["passed"] for r in runs) for t, runs in trials.items()},
    }


def compare_arm_summaries(
    axis: str,
    arm_a_name: str,
    sum_a: dict[str, Any],
    arm_b_name: str,
    sum_b: dict[str, Any],
) -> dict[str, Any]:
    tasks = sorted(set(sum_a["per_task_passed"]) | set(sum_b["per_task_passed"]))
    b_wins = sum(
        1 for t in tasks if sum_b["per_task_passed"].get(t, False) and not sum_a["per_task_passed"].get(t, False)
    )
    a_wins = sum(
        1 for t in tasks if sum_a["per_task_passed"].get(t, False) and not sum_b["per_task_passed"].get(t, False)
    )
    ties = len(tasks) - b_wins - a_wins
    return {
        "axis": axis,
        "arm_a": {"name": arm_a_name, **sum_a},
        "arm_b": {"name": arm_b_name, **sum_b},
        "lift_pass_rate_pts": (sum_b["pass_rate"] - sum_a["pass_rate"]) * 100.0,
        "lift_pass_at_1_pts": (sum_b["pass_at_1"] - sum_a["pass_at_1"]) * 100.0,
        "delta_avg_tokens": sum_b["avg_tokens"] - sum_a["avg_tokens"],
        "delta_cost_usd": sum_b["total_cost_usd"] - sum_a["total_cost_usd"],
        "b_wins": b_wins,
        "a_wins": a_wins,
        "ties": ties,
    }


def format_markdown_summary(rep: dict[str, Any]) -> str:
    a = rep["arm_a"]
    b = rep["arm_b"]
    lines = [
        f"### ARH Harbor A/B Report (`axis={rep['axis']}`)",
        "",
        "| Arm | Passed | Pass@k | Pass@1 | Avg Tokens | Cache % | Total Cost |",
        "|---|---:|---:|---:|---:|---:|---:|",
        f"| `{a['name']}` | {a['passed_at_k']}/{a['total_tasks']} | {a['pass_rate']*100:.1f}% | {a['pass_at_1']*100:.1f}% | {a['avg_tokens']:.0f} | {a['cache_share']*100:.0f}% | ${a['total_cost_usd']:.4f} |",
        f"| `{b['name']}` | {b['passed_at_k']}/{b['total_tasks']} | {b['pass_rate']*100:.1f}% | {b['pass_at_1']*100:.1f}% | {b['avg_tokens']:.0f} | {b['cache_share']*100:.0f}% | ${b['total_cost_usd']:.4f} |",
        "",
        (
            f"**Lift (`{b['name']}` - `{a['name']}`):** `{rep['lift_pass_rate_pts']:+.1f}` pts pass@k "
            f"(`{rep['lift_pass_at_1_pts']:+.1f}` pts pass@1) · "
            f"`{rep['delta_avg_tokens']:+.0f}` avg tok · `${rep['delta_cost_usd']:+.4f}` · "
            f"wins `{b['name']}`={rep['b_wins']}, `{a['name']}`={rep['a_wins']}, ties={rep['ties']}"
        ),
    ]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run paired Harbor A/B benchmarks for ARH.")
    parser.add_argument("-d", "--dataset", default="terminal-bench@2.0", help="Harbor dataset (e.g. terminal-bench@2.0, swebench-verified)")
    parser.add_argument("-m", "--model", required=True, help="Harbor model spec (e.g. anthropic/claude-sonnet-4-5)")
    parser.add_argument("--axis", choices=sorted(AB_AXES.keys()), default="mode", help="A/B axis to evaluate")
    parser.add_argument("--jobs-dir", type=Path, default=Path("harbor_jobs"), help="Output directory for Harbor jobs")
    parser.add_argument("--n-concurrent", type=int, default=4)
    parser.add_argument("--n-attempts", type=int, default=1)
    parser.add_argument("--ak", action="append", default=[], help="Extra `--ak key=value` forwarded to both arms")
    parser.add_argument("--out", type=Path, default=None, help="Optional JSON output report path")
    parser.add_argument("--dry-run", action="store_true", help="Print Harbor commands without running containers")
    args = parser.parse_args(argv)

    (arm_a_name, arm_a_kw), (arm_b_name, arm_b_kw) = AB_AXES[args.axis]
    cmd_a = build_harbor_cmd(args.dataset, args.model, arm_a_name, arm_a_kw, args.jobs_dir, args.n_concurrent, args.n_attempts, args.ak)
    cmd_b = build_harbor_cmd(args.dataset, args.model, arm_b_name, arm_b_kw, args.jobs_dir, args.n_concurrent, args.n_attempts, args.ak)

    if args.dry_run:
        print("Arm A:", " ".join(cmd_a))
        print("Arm B:", " ".join(cmd_b))
        return 0

    for label, cmd in ((arm_a_name, cmd_a), (arm_b_name, cmd_b)):
        print(f"\n>>> Running Harbor arm `{label}`: {' '.join(cmd)}", flush=True)
        rc = subprocess.call(cmd)
        if rc != 0:
            print(f"Harbor arm `{label}` exited with code {rc}", file=sys.stderr)
            return rc

    sum_a = summarize_harbor_jobs_dir(args.jobs_dir / arm_a_name)
    sum_b = summarize_harbor_jobs_dir(args.jobs_dir / arm_b_name)
    rep = compare_arm_summaries(args.axis, arm_a_name, sum_a, arm_b_name, sum_b)
    print("\n" + format_markdown_summary(rep))
    if args.out:
        args.out.write_text(json.dumps(rep, indent=2), encoding="utf-8")
        print(f"\nSaved JSON report to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
