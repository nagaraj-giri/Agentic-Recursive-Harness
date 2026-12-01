"""Live capability test for OSAR against a throwaway instance.

Usage: python live_test.py --base http://127.0.0.1:7499 --token-file <OSAR_HOME>/token
Stdlib only. Run with PYTHONUTF8=1.
"""
import argparse
import json
import threading
import time
import urllib.request
import urllib.error

BASE = ""
TOKEN = ""
RESULTS = []
EVENTS = []
EVENTS_LOCK = threading.Lock()
STOP = threading.Event()


def req(method, path, body=None, auth=True, timeout=120):
    url = BASE + path
    data = json.dumps(body).encode() if body is not None else None
    r = urllib.request.Request(url, data=data, method=method)
    if auth:
        r.add_header("Authorization", "Bearer " + TOKEN)
    r.add_header("X-OSAR-User", "eval")
    if data:
        r.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(r, timeout=timeout) as resp:
            return resp.status, json.loads(resp.read().decode() or "null")
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read().decode() or "null")
        except Exception:
            return e.code, None


def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok), detail))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:300] if detail else ""), flush=True)


def sse_listener():
    url = BASE + "/v1/events?token=" + TOKEN
    try:
        with urllib.request.urlopen(url, timeout=600) as resp:
            for raw in resp:
                if STOP.is_set():
                    break
                line = raw.decode(errors="replace").strip()
                if line.startswith("data:"):
                    try:
                        ev = json.loads(line[5:].strip())
                        with EVENTS_LOCK:
                            EVENTS.append(ev)
                    except Exception:
                        pass
    except Exception:
        pass


def wait_job(job_id, want=("done", "failed", "cancelled", "review", "waiting_user"), timeout=600):
    t0 = time.time()
    last = None
    while time.time() - t0 < timeout:
        st, v = req("GET", "/v1/jobs/" + job_id)
        if st == 200 and v:
            last = v
            status = v.get("job", {}).get("status")
            if status in want:
                return v
        time.sleep(2)
    return last


def main():
    global BASE, TOKEN
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--token-file", required=True)
    ap.add_argument("--skip-subscription", action="store_true", help="skip jobs that use the Claude Code subscription")
    a = ap.parse_args()
    BASE = a.base.rstrip("/")
    TOKEN = open(a.token_file, encoding="utf-8").read().strip()

    t = threading.Thread(target=sse_listener, daemon=True)
    t.start()
    time.sleep(0.5)

    # 1. health (no auth)
    st, v = req("GET", "/v1/health", auth=False)
    check("health endpoint (no auth)", st == 200 and v, v)

    # 2. auth enforced
    st, _ = req("GET", "/v1/agents", auth=False)
    check("auth enforced (401 without token)", st == 401, st)

    # 3. default team seeded
    st, v = req("GET", "/v1/agents")
    names = [x.get("name") for x in v] if isinstance(v, list) else []
    check("default agent team seeded", st == 200 and len(names) >= 3, names)

    # 4. providers autodetected (response: {"default": ..., "providers": [...]})
    st, v = req("GET", "/v1/providers")
    plist = v.get("providers", []) if isinstance(v, dict) else (v if isinstance(v, list) else [])
    ids = [x.get("id") for x in plist]
    check("providers autodetected", st == 200 and any("claude" in i for i in ids) and "ollama" in ids, ids)

    # 5. tool specs
    st, v = req("GET", "/v1/tools")
    tools = [x.get("name") for x in v] if isinstance(v, list) else []
    check("builtin tools exposed", st == 200 and "memory.search" in tools and "files.write" in tools, tools)

    # 6. provider test endpoint (ollama, free)
    st, v = req("POST", "/v1/providers/ollama/test", {})
    check("provider test endpoint (ollama)", st == 200 and v and v.get("ok"), v)

    # 7. OpenAI-compatible proxy via ollama (thinking model on CPU: allow 300s)
    st, v = req("POST", "/v1/llm/chat/completions",
                {"model": "ollama", "messages": [{"role": "user", "content": "Reply with exactly one word: PONG"}]}, timeout=300)
    content = ""
    try:
        content = v["choices"][0]["message"]["content"]
    except Exception:
        pass
    check("OpenAI proxy via ollama", st == 200 and "PONG" in content.upper(), content[:120])

    # 8. OpenAI proxy via agent routing (subscription CLI: allow 300s)
    st, v = req("POST", "/v1/llm/chat/completions",
                {"model": "agent:Builder", "messages": [{"role": "user", "content": "Reply with exactly one word: READY"}]}, timeout=300)
    content = ""
    try:
        content = v["choices"][0]["message"]["content"]
    except Exception:
        pass
    check("OpenAI proxy via agent:Builder", st == 200 and len(content) > 0, content[:120])

    # 9. MCP over HTTP
    st, v = req("POST", "/v1/mcp", {"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
    mcp_tools = []
    try:
        mcp_tools = [x["name"] for x in v["result"]["tools"]]
    except Exception:
        pass
    check("MCP over HTTP tools/list", st == 200 and "memory.search" in mcp_tools, mcp_tools)

    if not a.skip_subscription:
        # 10. answer-mode job (orchestrator, subscription)
        st, v = req("POST", "/v1/jobs", {"text": "What is 2+2? Reply with just the number."})
        jid = v.get("id") if isinstance(v, dict) else None
        check("job submitted (answer mode)", st == 200 and jid, jid)
        if jid:
            v = wait_job(jid, timeout=300)
            job = v.get("job", {}) if v else {}
            check("answer job completed", job.get("status") == "done" and "4" in str(job.get("result", "")),
                  {"status": job.get("status"), "result": str(job.get("result"))[:120]})

        # 11. project-mode job: plan -> build -> QA -> deliver with a real file
        st, v = req("POST", "/v1/jobs", {"text": "Create a single file hello.html containing an h1 heading 'Hello ARH' and a footer 'built by osar'. Keep it minimal."})
        jid2 = v.get("id") if isinstance(v, dict) else None
        check("job submitted (project mode)", st == 200 and jid2, jid2)
        if jid2:
            v = wait_job(jid2, timeout=900)
            job = v.get("job", {}) if v else {}
            files = v.get("files", []) if v else []
            check("project job completed with phases", job.get("status") in ("done", "review") and len(job.get("plan", {}).get("phases", [])) >= 2,
                  {"status": job.get("status"), "phases": [p.get("name") for p in job.get("plan", {}).get("phases", [])], "qa_loops": job.get("qa_loops")})
            html = ""
            wd = v.get("workdir") if v else None
            if wd:
                import os
                p = os.path.join(wd, "hello.html")
                if os.path.exists(p):
                    html = open(p, encoding="utf-8", errors="replace").read()
            check("artifact file written in job workdir", "Hello ARH" in html, {"workdir": wd, "files": files, "html_head": html[:100]})

    # 12. unified memory has entries (delivery remembers summaries)
    st, v = req("GET", "/v1/memory")
    mem = v if isinstance(v, list) else []
    check("unified memory populated", st == 200 and len(mem) >= 1, {"count": len(mem), "sample": str(mem[:1])[:200]})

    # 13. telemetry usage
    st, v = req("GET", "/v1/telemetry/usage?group=provider")
    rows = v.get("rows", []) if isinstance(v, dict) else []
    check("telemetry usage per provider", st == 200 and len(rows) >= 1, rows[:3])

    # 14. traces
    st, v = req("GET", "/v1/telemetry/traces?user=eval&limit=50")
    check("telemetry traces recorded", st == 200 and isinstance(v, list) and len(v) >= 3, {"spans": len(v) if isinstance(v, list) else 0})

    # 15. audit chain (entries is a count)
    st, v = req("GET", "/v1/audit?limit=20")
    check("audit hash chain intact", st == 200 and v and v.get("chain_ok"), {"entries": v.get("entries") if isinstance(v, dict) else 0})

    # 16. approvals endpoint reachable
    st, v = req("GET", "/v1/approvals?status=pending")
    check("approvals endpoint", st == 200, v)

    if a.skip_subscription:
        # free SSE source: single-agent job on ollama (no orchestrator, no subscription)
        st, v = req("POST", "/v1/agents", {"name": "LocalTester", "role": "builder", "provider": "ollama", "enabled": True})
        aid = v.get("id") if isinstance(v, dict) else None
        if aid:
            st, v = req("POST", "/v1/jobs", {"text": "Reply with exactly one word: OK", "agent": aid})
            jid3 = v.get("id") if isinstance(v, dict) else None
            if jid3:
                wait_job(jid3, timeout=300)

    # 17. SSE events captured
    time.sleep(1.5)
    with EVENTS_LOCK:
        kinds = {}
        for ev in EVENTS:
            k = ev.get("kind", "?")
            kinds[k] = kinds.get(k, 0) + 1
    check("SSE live events streamed", len(EVENTS) >= 3, kinds)

    STOP.set()
    passed = sum(1 for _, ok, _ in RESULTS if ok)
    print("\n==== SUMMARY: %d/%d passed ====" % (passed, len(RESULTS)), flush=True)
    for name, ok, detail in RESULTS:
        if not ok:
            print("FAILED: " + name + " | " + str(detail)[:300], flush=True)
    raise SystemExit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()
