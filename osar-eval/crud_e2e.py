"""CRUD E2E: chats (rename / move / delete via sidebar menu) and artifacts (rename / delete + Space refs + path guard).
No model calls. App must run with CDP on 9223."""
import json, os, sys, time
from pathlib import Path
from playwright.sync_api import sync_playwright

RESULTS = []
def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:200] if detail else ""), flush=True)

JOBS = Path(os.environ["APPDATA"]) / "com.raj.arh" / "osar" / "jobs"

def main():
    with sync_playwright() as p:
        b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
        page = b.contexts[0].pages[0]
        inv = lambda c, a: page.evaluate("([c, a]) => window.__TAURI__.core.invoke(c, a)", [c, a])
        threads = lambda: page.evaluate("JSON.parse(localStorage.getItem('arh.threads.v3') || '[]')")
        answers = []
        page.on("dialog", lambda d: d.accept(answers.pop(0)) if answers else d.accept())

        # ---------- chats ----------
        sid = inv("space_save", {"space": {"name": "E2E CRUD Space"}})["id"]
        tid = "chat-e2ecrud" + str(int(time.time()))
        page.evaluate("""(tid) => { const v = JSON.parse(localStorage.getItem('arh.threads.v3') || '[]');
          v.unshift({id: tid, title: 'E2E chat', subtitle: 'Chat', updated: 'now', messages: [], context: {}, jobIds: [], spaceId: null});
          localStorage.setItem('arh.threads.v3', JSON.stringify(v)); }""", tid)
        page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(1.5)
        try:
            page.locator(f"[data-chat-menu='{tid}']").click()
            answers.append("Renamed by E2E")
            page.locator(f"[data-chat-row='{tid}'] [data-chat-action='rename']").click()
            time.sleep(0.5)
            t = next((x for x in threads() if x["id"] == tid), {})
            check("chat rename persists", t.get("title") == "Renamed by E2E", t.get("title"))

            page.locator(f"[data-chat-menu='{tid}']").click()
            page.locator(f"[data-chat-row='{tid}'] [data-chat-move='{sid}']").click()
            time.sleep(0.5)
            t = next((x for x in threads() if x["id"] == tid), {})
            check("chat move to Space persists", t.get("spaceId") == sid, t.get("spaceId"))

            page.locator(f"[data-chat-menu='{tid}']").click()
            page.locator(f"[data-chat-row='{tid}'] [data-chat-move='']").click()
            time.sleep(0.5)
            t = next((x for x in threads() if x["id"] == tid), {})
            check("chat move back to Home", t.get("spaceId") is None, t.get("spaceId"))

            page.locator(f"[data-chat-menu='{tid}']").click()
            page.locator(f"[data-chat-row='{tid}'] [data-chat-action='delete']").click()
            time.sleep(0.5)
            page.reload(); time.sleep(1.2)
            check("chat delete survives reload", not any(x["id"] == tid for x in threads()))
        except Exception as e:
            check("chat CRUD flow", False, e)

        # ---------- artifacts ----------
        job = "e2ecrudjob" + str(int(time.time()))
        (JOBS / job).mkdir(parents=True, exist_ok=True)
        (JOBS / job / "report.md").write_text("# hello", encoding="utf-8")
        try:
            inv("space_file_ref", {"spaceId": sid, "kind": "library", "name": "report.md", "path": f"{job}/report.md"})
            r = inv("artifact_rename", {"jobId": job, "path": "report.md", "newName": "summary.md"})
            check("artifact rename moves the file", (JOBS / job / "summary.md").exists() and not (JOBS / job / "report.md").exists(), r)
            files = inv("space_get", {"id": sid})["files"]
            check("rename retargets Space library ref", any(f["path"] == f"{job}/summary.md" and f["name"] == "summary.md" for f in files), files)
            for bad in [("..", "x.md"), ("summary.md", "..\\evil.md"), ("summary.md", "a/b.md")]:
                try:
                    inv("artifact_rename", {"jobId": job, "path": bad[0], "newName": bad[1]})
                    check(f"rejects unsafe rename {bad}", False, "was accepted")
                except Exception:
                    check(f"rejects unsafe rename {bad}", True)
            try:
                inv("artifact_delete", {"jobId": "..", "path": "jobs"})
                check("rejects job-id traversal on delete", False)
            except Exception:
                check("rejects job-id traversal on delete", True)
            r = inv("artifact_delete", {"jobId": job, "path": "summary.md"})
            check("artifact delete removes the file", not (JOBS / job / "summary.md").exists(), r)
            files = inv("space_get", {"id": sid})["files"]
            check("delete drops Space library ref", not any(job in f["path"] for f in files), files)
        finally:
            inv("space_delete", {"id": sid})
            try:
                for f in (JOBS / job).iterdir(): f.unlink()
                (JOBS / job).rmdir()
            except Exception:
                pass
        b.close()
    passed = sum(1 for _, ok in RESULTS if ok)
    print("\n==== CRUD E2E: %d/%d passed ====" % (passed, len(RESULTS)), flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)

if __name__ == "__main__":
    main()
