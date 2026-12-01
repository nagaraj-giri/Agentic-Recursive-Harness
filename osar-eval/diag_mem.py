import time
from playwright.sync_api import sync_playwright

with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = b.contexts[0].pages[0]
    errors = []
    page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(2)
    navs = page.eval_on_selector_all("nav button", "els => els.map(e => e.textContent)")
    print("nav buttons:", navs)
    page.locator("nav button", has_text="Memory").click()
    time.sleep(2)
    main = page.evaluate("() => document.querySelector('main') ? document.querySelector('main').innerText.slice(0,300) : 'no main'")
    print("main after Memory click:", repr(main))
    print("console errors:", errors[:5])
    b.close()
