"""E2E: real alerts in the bell (rail) + mock spaces/projects removed."""
import sys, time
from playwright.sync_api import sync_playwright
R = []
def check(name, ok, detail=""):
    R.append((name, bool(ok))); print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:200] if detail else ""), flush=True)
OUT = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval"
with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
    errs = []; page.on("pageerror", lambda e: errs.append(str(e)))
    page.evaluate("localStorage.removeItem('arh.notifs.v2')")
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(3)
    side = page.locator("aside").first.inner_text()
    check("mock spaces gone", "Dubai Team" not in side and "My Space" not in side and "Coming Soon" not in side.title())
    check("projects nav removed", page.locator("nav button", has_text="Projects").count() == 0)
    check("bell in right rail", page.get_by_role("button", name="Alerts").count() == 1)
    page.locator("textarea").first.fill("Reply with just: ok"); page.locator("textarea").first.press("Enter")
    time.sleep(1); page.get_by_role("button", name="Settings", exact=True).click()
    t0 = time.time(); got = False
    while time.time() - t0 < 120:
        if page.get_by_role("button", name="Alerts, 1 new").count() or page.locator("button[aria-label^='Alerts,']").count(): got = True; break
        time.sleep(1.5)
    check("reply while away raises an alert", got)
    page.locator("button[aria-label^='Alerts']").click(); time.sleep(0.8)
    tray = page.get_by_text("Reply ready").count()
    check("tray shows 'Reply ready'", tray >= 1)
    page.screenshot(path=OUT + r"\alerts.png")
    page.get_by_text("Reply ready").first.click(); time.sleep(1)
    check("clicking alert opens the chat", page.get_by_text("Reply with just: ok").count() >= 1)
    check("no page errors", not errs, errs[:3])
print(f"\n{sum(ok for _, ok in R)}/{len(R)} passed")
