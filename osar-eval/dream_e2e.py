"""Verify neural semantic recall + the dreaming worker (auto fact extraction).
App must be running with CDP on 9223. Uses default provider (Claude subscription) for chat+dream."""
import sys
import time
from playwright.sync_api import sync_playwright

R = []


def check(name, ok, detail=""):
    R.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:180] if detail else ""), flush=True)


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
        time.sleep(2)
        inv = lambda cmd, args=None: page.evaluate("([c,a]) => window.__TAURI__.core.invoke(c, a||{})", [cmd, args])

        # neural semantic recall: 'live' should match 'based in Dubai'
        inv("mem_add", {"text": "Raj is based in Dubai and works in tech", "kind": "fact"})
        time.sleep(1)
        hits = inv("mem_search", {"query": "which city does Raj live in", "limit": 5})
        check("neural semantic recall (live->Dubai)", any("Dubai" in h["node"]["text"] for h in hits), [h["node"]["text"][:40] for h in hits])

        # dreaming: state a new personal fact in chat, worker should extract it (skip if already extracted)
        facts = inv("mem_list", {"kind": "fact", "limit": 100})
        already = any("acme" in f["text"].lower() for f in facts)
        if not already:
            page.get_by_text("Inspect latest Musaid repo commit").first.click()
            time.sleep(1)
            composer = page.get_by_placeholder("Ask me anything...")
            composer.fill("Please remember this about me: I just started a new job at Acme Corp as a data engineer.")
            composer.press("Enter")
            page.wait_for_selector(".md", timeout=10000)
            try:
                page.wait_for_function("() => { const m=[...document.querySelectorAll('.md')]; return m.length && m[m.length-1].textContent.trim().length>0 && !document.querySelector('.cursor'); }", timeout=200000)
                check("chat completed", True)
            except Exception:
                check("chat completed", False, page.locator(".md").last.text_content()[:100])
        else:
            check("chat completed (fact already extracted)", True)

        # poll for a dreaming-extracted FACT (not the raw episode)
        extracted = False
        for _ in range(30):
            facts = inv("mem_list", {"kind": "fact", "limit": 100})
            if any("acme" in f["text"].lower() for f in facts):
                extracted = True
                break
            time.sleep(3)
        check("dreaming extracted Acme fact", extracted, [f["text"][:50] for f in facts if "acme" in f["text"].lower()])
        prof = inv("mem_profile")
        check("profile updated with Acme", "acme" in prof["profile"].lower(), prof["profile"][:120])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-dream.png")
        b.close()

    passed = sum(1 for _, ok in R if ok)
    print("\n==== DREAM E2E: %d/%d passed ====" % (passed, len(R)), flush=True)
    sys.exit(0 if passed == len(R) else 1)


if __name__ == "__main__":
    main()
