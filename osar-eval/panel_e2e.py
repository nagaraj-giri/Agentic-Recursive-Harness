"""E2E: Claude-desktop-style side panel, nav collapse, resize, built-in browser, real chat context."""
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
        try:
            b = p.chromium.connect_over_cdp("http://127.0.0.1:9223"); break
        except Exception:
            time.sleep(1)
    if not b: print("FAIL no CDP"); sys.exit(1)
    page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
    errs = []
    page.on("pageerror", lambda e: errs.append(str(e)))
    page.evaluate("localStorage.removeItem('arh.threads.v3'); localStorage.removeItem('arh.panel.mode'); localStorage.setItem('arh.panel.open','1')")
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(2)
    page.set_viewport_size({"width": 1400, "height": 860}) if False else None

    check("header showcase bar removed", page.get_by_text("Your Coworker at your desk").count() == 0)
    check("no demo chats", page.get_by_text("Inspect latest Musaid repo commit").count() == 0)
    check("panel sections Progress/Outputs/Context",
          all(page.get_by_role("button", name=n).count() >= 1 for n in ["Progress", "Outputs", "Context"]))
    page.screenshot(path=OUT + r"\panel-home.png")

    # nav collapse / expand
    page.get_by_label("Collapse navigation").click(); time.sleep(0.4)
    check("nav collapses + expand button visible", page.get_by_label("Expand navigation").count() == 1)
    page.screenshot(path=OUT + r"\panel-nav-collapsed.png")
    page.get_by_label("Expand navigation").click(); time.sleep(0.4)
    check("nav expands again", page.get_by_label("Collapse navigation").count() == 1)

    # resize panel by dragging the handle
    aside = page.get_by_role("complementary", name="Side panel")
    w0 = aside.bounding_box()["width"]
    h = page.get_by_role("separator", name="Drag to resize side panel").bounding_box()
    page.mouse.move(h["x"] + 3, h["y"] + 300); page.mouse.down(); page.mouse.move(h["x"] - 150, h["y"] + 300, steps=8); page.mouse.up()
    time.sleep(0.3)
    w1 = aside.bounding_box()["width"]
    check("panel resizes by drag", w1 > w0 + 100, f"{w0} -> {w1}")

    # chat: send from Home, reply streams, context ledger fills
    box = page.locator("textarea, input[type=text]").filter(has_not=page.locator("[readonly]")).first
    page.get_by_placeholder("Search anything... (âŒ˜K)").count()
    inp = page.locator("textarea").first
    inp.fill("Remember: my favourite city is Dubai. Also see https://example.com/docs. What's 17*23?")
    inp.press("Enter")
    t0 = time.time(); done = False
    while time.time() - t0 < 120:
        txt = page.locator(".md").last.inner_text() if page.locator(".md").count() else ""
        if "391" in txt and page.get_by_text("writingâ€¦").count() == 0: done = True; break
        time.sleep(1.5)
    check("chat reply streamed (391)", done)
    check("chat listed in Recent Chats", page.get_by_text("Remember: my favourite city").count() >= 1)
    time.sleep(2)
    ctx = page.get_by_role("complementary", name="Side panel").inner_text()
    check("context shows link example.com", "example.com" in ctx, ctx[-300:])
    page.screenshot(path=OUT + r"\panel-chat.png")

    # built-in browser takes over the panel
    page.get_by_label("Open browser").click(); time.sleep(0.5)
    page.get_by_label("Address").fill("example.com"); page.get_by_label("Address").press("Enter")
    time.sleep(5)
    url = page.evaluate("window.__TAURI__.core.invoke('browser_cmd', {cmd: 'url'})")
    check("built-in browser loaded example.com", "example.com" in str(url), url)
    page.screenshot(path=OUT + r"\panel-browser.png")
    page.get_by_label("Back to overview").click(); time.sleep(0.5)
    check("back to overview", page.get_by_role("button", name="Progress").count() >= 1)

    # persistence across reload
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(2)
    check("chat persists after reload", page.get_by_text("Remember: my favourite city").count() >= 1)
    check("no page errors", not errs, errs[:3])

print(f"\n{sum(ok for _, ok in R)}/{len(R)} passed")

