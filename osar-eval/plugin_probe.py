"""Probe the echo plugin handshake exactly like OSAR does (spawn, stdin/stdout JSON lines)."""
import json
import os
import subprocess
import sys
import threading

PLUGIN_DIR = r"C:\Users\nagaraj\Desktop\app\Spacz Agent Farmework Harness\examples\echo-plugin"
MINGW = r"C:\Users\nagaraj\AppData\Local\Temp\WinGet\BrechtSanders.WinLibs.POSIX.UCRT.16.2.0-14.0.0-r3\extracted\mingw64\bin"

env = None
if "--build-path" in sys.argv:
    env = dict(os.environ)
    env["PATH"] = MINGW + r";C:\Users\nagaraj\.cargo\bin;" + env["PATH"]
    print("using build PATH (mingw first)")

p = subprocess.Popen(
    ["python3", "plugin.py"],
    cwd=PLUGIN_DIR,
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    text=True,
    creationflags=0x08000000,
    env=env,
)

req = {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocol": "osar-plugin/1", "host": "probe"}}
p.stdin.write(json.dumps(req) + "\n")
p.stdin.flush()

result = {}


def read():
    line = p.stdout.readline()
    result["line"] = line


t = threading.Thread(target=read, daemon=True)
t.start()
t.join(10)
if "line" in result:
    print("REPLY:", result["line"].strip()[:400])
else:
    print("NO REPLY within 10s — handshake hangs")
    err = p.stderr.read() if p.stderr else ""
    print("stderr:", err[:400])
p.kill()
sys.exit(0 if "line" in result else 1)
