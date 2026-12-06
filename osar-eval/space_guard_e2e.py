"""Space guard E2E: a task request from Home must not create tasks or call the LLM; it asks to move the
chat into a Space. The same request inside a Space creates the task. App must run with CDP on 9223."""
import sys
import time
from playwright.sync_api import sync_playwright

RESULTS = []


def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:220] if detail else ""), flush=True)


STREAM = """async ([chatId, text, spaceId]) => {
  const ev = window.__TAURI__.event; const got = {action: null, done: null, text: ''};
  const uns = [
    await ev.listen('chat://action', (e) => { if (e.payload.chat_id === chatId) got.action = e.payload; }),
    await ev.listen('chat://delta', (e) => { if (e.payload.chat_id === chatId) got.text += e.payload.text; }),
    await ev.listen('chat://done', (e) => { if (e.payload.chat_id === chatId) got.done = e.payload; }),
  ];
  const r = await window.__TAURI__.core.invoke('chat_stream', {chatId, messages: [{role: 'user', content: text}],
    provider: null, model: null, effort: null, spaceId});
  for (let i = 0; i < 50 && !got.done; i++) await new Promise((res) => setTimeout(res, 100));
  uns.forEach((u) => u());
  return {r, ...got};
}"""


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
        inv = lambda cmd, args: page.evaluate("([c, a]) => window.__TAURI__.core.invoke(c, a)", [cmd, args])

        # 1) Home: task request is guarded, no LLM call
        g = page.evaluate(STREAM, ["e2e-home-" + str(int(time.time())), "Create a task: Review Q1 pipeline", None])
        check("home task request returns needs_space", g["r"].get("needs_space") is True, g["r"])
        check("home emits chat://action needs_space", (g["action"] or {}).get("kind") == "needs_space", g["action"])
        check("home guard spends no tokens", g["done"] and g["done"]["model"] == "space-guard"
              and g["done"]["usage"]["output_tokens"] == 0, g["done"])

        # 2) Home: a question about tasks is NOT guarded (goes to the model; we only check it isn't the guard)
        q = page.evaluate("([t]) => window.__TAURI__.core.invoke('chat_stream', {chatId: 'e2e-q-' + Date.now(), messages: [{role:'user', content: t}], provider: null, model: null, effort: null, spaceId: null})",
                          ["how do I add a task in Jira?"])
        check("question about tasks is not guarded", not q.get("needs_space"), q)

        # 3) Inside a Space: same request creates the task
        sp = inv("space_save", {"space": {"name": "E2E Guard Space"}})
        sid = sp.get("id") if isinstance(sp, dict) else sp
        try:
            s = page.evaluate(STREAM, ["e2e-space-" + str(int(time.time())), "[Mode: Deep Research]\n\nCreate a task: Review Q1 pipeline", sid])
            data = inv("space_get", {"id": sid})
            titles = [n["title"] for n in data.get("nodes", []) if n.get("kind") == "task"]
            check("in-space request creates the task", "Review Q1 pipeline" in titles, titles)
            check("UI directive line is not turned into a task", not any(t.startswith("[Mode") for t in titles), titles)
            check("in-space reply is not the guard", s["done"] and s["done"]["model"] == "space-tools", s["done"])
        finally:
            inv("space_delete", {"id": sid})

        # 4) UI: Home composer shows the Move-to-Space card
        target = inv("space_save", {"space": {"name": "E2E Move Target"}})["id"]
        page.reload()
        page.wait_for_load_state("domcontentloaded")
        time.sleep(1.5)
        box = page.locator("textarea[placeholder*='request here']").first
        box.fill("Create a task: Draft the investor update")
        box.press("Enter")
        shot = r"C:\\Users\\nagaraj\\Desktop\\app\\arh\\osar-eval\\space-guard.png"
        try:
            page.locator("button", has_text="+ New space").first.wait_for(timeout=15000)
            ok = True
        except Exception:
            ok = False
        page.screenshot(path=shot)
        check("UI shows Move-to-Space card with New space", ok)
        check("UI card title present", page.get_by_text("Move this chat to a Space", exact=False).count() >= 1)

        # 5) Move into an existing space: chat re-links and the task lands there
        try:
            page.locator(f"button[data-move-space='{target}']").click()
            titles = []
            for _ in range(30):
                titles = [n["title"] for n in inv("space_get", {"id": target}).get("nodes", []) if n.get("kind") == "task"]
                if titles: break
                time.sleep(0.5)
            check("move replays request into the space", "Draft the investor update" in titles, titles)
            page.get_by_text("Moved to", exact=False).first.wait_for(timeout=5000)
            check("guard card flips to 'Moved to'", True)
        except Exception as e:
            check("move flow", False, e)
        finally:
            inv("space_delete", {"id": target})
            # remove the chat this test made, then reload so the in-memory list can't write it back
            page.evaluate("""() => { const v = JSON.parse(localStorage.getItem('arh.threads.v3') || '[]')
              .filter((t) => !String(t.title || '').startsWith('Create a task: Draft the investor update'));
              localStorage.setItem('arh.threads.v3', JSON.stringify(v)); location.reload(); }""")
            time.sleep(1.5)
        b.close()

    passed = sum(1 for _, ok in RESULTS if ok)
    print("\n==== SPACE GUARD E2E: %d/%d passed ====" % (passed, len(RESULTS)), flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()
