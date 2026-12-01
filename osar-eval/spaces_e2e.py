"""E2E: Spaces — create, chat inside with instructions, folders, items at root and in folders, move, tasks + subtasks, context; UI tweaks."""
import sys, time
from playwright.sync_api import sync_playwright
R = []
def check(name, ok, detail=""):
    R.append((name, bool(ok))); print(("PASS " if ok else "FAIL ") + name + ("  | " + str(detail)[:220] if detail else ""), flush=True)
OUT = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval"
with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
    errs = []; page.on("pageerror", lambda e: errs.append(str(e)))
    page.on("dialog", lambda d: d.accept())
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(3)
    inv = lambda c, a=None: page.evaluate("([c,a]) => window.__TAURI__.core.invoke(c, a || {})", [c, a])
    [inv("space_delete", {"id": x["id"]}) for x in inv("space_list") if x["name"] == "E2E Space"]
    page.reload(); time.sleep(2)
    check("home search bar removed", page.get_by_placeholder("Search anything... (⌘K)").count() == 0)
    check("bell is first in rail", page.locator("nav[aria-label='Side panel'] button").first.get_attribute("aria-label").startswith("Alerts"))
    check("no + New next to Recent Chats", page.locator("aside").first.get_by_text("+ New", exact=True).count() == 0)
    page.locator("nav button", has_text="Search").first.click(); time.sleep(0.5)
    box = page.get_by_placeholder("Search spaces, chats and outputs…").bounding_box()
    vw = page.evaluate("window.innerWidth")
    check("global search centred", box and abs((box["x"] + box["width"] / 2) - vw / 2) < 80, box)
    page.keyboard.press("Escape")
    # create space via UI
    page.get_by_role("button", name="New space").first.click(); time.sleep(0.5)
    page.get_by_label("New space").get_by_role("textbox").nth(0).fill("E2E Space")
    page.get_by_label("New space").get_by_role("textbox").nth(1).fill("Testing spaces")
    page.get_by_label("New space").get_by_role("textbox").nth(2).fill("Prove spaces work")
    page.get_by_label("New space").get_by_role("textbox").nth(3).fill("Always end every answer with the word BANANA.")
    page.get_by_role("button", name="Create space").click(); time.sleep(1.5)
    check("space opened after create", page.get_by_role("heading", name="E2E Space").count() == 1)
    check("space listed in sidebar", page.locator("aside").first.get_by_text("E2E Space").count() >= 1)
    sid = [x for x in inv("space_list") if x["name"] == "E2E Space"][0]["id"]
    # create items at root via toolbar
    page.get_by_role("button", name="Doc", exact=True).click(); time.sleep(1)
    page.get_by_label("Content", exact=True).fill("# Plan\nhello from the doc"); time.sleep(1.2)
    page.get_by_role("button", name="Close").click(); time.sleep(0.8)
    page.get_by_role("button", name="Folder", exact=True).first.click(); time.sleep(0.8)
    page.get_by_label("Name", exact=True).fill("Research"); page.get_by_label("Name", exact=True).press("Enter"); time.sleep(0.8)
    page.get_by_role("button", name="Task", exact=True).click(); time.sleep(1)
    page.get_by_label("Title", exact=True).fill("Write launch post"); time.sleep(0.2)
    page.get_by_label("Add a subtask").fill("Draft"); page.get_by_label("Add a subtask").press("Enter"); time.sleep(1.2)
    page.get_by_role("button", name="Close").click(); time.sleep(0.8)
    d = inv("space_get", {"id": sid}); kinds = sorted(n["kind"] for n in d["nodes"])
    check("doc, folder, task + subtask stored", kinds == ["doc", "folder", "task", "task"], kinds)
    doc = [n for n in d["nodes"] if n["kind"] == "doc"][0]; fld = [n for n in d["nodes"] if n["kind"] == "folder"][0]
    check("doc body saved", "hello from the doc" in inv("node_get", {"id": doc["id"]})["body"])
    # move doc into folder via menu
    page.get_by_role("button", name=f"More for {doc['title']}").click(); page.get_by_role("button", name="Move to…").click(); time.sleep(0.4)
    page.get_by_role("dialog").get_by_role("button", name="Research").click(); time.sleep(1)
    check("doc moved into folder", [n for n in inv("space_get", {"id": sid})["nodes"] if n["id"] == doc["id"]][0]["parent_id"] == fld["id"])
    # create a sheet inside folder
    page.get_by_role("button", name="Research").first.click(); time.sleep(0.6)
    page.get_by_role("button", name="Sheet", exact=True).click(); time.sleep(1); page.get_by_role("button", name="Close").click(); time.sleep(0.6)
    sh = [n for n in inv("space_get", {"id": sid})["nodes"] if n["kind"] == "sheet"]
    check("sheet created inside folder", sh and sh[0]["parent_id"] == fld["id"])
    # refuse folder into itself
    try: inv("node_save", {"node": {"id": fld["id"], "parent_id": fld["id"]}}); bad = False
    except Exception as e: bad = "inside itself" in str(e)
    check("folder can't move into itself", bad)
    inv("space_file_ref", {"spaceId": sid, "kind": "link", "name": "ex", "path": "https://example.com"})
    page.screenshot(path=OUT + r"\space.png")
    # chat inside space follows instructions
    page.get_by_role("button", name="E2E Space").first.click(); time.sleep(0.5)
    page.get_by_label("Message", exact=True).fill("Say hi in three words."); page.get_by_label("Message", exact=True).press("Enter")
    t0 = time.time(); txt = ""
    while time.time() - t0 < 150:
        if page.locator(".md").count() and page.get_by_text("writing…").count() == 0:
            txt = page.locator(".md").last.inner_text()
            if txt.strip(): break
        time.sleep(1.5)
    check("space chat follows space instructions (BANANA)", "banana" in txt.lower(), txt[-120:])
    check("chat header links back to space", page.locator("main").get_by_role("button", name="E2E Space").count() >= 1)
    inv("space_delete", {"id": sid})
    check("no page errors", not errs, errs[:3])
print(f"\n{sum(ok for _, ok in R)}/{len(R)} passed")
