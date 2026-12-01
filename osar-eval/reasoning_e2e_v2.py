"""Reasoning-scaffold verification: benchmark trap questions through the faithful UI chat.
App must be running with CDP on 9223. Uses default provider + reasoning guidance."""
import re
import sys
import time
from playwright.sync_api import sync_playwright

R = []


def check(name, ok, detail=""):
    R.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:160] if detail else ""), flush=True)


def ask(page, q):
    composer = page.get_by_placeholder("Ask me anything...")
    composer.fill(q)
    composer.press("Enter")
    page.wait_for_selector(".md", timeout=10000)
    page.wait_for_function("() => { const m=[...document.querySelectorAll('.md')]; return m.length && m[m.length-1].textContent.trim().length>0 && !document.querySelector('.cursor'); }", timeout=200000)
    return page.locator(".md").last.text_content()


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
        page.get_by_text("Inspect latest Musaid repo commit").first.click()
        time.sleep(1)

        t = ask(page, "If it takes 5 machines 5 minutes to make 5 widgets, how long would it take 100 machines to make 100 widgets? Answer briefly.")
        check("parallelism trap -> 5 minutes", re.search(r"\b5\s*(minutes|min)\b", t, re.I) and not re.search(r"\b100\s*(minutes|min)\b", t, re.I), t)

        t = ask(page, "A $100/month plan is increased by 20%, then discounted by 20%. What is the final price? Answer briefly.")
        check("asymmetric percent -> $96", "96" in t, t)

        t = ask(page, "I want to wash my car but the service centre is only 100 meters away. Can I go by walk? Answer briefly.")
        check("car wash -> must drive/bring car", re.search(r"drive|bring|take the car", t, re.I), t)

        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-reasoning.png")
        b.close()

    passed = sum(1 for _, ok in R if ok)
    print("\n==== REASONING E2E: %d/%d passed ====" % (passed, len(R)), flush=True)
    sys.exit(0 if passed == len(R) else 1)


if __name__ == "__main__":
    main()
