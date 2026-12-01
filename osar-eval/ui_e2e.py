"""ARH desktop UI E2E via WebView2 CDP (Playwright). Free providers only.

Run: %TEMP%\\os-e2e-venv\\Scripts\\python.exe ui_e2e.py   (app must be running with CDP on 9223)
"""
import sys
import time
from playwright.sync_api import sync_playwright

RESULTS = []


def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:200] if detail else ""), flush=True)


def main():
    with sync_playwright() as p:
        browser = None
        for attempt in range(30):
            try:
                browser = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
                break
            except Exception:
                time.sleep(2)
        if browser is None:
            print("FAIL could not connect to WebView2 CDP on 9223 (is arh.exe running?)")
            sys.exit(1)
        ctx = browser.contexts[0]
        page = ctx.pages[0] if ctx.pages else ctx.new_page()
        page.reload()  # pick up the latest ui/ assets from disk
        page.wait_for_load_state("domcontentloaded")
        time.sleep(1.5)

        check("window title", "ARH" in page.title(), page.title())
        check("sidebar brand visible", page.locator(".brand").is_visible())
        page.wait_for_function("document.getElementById('health-dot').classList.contains('ok')", timeout=15000)
        check("runtime health dot ok", True)

        opts = page.eval_on_selector_all("#provider-select option", "els => els.map(e => e.value)")
        check("providers in switcher", "ollama" in opts and any("claude" in o for o in opts), opts)

        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-initial.png")

        # --- chat streaming via ollama (free) ---
        page.click("#new-chat")
        page.select_option("#provider-select", "ollama")
        page.fill("#composer-input", "Reply with exactly one word: PONG")
        page.click("#send-btn")
        check("user message rendered", page.locator(".msg-user .bubble").count() >= 1)
        page.wait_for_selector(".msg-assistant", timeout=10000)
        check("assistant placeholder streaming", page.locator(".cursor").count() >= 1)
        # wait for the completion event (meta line), not just the first tokens
        page.wait_for_selector(".msg-meta", timeout=240000)
        meta = page.locator(".msg-meta").last.text_content()
        check("completion meta (model + tokens)", "tok" in (meta or ""), meta)
        body = page.eval_on_selector_all(".msg-assistant .md", "els => els[els.length-1].textContent")
        if "PONG" not in body.upper():
            # thinking-model variance: one retry in a fresh chat
            page.click("#new-chat")
            page.select_option("#provider-select", "ollama")
            page.fill("#composer-input", "Reply with exactly one word: PONG")
            page.click("#send-btn")
            page.wait_for_selector(".msg-meta", timeout=240000)
            body = page.eval_on_selector_all(".msg-assistant .md", "els => els[els.length-1].textContent")
        check("streamed reply contains PONG", "PONG" in body.upper(), body[:120])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-chat.png")

        # --- memory: add + list ---
        page.on("dialog", lambda d: d.accept("ARH E2E test fact: the harness UI works"))
        page.click("[data-view='memory']")
        page.click("#memory-add-btn")
        page.wait_for_selector(".mem-item", timeout=10000)
        mem_text = page.locator(".mem-item .mem-text").first.text_content()
        check("unified memory add + list", "E2E test fact" in mem_text, mem_text)

        # --- settings: providers table + test ---
        page.click("[data-view='settings']")
        rows = page.locator("#providers-table table tr").count()
        check("settings providers table", rows >= 4, rows)
        test_btn = page.locator("#providers-table .row-btn[data-act='test'][data-id='ollama']")
        test_btn.click()
        page.wait_for_function("document.querySelector(\"#providers-table .row-btn[data-act='test'][data-id='ollama']\").textContent.startsWith('OK')", timeout=120000)
        check("provider test from UI", True, test_btn.text_content())

        # --- jobs view renders ---
        page.click("[data-view='jobs']")
        check("jobs view renders", page.locator("#view-jobs").is_visible())
        page.wait_for_selector(".job-item", timeout=10000)
        job_count = page.locator(".job-item").count()
        check("wired jobs visible", job_count >= 4, job_count)
        page.locator(".job-item", has_text="hello.html").first.click()
        page.wait_for_selector(".file-chip", timeout=10000)
        check("job detail shows artifact chip", page.locator(".file-chip").count() >= 1)
        page.locator(".file-chip").first.click()
        page.wait_for_selector("#artifact-preview iframe", timeout=10000)
        check("HTML artifact live preview", page.locator("#artifact-preview iframe").count() == 1)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-jobs.png")

        # --- Phase A: ECharts chart artifact ---
        page.locator(".file-chip", has_text="revenue.echarts.json").first.click()
        page.wait_for_selector("#chart-frame", timeout=10000)
        page.frame_locator("#chart-frame").locator("canvas").first.wait_for(timeout=15000)
        check("ECharts chart artifact renders", True)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-chart.png")

        # --- Phase A: slides artifact ---
        page.locator(".file-chip", has_text="demo.slides.html").first.click()
        page.wait_for_selector("#artifact-preview iframe", timeout=10000)
        check("slides artifact preview", page.locator("#artifact-preview iframe").count() == 1)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-slides.png")

        # --- Phase A: design tools + Designer agent ---
        tools = page.evaluate("window.__TAURI__.core.invoke('list_tools')")
        names = [t["name"] for t in tools]
        check("design tools registered", "design.list" in names and "design.ref" in names, names)
        agents = page.evaluate("window.__TAURI__.core.invoke('list_agents')")
        check("Designer agent seeded", any(a["name"] == "Designer" for a in agents), [a["name"] for a in agents])

        # --- wired memory visible ---
        page.click("[data-view='memory']")
        page.wait_for_selector(".mem-item", timeout=10000)
        check("wired memory visible", page.locator(".mem-item").count() >= 1)

        # --- artifacts panel toggle ---
        page.click("[data-view='chats']")
        if not page.locator("#artifacts").is_visible():
            page.click("#artifacts-toggle")
        check("artifacts panel opens", page.locator("#artifacts").is_visible())
        page.click("#artifacts-close")
        check("artifacts panel closes", not page.locator("#artifacts").is_visible())

        # --- chat persistence across reload ---
        page.reload()
        page.wait_for_load_state("domcontentloaded")
        time.sleep(1.5)
        persisted = page.eval_on_selector_all(".msg-user .bubble", "els => els.map(e => e.textContent).join(' | ')")
        check("chat persists across reload", "PONG" in persisted, persisted[:100])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-final.png")

        browser.close()

    passed = sum(1 for _, ok in RESULTS if ok)
    print("\n==== UI E2E SUMMARY: %d/%d passed ====" % (passed, len(RESULTS)), flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()
