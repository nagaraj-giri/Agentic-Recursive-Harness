import time
from playwright.sync_api import sync_playwright
with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = b.contexts[0].pages[0]
    inv = lambda c, a: page.evaluate("([c, a]) => window.__TAURI__.core.invoke(c, a)", [c, a])
    ui = lambda: page.evaluate("[...document.querySelectorAll('button')].some(b => b.innerText.includes('Live Sync Probe'))")
    sid = inv("space_save", {"space": {"name": "Live Sync Probe"}})["id"]
    time.sleep(1.0); print("PASS sidebar shows new space live" if ui() else "FAIL sidebar missed new space")
    inv("space_delete", {"id": sid})
    time.sleep(1.0); print("PASS sidebar drops deleted space live" if not ui() else "FAIL sidebar kept deleted space")
    left = page.evaluate("""() => { const all = JSON.parse(localStorage.getItem('arh.threads.v3') || '[]');
      const keep = all.filter((t) => !String(t.title || '').startsWith('Create a task: Draft the investor update'));
      localStorage.setItem('arh.threads.v3', JSON.stringify(keep)); location.reload(); return all.length - keep.length; }""")
    time.sleep(1.5)
    print("removed leftover test chats:", left)
    print("DB spaces:", [s["name"] for s in inv("space_list", {})])
    b.close()
