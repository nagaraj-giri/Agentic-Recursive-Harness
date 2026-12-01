"""E2E: Providers settings (9 providers, key/sign-in, live models) + chat model picker + home not highlighted."""
import sys, time
from playwright.sync_api import sync_playwright
R = []
def check(name, ok, detail=""):
    R.append((name, bool(ok))); print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:200] if detail else ""), flush=True)
OUT = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval"
with sync_playwright() as p:
    b = None
    for _ in range(30):
        try: b = p.chromium.connect_over_cdp("http://127.0.0.1:9223"); break
        except Exception: time.sleep(1)
    page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
    errs = []; page.on("pageerror", lambda e: errs.append(str(e)))
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(3)
    home = page.locator("nav button", has_text="Home").first
    check("home button not highlighted", "from-[#635BFF]" not in (home.get_attribute("class") or ""))
    inv = lambda c, a=None: page.evaluate("([c,a]) => window.__TAURI__.core.invoke(c, a || {})", [c, a])
    apps = inv("signin_apps"); print("apps:", apps)
    check("sign-in apps detected", any(a["tool"] == "claude-code" and a["installed"] for a in apps))
    provs = inv("list_providers"); print("providers:", [x["id"] for x in provs["providers"]])
    m = inv("list_models", {"provider": "cli:claude-code"})
    check("claude-code models pulled", len(m) >= 3, m)
    page.get_by_role("button", name="Settings", exact=True).click(); time.sleep(1)
    page.get_by_role("button", name="LLM Providers (OAuth & API)").click(); time.sleep(1.5)
    body = page.inner_text("main")
    names = ["Anthropic", "OpenAI", "Google Gemini", "Kimi (Moonshot)", "DeepSeek", "Z.ai (GLM)", "OpenRouter", "NVIDIA", "Ollama (local)"]
    check("all 9 providers listed", all(n in body for n in names), [n for n in names if n not in body])
    page.locator("button", has_text="sign in with Claude Code").first.click(); time.sleep(2.5)
    t = page.inner_text("main")
    check("anthropic card: sign in + key + models", "Sign in with Claude Code" in t and "API key" in t and "Models" in t, t[t.find("Anthropic"):][:400])
    page.screenshot(path=OUT + r"\providers.png", full_page=True)
    page.locator("button", has_text="sign in with OpenRouter").first.click(); time.sleep(0.5)
    check("openrouter sign-in offered", page.get_by_role("button", name="Sign in with OpenRouter").count() == 1)
    page.locator("button", has_text="Z.ai (GLM)").first.click(); time.sleep(0.5)
    check("z.ai plans offered", page.get_by_role("radio", name="GLM Coding Plan").count() == 1)
    # model picker
    page.locator("nav button", has_text="Home").first.click(); time.sleep(1)
    page.locator("button:has-text('Automatic')").first.click(); time.sleep(3)
    menu = page.get_by_placeholder("Search models")
    check("model picker opens with search", menu.count() == 1)
    txt = page.locator("div:has(> div > input[placeholder='Search models'])").first.inner_text()
    check("picker lists Claude Code models", "Claude Code" in txt and "sonnet" in txt, txt[:300])
    page.screenshot(path=OUT + r"\model-picker.png")
    page.get_by_role("button", name="haiku").first.click(); time.sleep(0.5)
    page.locator("textarea").first.fill("Reply with just the word: pong"); page.locator("textarea").first.press("Enter")
    t0 = time.time(); ok = False
    while time.time() - t0 < 120:
        if page.get_by_text("writingâ€¦").count() == 0 and page.locator(".md").count() and "pong" in page.locator(".md").last.inner_text().lower(): ok = True; break
        time.sleep(1.5)
    foot = page.locator(".md").last.locator("xpath=..").inner_text() if page.locator(".md").count() else ""
    check("chat used picked model (haiku)", ok and "haiku" in foot.lower(), foot[-160:])
    check("no page errors", not errs, errs[:3])
print(f"\n{sum(ok for _, ok in R)}/{len(R)} passed")




