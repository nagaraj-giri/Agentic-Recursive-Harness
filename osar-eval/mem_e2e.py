"""ARH memory-engine E2E: tiers, graph, hybrid search, profile, and memory-augmented chat.
App must be running with CDP on 9223."""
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
        inv = lambda cmd, args=None: page.evaluate("([c,a]) => window.__TAURI__.core.invoke(c, a||{})", [cmd, args])

        # seed facts/preferences via commands
        f1 = inv("mem_add", {"text": "Raj is based in Dubai and works in tech", "kind": "fact"})
        inv("mem_add", {"text": "Raj prefers short crisp answers to save tokens", "kind": "preference"})
        check("add fact + preference", bool(f1.get("id")), f1.get("id"))

        prof = inv("mem_profile")
        check("profile built", "Dubai" in prof["profile"] and "crisp" in prof["profile"], prof["profile"][:120])
        check("graph stats", prof["stats"]["facts"] >= 1 and prof["stats"]["preferences"] >= 1, prof["stats"])

        hits = inv("mem_search", {"query": "where does Raj live", "limit": 5})
        check("hybrid search finds Dubai", any("Dubai" in h["node"]["text"] for h in hits), [h["node"]["text"][:40] for h in hits])

        # update_fact supersedes
        old = inv("mem_add", {"text": "Raj works at Google", "kind": "fact"})
        new = inv("mem_update", {"oldId": old["id"], "text": "Raj started at Stripe"})
        hits2 = inv("mem_search", {"query": "where does Raj work", "limit": 5})
        check("update supersedes (latest=Stripe)", any(h["node"]["id"] == new["id"] for h in hits2) and not any(h["node"]["id"] == old["id"] for h in hits2))
        check("updates edge present", any(any(rel[1] == "updates" for rel in h.get("related", [])) for h in hits2))

        # extends relation
        a = inv("mem_add", {"text": "Raj is a PM at Stripe", "kind": "fact"})
        bb = inv("mem_add", {"text": "Raj leads a team of 5 on payments", "kind": "fact"})
        inv("mem_relate", {"src": bb["id"], "dst": a["id"], "kind": "extends"})
        hits3 = inv("mem_search", {"query": "what does Raj do at Stripe", "limit": 5})
        check("extends relation surfaced", any(h.get("related") for h in hits3))

        # memory-augmented chat: ask where user lives (ollama, free) -> should use injected memory
        page.get_by_role("button", name="+ New chat").click()
        page.locator("select").first.select_option("ollama")
        page.get_by_placeholder("Message ARH…").fill("Based on what you remember about me, which city do I live in? Answer with just the city name.")
        page.get_by_role("button", name="Send", exact=True).click()
        page.wait_for_selector(".md", timeout=10000)
        try:
            page.wait_for_function("() => { const m=[...document.querySelectorAll('.md')]; return m.length && m[m.length-1].textContent.trim().length>0 && !document.querySelector('.cursor'); }", timeout=120000)
            answer = page.locator(".md").last.text_content()
            check("memory-augmented chat recalls Dubai", "dubai" in answer.lower(), answer[:120])
        except Exception:
            check("memory-augmented chat recalls Dubai", False, page.locator(".md").last.text_content()[:120])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-memory-chat.png")

        # UI: memory view renders profile + stats
        page.locator("nav button", has_text="Memory").click()
        time.sleep(1.5)
        main_txt = page.evaluate("() => document.querySelector('main').innerText")
        check("memory UI renders engine", "Memory engine" in main_txt and "User profile" in main_txt, main_txt[:80])
        page.screenshot(path=r"C:\Users\nagaraj\Desktop\app\arh\osar-eval\react-memory.png")
        b.close()

    passed = sum(1 for _, ok in R if ok)
    print("\n==== MEMORY E2E: %d/%d passed ====" % (passed, len(R)), flush=True)
    sys.exit(0 if passed == len(R) else 1)


if __name__ == "__main__":
    main()
