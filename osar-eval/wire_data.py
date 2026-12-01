"""Wire the OSAR validation data (jobs, memory, agents, audit, usage) into the ARH app database.

The app must be CLOSED. Preserves the app's own usage rows (user chats) by re-inserting them.
Chat history lives in WebView2 localStorage and is untouched.
"""
import os
import shutil
import sqlite3
import subprocess
import sys
import time

APP_DB = os.path.join(os.environ["APPDATA"], "com.raj.arh", "osar", "osar.db")
EVAL_HOME = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\home"
EVAL_DB = os.path.join(EVAL_HOME, "osar.db")

# wait for the app to exit (DB lock)
for _ in range(30):
    out = subprocess.run(["tasklist", "/fi", "imagename eq arh.exe", "/fo", "csv"], capture_output=True, text=True).stdout
    if "arh.exe" not in out:
        break
    time.sleep(1)
else:
    print("arh.exe still running — aborting (close the app first)")
    sys.exit(1)

app = sqlite3.connect(APP_DB)
cols = [r[1] for r in app.execute("pragma table_info(usage)")]
keep_cols = [c for c in cols if c != "id"]
saved_usage = app.execute(f"select {','.join(keep_cols)} from usage").fetchall()
print("preserving app usage rows:", len(saved_usage))
app.close()

# bring in the validation database (agents/jobs/steps/memory/audit all consistent)
shutil.copy2(EVAL_DB, APP_DB)
print("copied eval DB ->", APP_DB)

app = sqlite3.connect(APP_DB)
ph = ",".join("?" for _ in keep_cols)
app.executemany(f"insert into usage ({','.join(keep_cols)}) values ({ph})", saved_usage)
app.commit()

jobs = app.execute("select id, status, title from job").fetchall()
mem = app.execute("select count(*) from memory").fetchone()[0]
agents = app.execute("select name from agent").fetchall()
chain = app.execute("select count(*) from audit").fetchone()[0]
print("jobs:", jobs)
print("memory entries:", mem, "| agents:", [a[0] for a in agents], "| audit entries:", chain)
app.close()

# job workdirs (artifacts)
src_jobs = os.path.join(EVAL_HOME, "jobs")
dst_jobs = os.path.join(os.path.dirname(APP_DB), "jobs")
os.makedirs(dst_jobs, exist_ok=True)
for j in os.listdir(src_jobs):
    s, d = os.path.join(src_jobs, j), os.path.join(dst_jobs, j)
    if os.path.isdir(s):
        shutil.copytree(s, d, dirs_exist_ok=True)
        print("copied job folder:", j, "->", os.listdir(d))
print("DONE — data wired into ARH")
