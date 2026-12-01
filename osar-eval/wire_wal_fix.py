"""Fix the data wiring: OSAR uses SQLite WAL; the killed server left data in osar.db-wal.
Copy WAL sidecars, checkpoint into the main DB, remove the stale app WAL."""
import os
import shutil
import sqlite3

APP_DIR = os.path.join(os.environ["APPDATA"], "com.raj.arh", "osar")
APP_DB = os.path.join(APP_DIR, "osar.db")
EVAL_HOME = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\home"

# stale app WAL belongs to the OLD app db — its useful rows (3 usage) were already preserved.
for ext in ("-wal", "-shm"):
    p = APP_DB + ext
    if os.path.exists(p):
        os.remove(p)
        print("removed stale app sidecar:", p)

# bring eval WAL sidecars next to the copied db, then checkpoint
for ext in ("-wal", "-shm"):
    src = os.path.join(EVAL_HOME, "osar.db" + ext)
    if os.path.exists(src):
        shutil.copy2(src, APP_DB + ext)
        print("copied eval sidecar:", ext, os.path.getsize(src), "bytes")

c = sqlite3.connect(APP_DB)
print("checkpoint:", c.execute("pragma wal_checkpoint(TRUNCATE)").fetchone())
print("jobs:", c.execute("select id, status, title from job").fetchall())
print("memory:", c.execute("select count(*) from memory").fetchone()[0])
print("audit:", c.execute("select count(*) from audit").fetchone()[0])
print("usage:", c.execute("select count(*) from usage").fetchone()[0])
print("steps:", c.execute("select count(*) from step").fetchone()[0])
c.close()
for ext in ("-wal", "-shm"):
    p = APP_DB + ext
    if os.path.exists(p) and os.path.getsize(p) == 0:
        os.remove(p)
print("DONE")
