"""E2E: Claude-desktop style side panel + right rail, nav toggle, resize, browser, real artifacts, chat."""
import sys, time
from playwright.sync_api import sync_playwright

R = []
def check(name, ok, detail=""):
    R.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:160] if detail else ""), flush=True)

OUT = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval"
with sync_playwright() as p:
    b = None
    for _ in range(30):
        try: b = p.chromium.connect_over_cdp("http://127.0.0.1:9223"); break
        except Exception: time.sleep(1)
    if not b: print("FAIL no CDP"); sys.exit(1)
    page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
    errs = []; page.on("pageerror", lambda e: errs.append(str(e)))
    page.evaluate("localStorage.removeItem('arh.threads.v3'); localStorage.setItem('arh.panel.open','1'); localStorage.setItem('arh.nav.collapsed','0')")
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(3)
    panel = page.get_by_role("complementary", name="Side panel")

    check("no back buttons", page.locator("svg.rotate-180").count() == 0)
    check("home send is an up-arrow button", page.get_by_role("button", name="Send").count() >= 1 and page.get_by_text("Generate", exact=True).count() == 0)
    check("one nav toggle", page.get_by_label("Collapse navigation").count() == 1)
    check("recent artifacts are real files", page.get_by_text("Dubai Hiring Trends").count() == 0 and page.get_by_text("hello.html").count() >= 1)
    check("rail icons: tasks + browser", page.get_by_role("button", name="Tasks, outputs & context").count() == 1 and page.get_by_role("button", name="Browser").count() == 1)
    check("panel has Progress / Outputs / Used in this session", all(t in panel.inner_text() for t in ["Progress", "Outputs", "Used in this session"]), panel.inner_text()[:200])
    page.screenshot(path=OUT + r"\panel2-home.png")

    page.get_by_label("Collapse navigation").click(); time.sleep(0.4)
    check("nav collapsed; logo expands it", page.get_by_label("Expand navigation").count() == 1)
    page.get_by_label("Expand navigation").click(); time.sleep(0.4)
    check("nav expanded", page.get_by_label("Collapse navigation").count() == 1)

    w0 = panel.bounding_box()["width"]
    h = page.get_by_role("separator", name="Drag to resize side panel").bounding_box()
    page.mouse.move(h["x"] + 3, h["y"] + 300); page.mouse.down(); page.mouse.move(h["x"] - 120, h["y"] + 300, steps=8); page.mouse.up(); time.sleep(0.3)
    check("panel resizes by drag", panel.bounding_box()["width"] > w0 + 80)

    page.get_by_role("button", name="Tasks, outputs & context").click(); time.sleep(0.4)
    check("tasks icon toggles panel closed", page.get_by_role("complementary", name="Side panel").count() == 0)
    page.get_by_role("button", name="Tasks, outputs & context").click(); time.sleep(0.4)
    check("tasks icon reopens panel", page.get_by_role("complementary", name="Side panel").count() == 1)

    page.locator("textarea").first.fill("Note https://example.com/a and tell me 17*23")
    page.locator("textarea").first.press("Enter")
    t0 = time.time(); done = False
    while time.time() - t0 < 120:
        if page.locator(".md").count() and "391" in page.locator(".md").last.inner_text() and page.get_by_text("writing…").count() == 0: done = True; break
        time.sleep(1.5)
    check("chat reply streamed (391)", done)
    time.sleep(2)
    txt = panel.inner_text()
    check("timeline shows the request", "Note https://example.com/a" in txt, txt[:200])
    check("used-in-session shows Links", "Links" in txt and "example.com" in txt, txt[-300:])
    page.screenshot(path=OUT + r"\panel2-chat.png")

    page.get_by_text("hello.html").first.click(); time.sleep(1.5)
    check("output opens full panel", "hello.html" in panel.inner_text()[:80])
    page.get_by_label("Close file").click(); time.sleep(0.4)

    page.get_by_role("button", name="Browser").click(); time.sleep(0.4)
    page.get_by_label("Address").fill("example.com"); page.get_by_label("Address").press("Enter"); time.sleep(5)
    url = page.evaluate("window.__TAURI__.core.invoke('browser_cmd', {cmd: 'url'})")
    check("built-in browser loaded example.com", "example.com" in str(url), url)
    page.get_by_role("button", name="Tasks, outputs & context").click(); time.sleep(0.5)
    check("no page errors", not errs, errs[:3])
print(f"\n{sum(ok for _, ok in R)}/{len(R)} passed")
