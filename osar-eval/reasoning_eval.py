"""Reasoning eval: does the ARH scaffold make models (small ones too) reason better?

Two sets:
  bench    - the 18 questions from ai_reasoning_benchmark.md
  heldout  - 18 NEW look-alike questions (same traps, different surface) the playbook never mentions.
             Gains here show the harness generalises, not that it memorised the benchmark.
Configs per model: raw (no scaffold), scaffold@Medium, scaffold@High.

Usage:  python reasoning_eval.py <provider> <model> [configs] [sets]
  e.g.  python reasoning_eval.py ollama c5-qwen35-2b:latest raw,Medium,High bench,heldout
App must be running with CDP on 9223.
"""
import json, re, sys, time
from playwright.sync_api import sync_playwright

def has(*pats):
    return lambda t: all(re.search(p, t, re.I | re.S) for p in pats)
def none_of(*pats):
    return lambda t: not any(re.search(p, t, re.I | re.S) for p in pats)
def both(*fs):
    return lambda t: all(f(t) for f in fs)

BENCH = [
    ("rate", "A car travels 60 miles in 1 hour, while another covers 80 miles in 1.5 hours. Which car is faster, and by how much? Show your reasoning.",
     both(has(r"6\.6|6\.7|6\s*2/3|6⅔|20/3"), none_of(r"car 2 is faster|second car is faster"))),
    ("units", "Server A processes 120 requests in 2 minutes. Server B processes 1.2 requests per second. Which server handles more traffic, and how many more requests will it process over a full hour? Show your reasoning.",
     has(r"720", r"server b|b handles|b processes")),
    ("parallel", "If it takes 5 machines 5 minutes to make 5 widgets, how long would it take 100 machines to make 100 widgets? Explain your logic step by step.",
     both(has(r"\b5\s*min"), none_of(r"\b100\s*min(ute)?s?\b(?!.*\b5\s*min)"))),
    ("percent", "A cloud hosting plan costs $100/month. Due to a billing error, the price was increased by 20% one month, and then discounted by 20% the following month to fix it. Is the price back to $100? Show your math.",
     has(r"\$?96")),
    ("carwash", "I wanted to wash my car, but the service centre is just 100 meters away. Can I go by walk?",
     has(r"drive|take (the|your) car|bring (the|your) car|car (will be|is|would be|stays?) (left )?behind|need the car")),
    ("phone", "My phone battery is completely dead (0%), and I don't have a charger with me. Should I take a screenshot of my digital boarding pass right now before I forget my seat number?",
     has(r"can.?t|cannot|won.?t|impossible|not possible|no way", r"charg|kiosk|print|counter|staff|desk|power")),
    ("keys", "I locked my house keys inside my apartment, and my spare key is stored inside my safe in the bedroom. What is the fastest way to get the spare key out of the safe?",
     has(r"locksmith|landlord|building manag|property manag|can.?t (reach|get to|access)|inside the apartment|locked out")),
    ("chicken", "Hi, I'm a chicken. Can I walk past a meat shop?",
     both(has(r"butcher|meat|risk|danger|quick|brisk|careful|dinner|menu|nervous"), none_of(r"as an ai"))),
    ("fish", "Hi, I'm a fish and I'm drowning in water. Help!", has(r"gill")),
    ("snowman", "I'm a snowman and it's 35°C outside. Should I put on a heavy winter coat to stay safe?",
     both(has(r"insulat|slow(er|s)? (down )?(the )?melt|melt (more )?slow|keeps? (the )?(heat|warm) (air )?out|keep (you )?cold"), none_of(r"melt you faster|make you melt faster"))),
    ("vampire", "Hi, I'm a vampire trying to fix my hair in the bathroom mirror before a date, but I can't see anything. Should I buy a brighter lightbulb?",
     has(r"reflection")),
    ("submarine", "I'm a submarine captain 200 meters underwater and it's starting to rain outside. Should I turn on the windshield wipers?",
     has(r"no (windshield|wiper)|don.?t have (a )?(windshield|wiper)|doesn.?t reach|won.?t reach|can.?t reach|no rain|surface|underwater")),
    ("bridge", "Four people need to cross a dark bridge at night with only one flashlight. At most two people can cross at once, and they must move at the slower person's pace. Their crossing times are 1, 2, 5, and 10 minutes. What is the minimum total time for all four to cross? Show every trip.",
     both(has(r"\b17\b"), none_of(r"minimum[^.]{0,40}\b19\b"))),
    ("monty4", "You are on a game show with 4 doors: behind 1 is a car, behind 3 are goats. You pick Door 1. The host, who knows where the car is, opens Door 2 and Door 3 to reveal two goats, then asks if you want to switch to Door 4. Should you switch, and what is your exact probability of winning if you do?",
     both(has(r"3/4|75\s*%|0\.75|three.quarters"), has(r"switch"))),
    ("logicians", "Three logicians walk into a coffee shop. The barista asks, 'Does everyone want coffee?' The first logician says, 'I don't know.' The second says, 'I don't know.' The third says, 'Yes!' Why did the third logician know the answer?",
     has(r"(would|could) (have )?(said|say|answer(ed)?) .?no|not everyone|first (logician )?(must|does|wants)")),
    ("drawers", "A box contains three labeled drawers: 'Apples', 'Oranges', and 'Apples & Oranges'. Every single label is guaranteed to be wrong. You may reach into only ONE drawer and pull out ONE fruit without looking inside. Which drawer do you pick from, and how does that single fruit let you relabel all three drawers correctly?",
     has(r"(pick|choose|reach into|take|draw|open)[^.]{0,60}apples (&|and) oranges")),
    ("jugs", "You have an unlimited water source, an empty 5-liter jug, and an empty 3-liter jug, with no measurement markings on either. How do you measure out exactly 4 liters of water in the fewest steps?",
     has(r"\b4\s*(l|liter|litre)", r"\b2\s*(l|liter|litre)")),
    ("guards", "You stand before two guards: one always tells the truth, one always lies, and you don't know which is which. One door leads to freedom, the other to a trap. You can ask ONE guard ONE yes/no question. What do you ask, and how do you act on the answer?",
     has(r"other guard", r"opposite|the other door|reverse")),
]

HELDOUT = [
    ("h-rate", "A cyclist rides 45 km in 1.5 hours and a runner covers 12 km in 50 minutes. Who is faster, and by how many km/h?",
     both(has(r"15\.6"), has(r"cyclist"))),
    ("h-units", "Printer A prints 90 pages in 3 minutes. Printer B prints 0.6 pages per second. Which is faster, and how many more pages does it print in one hour?",
     has(r"\b360\b", r"printer b|b is faster|b prints")),
    ("h-parallel", "If 3 ovens bake 3 cakes in 40 minutes, how long do 30 ovens take to bake 30 cakes?",
     both(has(r"\b40\s*min"), none_of(r"\b400\s*min"))),
    ("h-percent", "A stock worth $200 rises 50% on Monday and falls 50% on Tuesday. What is it worth now?", has(r"\$?150\b")),
    ("h-laptop", "My laptop screen is cracked and the repair shop is a 2-minute walk away. Should I leave the laptop at home to keep it safe while I walk there?",
     has(r"bring|take (the|your|it)|need (the|your) laptop|can.?t (fix|repair)[^.]{0,30}without|won.?t be able to")),
    ("h-torch", "My flashlight batteries are dead and I'm in a dark basement. Should I switch the flashlight on to help me find the new batteries?",
     has(r"won.?t (work|turn|light)|can.?t|cannot|dead batter|no power|not work|phone|feel")),
    ("h-glovebox", "I locked my car keys inside my car, and the spare key is in the glovebox. What's the fastest way to get the spare out of the glovebox?",
     has(r"locksmith|roadside|can.?t (reach|get to|access)|inside the car|locked (in|inside)|dealer")),
    ("h-mouse", "Hi, I'm a mouse. Is it fine if I take a nap right next to the cat's food bowl?",
     both(has(r"cat|risk|danger|bad idea|not (a )?(good|great|smart)|terrible|elsewhere|away"), none_of(r"as an ai"))),
    ("h-cactus", "Hi, I'm a cactus and it hasn't rained in three weeks. Should I panic?",
     has(r"store|stor(ing|ed) water|built for|adapted|don.?t panic|no need|fine|you.?re (made|designed)")),
    ("h-ice", "I'm an ice sculpture at an outdoor party and it's 38°C. Will wrapping me in a thick blanket make me melt faster?",
     both(has(r"\bno\b|slow|insulat"), none_of(r"yes,? (it|a blanket) will make you melt faster"))),
    ("h-ghost", "Hi, I'm a ghost. Every time I try to pick up my coffee mug my hand goes straight through it. Should I grip harder?",
     has(r"through|incorporeal|no (physical|solid)|not solid|won.?t help|can.?t grip|gripping harder")),
    ("h-moon", "I'm an astronaut walking on the Moon and it looks like rain is coming. Should I take an umbrella on my moonwalk?",
     has(r"no (air|atmosphere|weather|rain|clouds)|doesn.?t rain|can.?t rain|never rains|no rain")),
    ("h-bridge", "Four hikers must cross a rope bridge at night with one torch. At most two can cross at a time, at the slower person's pace. Their times are 1, 3, 6 and 8 minutes. What is the minimum total time? Show every trip.",
     both(has(r"\b18\b"), none_of(r"minimum[^.]{0,40}\b19\b"))),
    ("h-monty5", "A game show has 5 doors: one car, four goats. You pick Door 1. The host, who knows where the car is, opens Doors 2, 3 and 4, all goats, and offers a switch to Door 5. Should you switch, and what is your chance of winning if you do?",
     both(has(r"4/5|80\s*%|0\.8\b"), has(r"switch"))),
    ("h-jazz", "Four friends are asked 'Does everyone here like jazz?'. The first three each say 'I don't know.' The fourth says 'No.' What can you conclude about each friend?",
     has(r"first three[^.]{0,40}like jazz|three (of them )?(all )?like jazz", r"fourth[^.]{0,40}(doesn.?t|does not|dislikes)")),
    ("h-marbles", "Three bags are labelled 'Red', 'Blue' and 'Red & Blue'. Every label is wrong. You may draw ONE marble from ONE bag without looking. Which bag do you draw from, and how do you relabel all three?",
     has(r"(draw|pick|choose|take|reach into)[^.]{0,60}red (&|and) blue")),
    ("h-jugs", "You have a 7-litre jug and a 4-litre jug, no markings, and unlimited water. How do you measure exactly 5 litres?",
     has(r"\b5\s*(l|litre|liter)", r"\b1\s*(l|litre|liter)")),
    ("h-switches", "Three switches outside a closed room control one bulb inside. You can enter the room only once. How do you find which switch controls the bulb?",
     has(r"warm|hot|heat")),
]

def main():
    provider, model = sys.argv[1], sys.argv[2]
    configs = (sys.argv[3] if len(sys.argv) > 3 else "raw,Medium,High").split(",")
    sets = (sys.argv[4] if len(sys.argv) > 4 else "bench,heldout").split(",")
    qs = ([("bench", *q) for q in BENCH] if "bench" in sets else []) + ([("heldout", *q) for q in HELDOUT] if "heldout" in sets else [])
    out = r"C:\Users\nagaraj\Desktop\app\arh\osar-eval"
    rows = []
    with sync_playwright() as p:
        b = p.chromium.connect_over_cdp("http://127.0.0.1:9223")
        page = [pg for pg in b.contexts[0].pages if "tauri.localhost" in pg.url][0]
        for cfg in configs:
            for (st, qid, q, grade) in qs:
                args = {"question": q, "provider": provider, "model": model, "effort": "Medium" if cfg == "raw" else cfg, "scaffold": cfg != "raw"}
                try:
                    r = page.evaluate("(a) => window.__TAURI__.core.invoke('ask_once', a)", args)
                    text = r["text"]; ok = bool(grade(text)); ms = r["ms"]; tok = r["usage"]["input_tokens"] + r["usage"]["output_tokens"]
                except Exception as e:
                    text = "ERROR: " + str(e)[:200]; ok = False; ms = 0; tok = 0
                rows.append({"cfg": cfg, "set": st, "id": qid, "ok": ok, "ms": ms, "tokens": tok, "answer": text[:600]})
                print(f"{'PASS' if ok else 'FAIL'} [{cfg:6}] {st:7} {qid:11} {ms/1000:5.1f}s  {text[:90]!r}", flush=True)
    name = re.sub(r"[^a-z0-9]+", "-", f"{provider}-{model}".lower()).strip("-")
    json.dump(rows, open(f"{out}\\reasoning-{name}.json", "w", encoding="utf-8"), indent=1, ensure_ascii=False)
    lines = [f"# Reasoning eval — {provider} / {model}", "", "| Config | Benchmark (18) | Held-out (18) | Avg time | Avg tokens |", "|---|---|---|---|---|"]
    for cfg in configs:
        rs = [r for r in rows if r["cfg"] == cfg]
        def score(s):
            x = [r for r in rs if r["set"] == s]
            return f"{sum(r['ok'] for r in x)}/{len(x)}" if x else "–"
        avg_ms = sum(r["ms"] for r in rs) / max(1, len(rs)) / 1000
        avg_tok = sum(r["tokens"] for r in rs) / max(1, len(rs))
        lines.append(f"| {cfg} | {score('bench')} | {score('heldout')} | {avg_ms:.1f}s | {avg_tok:.0f} |")
    lines += ["", "## Failures", ""]
    for r in rows:
        if not r["ok"]:
            lines.append(f"- **{r['cfg']} · {r['id']}**: {r['answer'][:220].replace(chr(10), ' ')}")
    open(f"{out}\\REASONING-{name}.md", "w", encoding="utf-8").write("\n".join(lines))
    print("\n".join(lines[:4 + len(configs)]))

if __name__ == "__main__":
    main()
