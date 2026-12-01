"""Verify the UI refinements: sidebar collapse, resizable right panel, real-data Work/Agent/Context tabs."""
import sys
import time
from playwright.sync_api import sync_playwright

R = []


def check(name, ok, detail=""):
    R.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:140] if detail else ""), flush=True)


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

        # right panel tabs present (Work/Agent/Context)
        check("right panel Work tab", page.get_by_text("Work", exact=True).count() >= 1)
        check("right panel Agent tab", page.get_by_text("Agent", exact=True).count() >= 1)
        check("right panel Context tab", page.get_by_text("Context", exact=True).count() >= 1)
        # resize handle present
        check("resize handle present", page.locator("[title='Drag to resize panel']").count() >= 1)

        # Context tab shows real memory stats
        page.get_by_text("Context", exact=True).first.click()
        time.sleep(1)
        check("Context shows memory section", page.get_by_text("Memory used / learned").count() >= 1)
        check("Context shows skills section", page.get_by_text("Skills / tools used").count() >= 1)
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-context.png")

        # sidebar collapse: click the home top-bar toggle (LayoutGrid) then check aside width
        page.get_by_text("Home", exact=True).first.click()
        time.sleep(0.5)
        before = page.evaluate("() => document.querySelector('aside').className")
        page.locator("button[title='Collapse navigation']").first.click()
        time.sleep(0.5)
        after = page.evaluate("() => document.querySelector('aside').className")
        check("sidebar collapses to icon rail", "w-14" in after and "w-56" in before, after[:60])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-collapsed.png")
        b.close()

    passed = sum(1 for _, ok in R if ok)
    print("\n==== UI REFINE E2E: %d/%d passed ====" % (passed, len(R)), flush=True)
    sys.exit(0 if passed == len(R) else 1)


if __name__ == "__main__":
    main()
