"""Phase A generation E2E: Task mode -> agent writes an .echarts.json artifact -> panel renders it.
Uses the Claude Code subscription (small job). App must be running with CDP on 9223."""
import sys
import time
from playwright.sync_api import sync_playwright

RESULTS = []


def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:220] if detail else ""), flush=True)


def main():
    with sync_playwright() as p:
        b = None
        for _ in range(30):
            try:
                b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
                break
            except Exception:
                time.sleep(2)
        if not b:
            print("FAIL no CDP")
            sys.exit(1)
        page = b.contexts[0].pages[0]
        page.reload()
        page.wait_for_load_state("domcontentloaded")
        time.sleep(1.5)

        page.click("#new-chat")
        page.click("#mode-task")
        page.fill("#composer-input",
                  "Create a chart artifact: write a file sales.echarts.json containing a valid ECharts bar chart option of monthly sales Jan to Jun with plausible numbers. Deliver just that one file.")
        page.click("#send-btn")
        time.sleep(2)
        jobs = page.evaluate("window.__TAURI__.core.invoke('list_jobs', {status: null, limit: 5})")
        check("task job submitted", len(jobs) >= 1, jobs[0]["id"] if jobs else None)
        jid = jobs[0]["id"]

        done = None
        for _ in range(240):  # up to 8 min
            v = page.evaluate("window.__TAURI__.core.invoke('job_view', {id: '%s'})" % jid)
            st = v["job"]["status"]
            if st in ("done", "failed", "cancelled", "review"):
                done = v
                break
            time.sleep(2)
        check("job finished", done is not None and done["job"]["status"] in ("done", "review"),
              done["job"]["status"] if done else "timeout")
        if done:
            files = done.get("files", [])
            chart = [f for f in files if f.endswith(".echarts.json")]
            check("agent produced .echarts.json artifact", len(chart) >= 1, files)
            if chart:
                page.click("[data-view='jobs']")
                page.locator(".job-item").first.click()
                page.locator(".file-chip", has_text=chart[0]).first.click()
                page.wait_for_selector("#chart-frame", timeout=10000)
                page.frame_locator("#chart-frame").locator("canvas").first.wait_for(timeout=15000)
                check("generated chart renders in panel", True)
                page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-generated-chart.png")
        b.close()

    passed = sum(1 for _, ok in RESULTS if ok)
    print("\n==== GENERATION E2E: %d/%d passed ====" % (passed, len(RESULTS)), flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()
