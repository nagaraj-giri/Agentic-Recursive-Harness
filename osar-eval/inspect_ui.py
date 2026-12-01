"""Inspect the live ARH UI state via CDP (what the page shows vs what the DB recorded)."""
import json
import os
import sqlite3
import time
from playwright.sync_api import sync_playwright

with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = b.contexts[0].pages[0]
    info = page.evaluate("""() => {
        const chats = JSON.parse(localStorage.getItem('arh.chats') || '[]');
        return {
            cursor: !!document.querySelector('.cursor'),
            dom_assistants: [...document.querySelectorAll('.msg-assistant .md')].map(e => e.textContent.slice(0, 60)),
            chats: chats.slice(0, 4).map(c => ({ id: c.id, title: c.title, n: c.messages.length,
                last: c.messages.length ? { role: c.messages[c.messages.length-1].role, streaming: c.messages[c.messages.length-1].streaming, head: (c.messages[c.messages.length-1].content||'').slice(0, 60) } : null })),
        };
    }""")
    print(json.dumps(info, indent=1))
    b.close()

c = sqlite3.connect(os.path.join(os.environ["APPDATA"], "com.raj.arh", "osar", "osar.db"))
print("recent usage (id, at, provider, ok, ms, in_tok, out_tok):")
for r in c.execute("select id, at, provider, ok, ms, in_tok, out_tok from usage order by id desc limit 5"):
    print(" ", r, time.strftime("%H:%M:%S", time.localtime(r[1] / 1000)))
