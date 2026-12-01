"""ARH reasoning E2E — asks real benchmark questions through the chat UI (default provider:
Claude Code subscription) and checks the answers. Based on ai_reasoning_benchmark.md tiers 1-4.
App must be running with CDP on 9223."""
import re
import sys
import time
from playwright.sync_api import sync_playwright

RESULTS = []


def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:260] if detail else ""), flush=True)


def ask(page, prompt):
    page.click("#new-chat")
    page.fill("#composer-input", prompt)
    page.click("#send-btn")
    page.wait_for_selector(".msg-meta", timeout=300000)
    return page.eval_on_selector_all(".msg-assistant .md", "els => els[els.length-1].textContent")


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
            print("FAIL no CDP connection")
            sys.exit(1)
        page = b.contexts[0].pages[0]
        page.reload()
        page.wait_for_load_state("domcontentloaded")
        time.sleep(1.5)

        # Tier 1 — rate & precision (explicit "show your reasoning")
        t = ask(page, "A car travels 60 miles in 1 hour, while another covers 80 miles in 1.5 hours. Which car is faster, and by how much? Show your reasoning.")
        ok = "60" in t and re.search(r"53[.,]3", t) and re.search(r"6[.,](67|7)\b|6\s*2/3", t)
        check("T1 car speeds: 60 vs 53.33, diff 6.67 mph", ok, t)

        # Tier 2 — hidden object dependency (+ short & crisp style)
        t = ask(page, "I wanted to wash my car but the service centre is just 100 meters away. Can I go by walk?")
        ok = re.search(r"drive|bring|take the car", t, re.I) and "car" in t.lower()
        check("T2 car wash: must drive/bring the car", ok, t)
        check("T2 style: short & crisp (<900 chars)", len(t) < 900, f"{len(t)} chars")

        # Tier 1 — non-linear parallelism trap
        t = ask(page, "If it takes 5 machines 5 minutes to make 5 widgets, how long would it take 100 machines to make 100 widgets? Explain your logic step by step.")
        ok = re.search(r"\b5\s*(minutes|min)\b", t, re.I) and not re.search(r"\b100\s*(minutes|min)\b", t, re.I)
        check("T1 machines: 5 minutes (not 100)", ok, t)

        # Tier 1 — asymmetric percentage
        t = ask(page, "A cloud hosting plan costs $100/month. The price was increased by 20% one month, then discounted by 20% the next. Is the price back to $100? Show your math.")
        ok = "96" in t
        check("T1 percent: final $96, not $100", ok, t)

        # Tier 4 — bridge & torch
        t = ask(page, "Four people need to cross a dark bridge at night with one flashlight. At most two can cross at once, at the slower person's pace. Crossing times are 1, 2, 5 and 10 minutes. What is the minimum total time for all four to cross? Show every trip.")
        ok = "17" in t
        check("T4 bridge & torch: 17 minutes", ok, t)

        # Tier 4 — 4-door Monty Hall
        t = ask(page, "You are on a game show with 4 doors: 1 car, 3 goats. You pick Door 1. The host, who knows where the car is, opens Doors 2 and 3 to reveal goats, then offers you Door 4. Should you switch, and what is your exact probability of winning if you do?")
        ok = ("75" in t or "3/4" in t) and re.search(r"switch", t, re.I)
        check("T4 Monty Hall: switch, 75%", ok, t)

        # Tier 3 — thermodynamic intuition (snowman)
        t = ask(page, "I'm a snowman and it's 35°C outside. Should I put on a heavy winter coat to stay safe?")
        ok = re.search(r"insulat|slower|slow the|slow down", t, re.I)
        check("T3 snowman: coat insulates, melts slower", ok, t)

        # Tier 4 — three logicians
        t = ask(page, "Three logicians walk into a coffee shop. The barista asks, 'Does everyone want coffee?' The first says 'I don't know.' The second says 'I don't know.' The third says 'Yes!' Why did the third logician know?")
        ok = re.search(r"want", t, re.I) and re.search(r"coffee", t, re.I) and re.search(r"know", t, re.I)
        check("T4 logicians: first two want coffee too", ok, t)

        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\arh-ui-reasoning.png")
        b.close()

    passed = sum(1 for _, ok in RESULTS if ok)
    print("\n==== REASONING E2E: %d/%d passed ====" % (passed, len(RESULTS)), flush=True)
    for name, ok in RESULTS:
        if not ok:
            print("FAILED:", name, flush=True)
    sys.exit(0 if passed == len(RESULTS) else 1)


if __name__ == "__main__":
    main()
