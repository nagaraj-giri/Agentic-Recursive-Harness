#!/usr/bin/env python3
"""Smallest OSAR plugin: one tool (echo.say) and one LLM provider (echo) — protocol osar-plugin/1.
Copy this folder into <OSAR_HOME>/plugins/ and restart OSAR. On Windows change "python3" to "python"."""
import json, sys

def reply(id, result=None, error=None):
    msg = {"jsonrpc": "2.0", "id": id}
    if error: msg["error"] = {"code": -32000, "message": error}
    else: msg["result"] = result
    sys.stdout.write(json.dumps(msg) + "\n"); sys.stdout.flush()

for line in sys.stdin:
    try: req = json.loads(line)
    except ValueError: continue
    m, p, i = req.get("method"), req.get("params") or {}, req.get("id")
    if m == "initialize":
        reply(i, {"name": "echo", "version": "0.1.0",
                  "tools": [{"name": "say", "description": "Echo text back in upper case", "risk": "read",
                             "params": {"type": "object", "required": ["text"], "properties": {"text": {"type": "string"}}}}],
                  "providers": [{"id": "echo", "models": ["loud"]}]})
    elif m == "tools/call":
        t = (p.get("args") or {}).get("text", "")
        reply(i, {"ok": True, "output": {"text": t.upper()}, "summary": "echoed %d chars" % len(t)})
    elif m == "llm/complete":
        last = [x for x in p["request"]["messages"] if x["role"] == "user"][-1]["content"]
        reply(i, {"text": "ECHO: " + last, "model": "loud", "usage": {"input_tokens": len(last) // 4, "output_tokens": len(last) // 4}})
    elif m == "shutdown":
        reply(i, {}); break
    else:
        reply(i, error="unknown method " + str(m))
