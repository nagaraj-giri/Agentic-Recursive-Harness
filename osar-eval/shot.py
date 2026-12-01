import sys, time
from playwright.sync_api import sync_playwright
with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
    print("open?", page.evaluate("localStorage.getItem('arh.panel.open')"), page.evaluate("window.innerWidth"))
    if len(sys.argv) > 2:
        page.get_by_role("button", name=sys.argv[2]).click(); time.sleep(1.5)
    page.screenshot(path=sys.argv[1])
    print(page.evaluate("document.querySelectorAll('aside').length"))
