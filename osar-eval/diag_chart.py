import time, json
from playwright.sync_api import sync_playwright

with sync_playwright() as p:
    b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
    page = b.contexts[0].pages[0]
    page.reload(); page.wait_for_load_state("domcontentloaded"); time.sleep(2)
    page.locator("nav button", has_text="Jobs").click()
    page.wait_for_selector("button:has-text('Create hello.html')", timeout=10000)
    page.locator("button:has-text('Create hello.html')").first.click()
    time.sleep(1)
    chips = page.locator("button:has-text('.echarts.json')").count()
    print("chart chips in job detail:", chips)
    page.locator("button:has-text('revenue.echarts.json')").first.click()
    time.sleep(2)
    # what does the fixed drawer contain?
    drawer = page.evaluate("""() => {
        const panels = [...document.querySelectorAll('div.fixed')];
        return panels.map(p => p.innerText.slice(0, 200));
    }""")
    print("fixed panels:", json.dumps(drawer, indent=1))
    # direct artifact command test
    res = page.evaluate("""async () => {
        try {
            const jobs = await window.__TAURI__.core.invoke('list_jobs', {status:null, limit:50});
            const j = jobs.find(x => (x.title||'').includes('hello.html'));
            const v = await window.__TAURI__.core.invoke('read_artifact', {jobId: j.id, path: 'revenue.echarts.json'});
            return {ok:true, bytes:v.bytes, head:v.text.slice(0,60), jobId:j.id};
        } catch(e) { return {ok:false, err:String(e)}; }
    }""")
    print("artifact cmd:", res)
    b.close()
