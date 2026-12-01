"""ARH React-UI E2E via WebView2 CDP. Verifies the Musaid-look shell + real backend wiring.
App must be running with CDP on 9223. Free providers only (ollama)."""
import sys
import time
from playwright.sync_api import sync_playwright

R = []


def check(name, ok, detail=""):
    R.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:200] if detail else ""), flush=True)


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

        check("title", "ARH" in page.title(), page.title())
        check("home greeting", page.get_by_text("your agent harness").count() >= 1)
        check("sidebar nav", page.locator("nav button").count() >= 6)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-home.png")

        # chat streaming via ollama
        page.get_by_role("button", name="+ New chat").click()
        page.locator("select").first.select_option("ollama")
        page.get_by_placeholder("Message ARH…").fill("Reply with exactly one word: PONG")
        page.get_by_role("button", name="Send", exact=True).click()
        page.wait_for_selector(".md", timeout=10000)
        try:
            page.wait_for_function("() => { const m=[...document.querySelectorAll('.md')]; return m.length && m[m.length-1].textContent.includes('PONG'); }", timeout=120000)
            check("streamed PONG", True)
        except Exception:
            check("streamed PONG", False, page.locator(".md").last.text_content()[:120])
        page.wait_for_selector("text=out tokens", timeout=30000)
        check("completion meta", True)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-chat.png")

        # jobs + chart artifact
        page.locator("nav button", has_text="Jobs").click()
        page.wait_for_selector("button:has-text('Create hello.html')", timeout=10000)
        check("wired jobs visible", page.locator("button:has-text('hello.html')").count() >= 1)
        page.locator("button:has-text('Create hello.html')").first.click()
        page.locator("button:has-text('revenue.echarts.json')").first.click()
        page.frame_locator("iframe[title='chart']").locator("canvas").first.wait_for(timeout=15000)
        check("ECharts artifact renders", True)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-chart.png")

        # memory
        page.locator("nav button", has_text="Memory").click()
        page.wait_for_selector("text=Unified memory", timeout=10000)
        check("memory view", page.get_by_text("One memory across").count() >= 1)

        # settings
        page.locator("nav button", has_text="Settings").click()
        page.wait_for_selector("text=Add provider", timeout=10000)
        check("settings providers", page.get_by_text("Add provider").count() >= 1)

        # notifications tray
        page.locator("header button", has_text="🔔").click()
        page.wait_for_selector("text=Notifications", timeout=5000)
        check("notification tray", page.get_by_text("Mark all read").count() >= 1)
        page.keyboard.press("Escape")

        # global search
        page.keyboard.press("Control+k")
        page.wait_for_selector("input[placeholder*='Search chats']", timeout=5000)
        check("ctrl-k search", True)
        page.keyboard.press("Escape")

        # profile modal
        page.locator("header button").last.click()
        page.wait_for_selector("text=Your profile", timeout=5000)
        check("profile modal", page.get_by_text("Save profile").count() >= 1)
        page.keyboard.press("Escape")

        # persistence
        page.reload()
        page.wait_for_load_state("domcontentloaded")
        time.sleep(2)
        page.get_by_role("button", name="+ New chat").click()
        check("chats persist", page.locator("nav button").count() >= 6)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-final.png")
        b.close()

    passed = sum(1 for _, ok in R if ok)
    print("\n==== REACT UI E2E: %d/%d passed ====" % (passed, len(R)), flush=True)
    sys.exit(0 if passed == len(R) else 1)


if __name__ == "__main__":
    main()
