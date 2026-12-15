"""Drive `arh run` over TASKS for one model and record everything per run.

usage: python run_bench.py <label> <provider> <model> [task_id ...]
Writes results/<label>/results.jsonl and results/<label>/<task>/{prompt,stdout,stderr,diff,verify}.txt + report.json
"""
import difflib, json, os, shutil, subprocess, sys, tempfile, time, pathlib
from tasks import TASKS

ARH = os.environ.get("ARH_BIN") or os.path.expandvars(r"%USERPROFILE%\.cargo\bin\arh.exe")
TIMEOUT = int(os.environ.get("BENCH_TIMEOUT", "420"))
HERE = pathlib.Path(__file__).parent

label, provider, model = sys.argv[1:4]
only = set(sys.argv[4:])
out_root = HERE / "results" / label
out_root.mkdir(parents=True, exist_ok=True)
rows_path = out_root / "results.jsonl"


def snapshot(d):
    snap = {}
    for p in sorted(pathlib.Path(d).rglob("*")):
        if p.is_file() and "__pycache__" not in p.parts:
            rel = p.relative_to(d).as_posix()
            try:
                snap[rel] = p.read_text(encoding="utf-8")
            except Exception:
                snap[rel] = "<binary>"
    return snap


def diff(a, b):
    out = []
    for f in sorted(set(a) | set(b)):
        if a.get(f) == b.get(f):
            continue
        if f not in b:
            out.append(f"--- deleted: {f}")
            continue
        if f not in a:
            out.append(f"+++ created: {f}")
        out += difflib.unified_diff((a.get(f) or "").splitlines(), b[f].splitlines(), f"a/{f}", f"b/{f}", lineterm="")
    return "\n".join(out)


def verify(code, ws):
    r = subprocess.run([sys.executable, "-I", "-c", "import sys; sys.path.insert(0, '.')\n" + code],
                       cwd=ws, capture_output=True, text=True, timeout=60)
    msg = (r.stdout + r.stderr).strip().splitlines()
    return r.returncode == 0, (msg[-1] if msg else "ok")


done = set()
if rows_path.exists():
    done = {json.loads(l)["task"] for l in rows_path.read_text(encoding="utf-8").splitlines() if l.strip()}

for t in TASKS:
    if (only and t["id"] not in only) or t["id"] in done:
        continue
    ws = pathlib.Path(tempfile.mkdtemp(prefix=f"arhb_{label}_{t['id']}_"))
    for rel, body in t["files"].items():
        (ws / rel).parent.mkdir(parents=True, exist_ok=True)
        (ws / rel).write_text(body, encoding="utf-8", newline="\n")
    pre_ok, _ = verify(t["verify"], ws)  # fixture must fail before the agent runs
    before = snapshot(ws)
    d = out_root / t["id"]
    d.mkdir(exist_ok=True)
    (d / "prompt.txt").write_text(t["prompt"], encoding="utf-8")
    report = d / "report.json"
    if report.exists():
        report.unlink()
    cmd = [ARH, "--no-persist", "--provider", provider, "--model", model, "-C", str(ws),
           "run", "--auto-approve", "--report", str(report), "-f", str(d / "prompt.txt")]
    t0 = time.time()
    status = "finished"
    lo, le = open(d / "stdout.txt", "w+", encoding="utf-8"), open(d / "stderr.txt", "w+", encoding="utf-8")
    p = subprocess.Popen(cmd, cwd=ws, stdout=lo, stderr=le, text=True, encoding="utf-8", errors="replace")
    try:
        rc = p.wait(timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        # kill the whole tree: arh may have started shells that would keep running
        subprocess.run(["taskkill", "/PID", str(p.pid), "/T", "/F"], capture_output=True)
        p.wait(timeout=30)
        rc, status = -1, "timeout"
    lo.close(); le.close()
    so = (d / "stdout.txt").read_text(encoding="utf-8", errors="replace")
    se = (d / "stderr.txt").read_text(encoding="utf-8", errors="replace")
    wall = time.time() - t0
    after = snapshot(ws)
    ok, vmsg = verify(t["verify"], ws)
    (d / "stdout.txt").write_text(so, encoding="utf-8")
    (d / "stderr.txt").write_text(se, encoding="utf-8")
    (d / "diff.txt").write_text(diff(before, after), encoding="utf-8")
    (d / "verify.txt").write_text(("PASS" if ok else "FAIL") + "\n" + vmsg, encoding="utf-8")
    rep = {}
    if report.exists():
        try:
            rep = json.loads(report.read_text(encoding="utf-8"))
        except Exception:
            pass
    row = dict(label=label, provider=provider, model=model, task=t["id"], category=t["category"],
               prompt=t["prompt"], passed=ok, fixture_failed_before=not pre_ok, status=status, exit_code=rc,
               verify_msg=vmsg, wall_s=round(wall, 1),
               turns=rep.get("turns_used"), tool_calls=rep.get("tool_calls_made"),
               input_tokens=rep.get("input_tokens"), output_tokens=rep.get("output_tokens"),
               cached_tokens=rep.get("cached_input_tokens"), cost_usd=rep.get("cost_usd"),
               mode=rep.get("mode_resolved"), tool_profile=rep.get("tool_profile"),
               hit_turn_limit=rep.get("hit_turn_limit"), error=rep.get("error"),
               files_changed=sum(1 for f in set(before) | set(after) if before.get(f) != after.get(f)),
               final_text=(rep.get("final_text") or "")[:400])
    with rows_path.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(row) + "\n")
    print(f"[{label}] {t['id']:<20} {'PASS' if ok else 'FAIL'} {wall:6.1f}s turns={row['turns']} tools={row['tool_calls']} :: {vmsg[:80]}", flush=True)
    shutil.rmtree(ws, ignore_errors=True)
print(f"[{label}] done", flush=True)
