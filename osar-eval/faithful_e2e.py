"""Verify the faithful Gemini-prototype UI is rendered AND wired to real streaming.
App must be running with CDP on 9223."""
import sys
import time
from playwright.sync_api import sync_playwright

R = []


def check(name, ok, detail=""):
    R.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:160] if detail else ""), flush=True)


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
        time.sleep(2.5)

        check("Musaid brand rendered", page.get_by_text("Musaid AI").count() >= 1)
        check("Your Coworker tagline", page.get_by_text("Your Coworker").count() >= 1)
        check("prototype nav (Projects/Plugins)", page.get_by_text("Projects").count() >= 1 and page.get_by_text("Plugins").count() >= 1)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\faithful-home.png")

        # open a recent chat thread -> ai-chat view
        page.get_by_text("Inspect latest Musaid repo commit").first.click()
        time.sleep(1)
        composer = page.get_by_placeholder("Ask me anything...")
        check("chat composer present", composer.count() >= 1)
        composer.fill("Reply with exactly one word: PONG")
        composer.press("Enter")
        page.wait_for_selector(".md", timeout=10000)
        try:
            page.wait_for_function("() => { const m=[...document.querySelectorAll('.md')]; return m.length && m[m.length-1].textContent.includes('PONG'); }", timeout=120000)
            check("real streaming through prototype UI", True)
        except Exception:
            check("real streaming through prototype UI", False, page.locator(".md").last.text_content()[:120])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\faithful-chat.png")
        b.close()

    passed = sum(1 for _, ok in R if ok)
    print("\n==== FAITHFUL UI E2E: %d/%d passed ====" % (passed, len(R)), flush=True)
    sys.exit(0 if passed == len(R) else 1)


if __name__ == "__main__":
    main()
