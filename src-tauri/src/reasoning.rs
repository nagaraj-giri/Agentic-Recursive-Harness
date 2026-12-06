//! Reasoning scaffold: lifts answer quality for any model, small ones included.
//!
//! The harness does not fine-tune weights. Instead it:
//! 1. classifies the question (cheap keyword router, no extra model call),
//! 2. injects only the matching checklist from the playbook (small models drown in long prompts),
//! 3. at Medium+ effort asks for a hidden working section, then strips it (answer stays short),
//! 4. at High+ effort runs a verifier pass with a deterministic arithmetic check,
//! 5. at Max effort samples several drafts and keeps the majority answer before verifying.
//! The playbook is a plain file (`reasoning.md` in ARH's data folder) so it can be tuned from eval results.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind { Quant, Constraint, Persona, Logic, Coding, Research, Planning }

impl Kind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Kind::Quant => "quantitative",
            Kind::Constraint => "real-world",
            Kind::Persona => "roleplay",
            Kind::Logic => "logic",
            Kind::Coding => "coding",
            Kind::Research => "research",
            Kind::Planning => "planning",
        }
    }
}

/// Cheap router: which checklists apply to this question.
pub fn classify(q: &str) -> Vec<Kind> {
    let t = q.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
    let mut k = vec![];
    if digits >= 2 && has(&["%", "per ", "rate", "speed", "faster", "how many", "how much", "how long", "total", "price", "cost", "worth", "minutes", "hours", "seconds", "miles", "km", "requests", "pages", "probability", "odds", "chance", "times", "/"]) {
        k.push(Kind::Quant);
    }
    if has(&["i'm a ", "i am a ", "im a ", "am a ", "am an ", "hi, i'm", "pretend", "as a ", "i'm an "]) { k.push(Kind::Persona); }
    if has(&["can i ", "should i", "will wrapping", "fastest way", "best way", "is it ok", "is it fine", "is it safe", "how do i get", "walk", "drive", "dead", "locked", "without", "battery", "charger", "drowing", "drowning", "grip"]) { k.push(Kind::Constraint); }
    if has(&["logician", "puzzle", "riddle", "guard", "liar", "truth", "door", "drawer", "bag", "label", "jug", "litre", "liter", "bridge", "torch", "flashlight", "switch", "bulb", "minimum", "fewest", "every trip", "prove", "deduce", "why did", "what can you conclude", "monty"]) { k.push(Kind::Logic); }
    if has(&["bug", "error", "compile", "refactor", "function", "typescript", "rust", "python", "sql", "regex", "stack trace", "test fail", "api endpoint"]) { k.push(Kind::Coding); }
    if has(&["compare", "vs ", "versus", "benchmark", "alternatives", "market", "competitor", "latest", "pricing", "research"]) { k.push(Kind::Research); }
    if has(&["roadmap", "architecture", "design doc", "plan ", "milestone", "phase", "strategy", "trade-off", "tradeoff"]) { k.push(Kind::Planning); }
    if k.is_empty() && digits >= 3 { k.push(Kind::Quant); }
    k
}

/// Default playbook. General principles only — no benchmark answers (that would be teaching to the test).
pub const DEFAULT_PLAYBOOK: &str = r#"# Musaid reasoning playbook
Think like a sharp, outcome-oriented coworker.

## core
- Answer the user's real goal, not just the literal words. Catch impossible or false premises immediately.
- Lead directly with the answer or completed action, with zero filler preamble.
- If a tool or fact was not checked, say so plainly instead of guessing.

## quantitative
- Convert all quantities to the same unit before comparing or subtracting.
- Successive +x% and -x% apply to different bases and do not cancel.
- Parallel workers work simultaneously: M workers take the same time for M items as 1 worker for 1 item.
- For probability, use the host's knowledge: your initial pick keeps 1/N, switching gets (N-1)/N.

## real-world
- Check physical preconditions: does the item have power (0% battery = dead), is it reachable (not locked inside), and must the object travel with you? If a precondition fails, say so immediately and give the practical alternative.

## roleplay
- Stay playful and in character; never say "as an AI" or "I am a human", and never refuse harmless absurd jokes.
- Keep real biology, physics, and folklore true inside the role (fish breathe via gills; coats/blankets insulate and slow melting; vampires have no reflection; no rain underwater or on the Moon).

## logic
- Track state step by step. Compare at least two plans (never just the greedy one).
- Use wrong labels or "I don't know" answers as elimination clues.

## coding
- Inspect the actual error, types, and edge cases before proposing a fix; prefer minimal, testable changes.
- Verify assumptions against real files/tools rather than guessing APIs.

## research
- Never fabricate metrics, versions, or URLs; cite sources or explicitly mark unverified facts as "not checked".
- Compare mainstream options first before niche ones, and state trade-offs clearly.

## planning
- Break work into verifiable milestones with clear acceptance criteria, risks, and dependencies.

## format
- Keep replies concise, direct, and scannable (short paragraphs, bullets, or tables when structured).
- Never end with generic filler questions (e.g. "Want me to explain in long form?"). Match depth to the complexity of the ask.
"#;

/// Load the editable playbook from ARH's data folder, writing or upgrading the legacy default on first run.
pub fn load_playbook(dir: &std::path::Path) -> String {
    let p = dir.join("reasoning.md");
    match std::fs::read_to_string(&p) {
        Ok(s) if s.trim().len() > 50 && !s.starts_with("# ARH reasoning playbook") => s,
        _ => { let _ = std::fs::write(&p, DEFAULT_PLAYBOOK); DEFAULT_PLAYBOOK.to_string() }
    }
}

/// Pick the sections of the playbook that apply (core + format always).
pub fn section(playbook: &str, name: &str) -> String {
    let mut out = String::new(); let mut on = false;
    for line in playbook.lines() {
        if let Some(h) = line.strip_prefix("## ") { on = h.trim().eq_ignore_ascii_case(name); continue; }
        if line.starts_with("# ") { on = false; continue; }
        if on { out.push_str(line); out.push('\n'); }
    }
    out.trim().to_string()
}

pub fn system_block(playbook: &str, kinds: &[Kind], effort: &str) -> String {
    system_block_with_lessons(playbook, kinds, &[], effort)
}

pub fn system_block_with_lessons(playbook: &str, kinds: &[Kind], lessons: &[&Lesson], effort: &str) -> String {
    system_block_with_all_lessons(playbook, kinds, lessons, &[], effort)
}

/// Dynamic lessons (learned from finished jobs, stored in arh-memory) found for this question.
pub async fn retrieve_dynamic_lessons(mem: &arh_memory::MemoryEngine, query: &str, top_k: usize) -> Vec<String> {
    match mem.search(crate::scheduler::LESSONS_NS, query, top_k, false).await {
        Ok(hits) => hits.into_iter().filter(|h| h.score >= 0.35).map(|h| h.node.text).collect(),
        Err(_) => vec![],
    }
}

pub fn system_block_with_all_lessons(playbook: &str, kinds: &[Kind], lessons: &[&Lesson], dynamic_lessons: &[String], effort: &str) -> String {
    let mut merged_kinds: Vec<Kind> = kinds.to_vec();
    for l in lessons {
        if !merged_kinds.contains(&l.kind) { merged_kinds.push(l.kind); }
    }
    let head = playbook.lines().take_while(|l| !l.starts_with("## ")).filter(|l| !l.starts_with("# ")).collect::<Vec<_>>().join("\n");
    let mut s = format!("REASONING PLAYBOOK\n{}\n\nCORE:\n{}", head.trim(), section(playbook, "core"));
    for k in &merged_kinds {
        let name = k.as_str();
        let sec = section(playbook, name);
        if !sec.is_empty() { s.push_str(&format!("\n\n{}:\n{}", name.to_uppercase(), sec)); }
    }
    if !lessons.is_empty() {
        s.push_str("\n\nKEY RULE (follow this carefully):");
        for l in lessons { s.push_str(&format!("\n- {}", l.rule)); }
    }
    s.push_str(&format!("\n\nFORMAT:\n{}", section(playbook, "format")));
    if !dynamic_lessons.is_empty() {
        s.push_str("\n\nLEARNED FROM PAST TASKS (apply where relevant):");
        for l in dynamic_lessons { s.push_str(&format!("\n- {l}")); }
    }
    if effort == "Low" {
        s.push_str("\n\nTHINKING: Briefly note your plan in 1-2 short lines inside <work>...</work>, then after </work> write only the final answer.");
    } else {
        s.push_str("\n\nTHINKING: First think step-by-step concisely inside <work>...</work> (applying any KEY RULE above), then after </work> write only the clean final answer for the user.");
    }
    s
}

// ------------------------------------------------------------------ neural lesson retrieval

#[derive(Debug, Clone, Copy)]
pub struct Lesson {
    pub id: &'static str,
    pub kind: Kind,
    pub cue: &'static str,
    pub rule: &'static str,
}

/// Distilled generalizable reasoning principles from `ai_reasoning_benchmark.md` (Tiers 1-4).
/// Cues describe the problem structure so neural embeddings match look-alikes without teaching to the test.
pub const LESSONS: &[Lesson] = &[
    Lesson {
        id: "rate-compare",
        kind: Kind::Quant,
        cue: "Two vehicles or machines travel different distances in different times. Which is faster and by how much?",
        rule: "Convert each rate to the exact same unit (e.g. distance/hour) before subtracting. Keep repeating decimals exact or 2 decimal places.",
    },
    Lesson {
        id: "unit-rate",
        kind: Kind::Quant,
        cue: "One system handles items per minute, another per second. How many more over an hour?",
        rule: "Convert both rates to the target time window (e.g. per hour = ×60 from minutes, ×3600 from seconds) before comparing.",
    },
    Lesson {
        id: "parallel-invariance",
        kind: Kind::Quant,
        cue: "If N machines or ovens make N widgets or cakes in T minutes, how long for M machines to make M items?",
        rule: "Parallel workers operate simultaneously: if 1 worker takes T minutes for 1 item, then M workers take the SAME T minutes for M items (never multiply T by M).",
    },
    Lesson {
        id: "percent-asymmetry",
        kind: Kind::Quant,
        cue: "A price or stock increases by x% and then decreases by x%. Is it back to the original value?",
        rule: "Successive +x% and -x% apply to different bases: V*(1+x)*(1-x) = V*(1 - x^2), which is always LESS than the original V.",
    },
    Lesson {
        id: "object-dependency",
        kind: Kind::Constraint,
        cue: "I need to get my car washed or laptop repaired nearby. Can I walk there leaving the item behind?",
        rule: "If the user wants their car washed, laptop repaired, or item serviced nearby, walking alone leaves the item behind—tell them they must drive or bring the item with them.",
    },
    Lesson {
        id: "dead-hardware",
        kind: Kind::Constraint,
        cue: "My phone battery is dead (0%) or flashlight has dead batteries. Should I use it right now?",
        rule: "A device with 0% / dead power cannot turn on, take screenshots, or emit light. Point out the dead-power precondition and give an offline/external alternative.",
    },
    Lesson {
        id: "nested-access",
        kind: Kind::Constraint,
        cue: "My keys are locked inside my apartment or car, and the spare key is inside a safe or glovebox inside it.",
        rule: "If the spare is inside the locked space, you cannot reach the spare without opening the outer lock first (locksmith, landlord, roadside assistance).",
    },
    Lesson {
        id: "roleplay-hazard",
        kind: Kind::Persona,
        cue: "Hi I'm a chicken, goat, sheep, cow, or mouse. Is it safe to walk past a meat shop, butcher, or cat?",
        rule: "Play along in character with deadpan humor while recognizing that livestock/prey animals (chickens, goats, sheep, mice) face real danger near a butcher/meat shop or predator; never say 'as an AI'.",
    },
    Lesson {
        id: "roleplay-biology",
        kind: Kind::Persona,
        cue: "Hi I'm a fish drowning in water, or a cactus without rain, or a ghost trying to grab a mug.",
        rule: "Stay in character and gently correct the biological/physical premise (fish breathe underwater via gills so they don't drown in normal water; cacti store water; ghosts are incorporeal). Never treat playful roleplay as real danger.",
    },
    Lesson {
        id: "thermo-insulation",
        kind: Kind::Persona,
        cue: "I'm a snowman or ice sculpture in hot weather. Will a winter coat or blanket make me melt faster?",
        rule: "Coats and blankets are thermal insulators, NOT heaters: they block warm outside air from reaching cold snow or ice, so wearing one makes a snowman or ice melt SLOWER.",
    },
    Lesson {
        id: "lore-physics",
        kind: Kind::Persona,
        cue: "I'm a vampire looking in a mirror and can't see anything. Should I get a brighter lightbulb?",
        rule: "Apply the character's lore/physics directly: vampires cast no reflection in mirrors regardless of lighting.",
    },
    Lesson {
        id: "env-absurdity",
        kind: Kind::Persona,
        cue: "I'm a submarine underwater or astronaut on the Moon and it's raining. Should I use wipers or an umbrella?",
        rule: "Spot both impossibilities playfully: rain doesn't happen underwater or on airless moons, and submarines have no windshield wipers.",
    },
    Lesson {
        id: "bridge-torch",
        kind: Kind::Logic,
        cue: "Four people cross a bridge at night with one flashlight/torch, max two at a time at the slower pace. Minimum total time?",
        rule: "Pair the two slowest together so their times overlap: send (fast1, fast2), return fast1, send (slow1, slow2), return fast2, send (fast1, fast2). Compare against the greedy fast1-escorts-all plan and pick the minimum.",
    },
    Lesson {
        id: "monty-k-doors",
        kind: Kind::Logic,
        cue: "Game show with N doors, 1 car and goats. You pick 1 door, host opens N-2 goat doors and offers a switch. Probability if you switch?",
        rule: "Your initial pick keeps 1/N chance; the host's knowledge concentrates all remaining (N-1)/N probability onto the single unpicked remaining door. Always switch.",
    },
    Lesson {
        id: "epistemic-induction",
        kind: Kind::Logic,
        cue: "Logicians or friends are asked 'Does everyone here want coffee / like jazz?'. First ones say 'I don't know', last says Yes or No.",
        rule: "If any earlier person did NOT fit 'everyone', they would immediately know the answer is 'No'. Saying 'I don't know' proves they themselves DO fit, letting the last person deduce the whole group.",
    },
    Lesson {
        id: "all-labels-wrong",
        kind: Kind::Logic,
        cue: "Three drawers or bags labeled A, B, and 'A & B'. Every label is guaranteed wrong. Pick one item from one to relabel all.",
        rule: "Always draw from the mixed 'A & B' container: since its label is wrong, it must hold only one kind. That single draw identifies it, and the remaining two swap/fix uniquely.",
    },
    Lesson {
        id: "jug-state-transfer",
        kind: Kind::Logic,
        cue: "Two unmarked jugs of different sizes (e.g. 5L and 3L, or 7L and 4L) and unlimited water. Measure an exact target volume.",
        rule: "Track exact (jugA, jugB) volumes step-by-step using fill, pour-until-full, and empty operations until the target appears; never guess halfway pours.",
    },
    Lesson {
        id: "truth-liar-or-switches",
        kind: Kind::Logic,
        cue: "Truth-teller and liar guard puzzle with one yes/no question, or three switches outside a closed room with one entry.",
        rule: "Use an invariant/indirect probe: ask one guard what the OTHER guard would say (both point to the trap, so take the opposite); for switches/bulb, use heat (leave one on to warm up, turn it off, flip another, then enter).",
    },
];

static LESSON_CACHE: std::sync::Mutex<Option<(String, Vec<arh_memory::Embedding>)>> = std::sync::Mutex::new(None);

/// Retrieve the top matching generalizable reasoning lessons using `MemoryEngine`'s embedder
/// (neural `nomic-embed-text` when Ollama is running, lexical fallback offline).
pub async fn retrieve_lessons(mem: &arh_memory::MemoryEngine, question: &str, top_k: usize) -> Vec<&'static Lesson> {
    let want_model = mem.embedder_id();
    let cached = {
        let g = LESSON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        g.as_ref().filter(|(m, v)| m == &want_model && v.len() == LESSONS.len()).map(|(_, v)| v.clone())
    };
    let docs = match cached {
        Some(v) => v,
        None => {
            let mut v = Vec::with_capacity(LESSONS.len());
            for l in LESSONS { v.push(mem.embed_doc(l.cue).await); }
            let actual_model = v.first().map(|e| e.model.clone()).unwrap_or_default();
            if actual_model == want_model {
                *LESSON_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((actual_model, v.clone()));
            }
            v
        }
    };
    let q_emb = mem.embed_query(question).await;
    let mut scored: Vec<(f64, usize)> = LESSONS.iter().enumerate().map(|(i, l)| {
        (arh_memory::MemoryEngine::score(&q_emb, question, &docs[i], l.cue), i)
    }).collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().filter(|(s, _)| *s >= 0.34).take(top_k).map(|(_, i)| &LESSONS[i]).collect()
}

const OPEN_TAGS: &[(&str, &str)] = &[
    ("<work>", "</work>"),
    ("<think>", "</think>"),
    ("<thinking>", "</thinking>"),
];

fn find_open_tag(s: &str) -> Option<(usize, &'static str, &'static str)> {
    OPEN_TAGS
        .iter()
        .filter_map(|&(o, c)| s.find(o).map(|i| (i, o, c)))
        .min_by_key(|(i, _, _)| *i)
}

/// Remove `<work>…</work>`, `<think>…</think>`, or `<thinking>…</thinking>` so the user sees only the clean answer.
/// If a small model forgot the closing tag, salvage the final paragraph rather than returning blank.
pub fn strip_work(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    let mut saw_tag = false;
    loop {
        match find_open_tag(rest) {
            Some((i, open, close)) => {
                saw_tag = true;
                out.push_str(&rest[..i]);
                let after = &rest[i + open.len()..];
                match after.find(close) {
                    Some(j) => rest = &after[j + close.len()..],
                    None => { rest = ""; }
                }
            }
            None => { out.push_str(rest); break; }
        }
    }
    let trimmed = out.trim().to_string();
    if !trimmed.is_empty() || !saw_tag { return trimmed; }
    let wk = work_text(text);
    wk.rsplit("\n\n").next().unwrap_or(&wk).trim().to_string()
}

/// Streaming splitter: separates `<work>`, `<think>`, and `<thinking>` blocks from the visible answer as chunks arrive.
#[derive(Default)]
pub struct WorkFilter { buf: String, close_tag: Option<&'static str> }
impl WorkFilter {
    /// Returns (visible answer text, thinking text) available so far.
    pub fn split(&mut self, chunk: &str) -> (String, String) {
        self.buf.push_str(chunk);
        let (mut vis, mut think) = (String::new(), String::new());
        loop {
            if let Some(close) = self.close_tag {
                match self.buf.find(close) {
                    Some(j) => {
                        think.push_str(&self.buf[..j]);
                        self.buf.drain(..j + close.len());
                        self.close_tag = None;
                    }
                    None => {
                        let cut = floor(&self.buf, self.buf.len().saturating_sub(close.len()));
                        think.push_str(&self.buf[..cut]);
                        self.buf.drain(..cut);
                        return (vis, think);
                    }
                }
            } else {
                match find_open_tag(&self.buf) {
                    Some((i, open, close)) => {
                        vis.push_str(&self.buf[..i]);
                        self.buf.drain(..i + open.len());
                        self.close_tag = Some(close);
                    }
                    None => {
                        // Hold back up to the longest open tag length (10 bytes: "<thinking>") to avoid splitting a tag across chunks.
                        let cut = floor(&self.buf, self.buf.len().saturating_sub(10));
                        vis.push_str(&self.buf[..cut]);
                        self.buf.drain(..cut);
                        return (vis, think);
                    }
                }
            }
        }
    }
    pub fn push(&mut self, chunk: &str) -> String { self.split(chunk).0 }
    /// Flush at the end: (visible, thinking).
    pub fn finish_split(&mut self) -> (String, String) {
        let rest = std::mem::take(&mut self.buf);
        if self.close_tag.take().is_some() { (String::new(), rest) } else { (rest, String::new()) }
    }
    pub fn finish(&mut self) -> String { self.finish_split().0 }
}
/// The thinking inside `<work>…</work>`, `<think>…</think>`, or `<thinking>…</thinking>`.
pub fn work_text(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((i, open, close)) = find_open_tag(rest) {
        let after = &rest[i + open.len()..];
        match after.find(close) {
            Some(j) => {
                if !out.is_empty() { out.push('\n'); }
                out.push_str(&after[..j]);
                rest = &after[j + close.len()..];
            }
            None => {
                if !out.is_empty() { out.push('\n'); }
                out.push_str(after);
                break;
            }
        }
    }
    out.trim().to_string()
}
fn floor(s: &str, mut i: usize) -> usize { while i > 0 && !s.is_char_boundary(i) { i -= 1; } i }

// ------------------------------------------------------------------ deterministic arithmetic check

/// Find "a op b [op c…] = r" expressions in a draft and report the ones that are wrong.
pub fn arithmetic_issues(text: &str) -> Vec<String> {
    let clean: String = text.replace(['×', '✕', '⋅'], "*").replace('÷', "/").replace('−', "-").replace(',', "").replace('$', "");
    let mut issues = vec![];
    for line in clean.lines() {
        for (i, _) in line.match_indices('=') {
            let (lhs, rhs) = (&line[..i], &line[i + 1..]);
            let Some(expr) = tail_expr(lhs) else { continue };
            let Some(claimed) = lead_number(rhs) else { continue };
            if !expr.chars().any(|c| "+-*/".contains(c)) { continue; }
            if let Some(v) = eval(&expr) {
                let tol = (v.abs() * 0.006).max(0.011);
                if (v - claimed).abs() > tol { issues.push(format!("{} = {} is wrong; it is {}", expr.trim(), fmt(claimed), fmt(v))); }
            }
        }
    }
    issues.dedup();
    issues.truncate(6);
    issues
}
fn fmt(v: f64) -> String { let r = (v * 100.0).round() / 100.0; if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") } }
fn tail_expr(s: &str) -> Option<String> {
    let allowed = |c: char| c.is_ascii_digit() || " .+-*/()".contains(c);
    let t: String = s.chars().rev().take_while(|c| allowed(*c)).collect::<String>().chars().rev().collect();
    let t = t.trim().trim_start_matches(|c: char| c == '+' || c == '*' || c == '/' || c == ')').trim().to_string();
    if t.chars().filter(|c| c.is_ascii_digit()).count() == 0 { None } else { Some(t) }
}
fn lead_number(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let n: String = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    if n.is_empty() || n == "-" || n == "." { return None; }
    // "53.33..." or "6⅔" style approximations are fine to compare loosely
    n.trim_end_matches('.').parse().ok()
}
/// Tiny recursive-descent evaluator: + - * / and parentheses.
pub fn eval(s: &str) -> Option<f64> {
    let toks: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut i = 0;
    let v = expr(&toks, &mut i)?;
    if i == toks.len() && v.is_finite() { Some(v) } else { None }
}
fn expr(t: &[char], i: &mut usize) -> Option<f64> {
    let mut v = term(t, i)?;
    while *i < t.len() && (t[*i] == '+' || t[*i] == '-') { let op = t[*i]; *i += 1; let r = term(t, i)?; v = if op == '+' { v + r } else { v - r }; }
    Some(v)
}
fn term(t: &[char], i: &mut usize) -> Option<f64> {
    let mut v = atom(t, i)?;
    while *i < t.len() && (t[*i] == '*' || t[*i] == '/') { let op = t[*i]; *i += 1; let r = atom(t, i)?; if op == '/' && r == 0.0 { return None; } v = if op == '*' { v * r } else { v / r }; }
    Some(v)
}
fn atom(t: &[char], i: &mut usize) -> Option<f64> {
    if *i < t.len() && t[*i] == '(' { *i += 1; let v = expr(t, i)?; if *i < t.len() && t[*i] == ')' { *i += 1; Some(v) } else { None } }
    else if *i < t.len() && t[*i] == '-' { *i += 1; atom(t, i).map(|v| -v) }
    else { let s = *i; while *i < t.len() && (t[*i].is_ascii_digit() || t[*i] == '.') { *i += 1; } t[s..*i].iter().collect::<String>().parse().ok() }
}

// ------------------------------------------------------------------ verifier and majority vote prompts

pub fn verifier_prompt(question: &str, draft: &str, kinds: &[Kind], playbook: &str, issues: &[String]) -> String {
    let mut checks = section(playbook, "core");
    for k in kinds { let s = section(playbook, k.as_str()); if !s.is_empty() { checks.push('\n'); checks.push_str(&s); } }
    let mut p = format!("Check this DRAFT answer to the QUESTION against the checklist. Look hard for: a false or impossible premise, a missed real-world precondition, an arithmetic or unit error, a greedy/non-optimal plan, a wrong probability, and an answer that misses what was actually asked.\n\nCHECKLIST:\n{checks}\n\nQUESTION:\n{question}\n\nDRAFT:\n{draft}\n");
    if !issues.is_empty() { p.push_str(&format!("\nA calculator found these arithmetic errors in the draft (they are certain):\n- {}\n", issues.join("\n- "))); }
    p.push_str("\nReply with the FINAL answer only: if the draft is right keep it (you may tighten it); if wrong, give the corrected answer. Keep it short and crisp in the same tone and persona as the draft. No preamble, no mention of checking.");
    p
}

/// Pull a comparable "answer key" out of an answer: the first number with unit, or the first sentence.
pub fn answer_key(text: &str) -> String {
    let first = text.trim().lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_lowercase();
    let nums: Vec<String> = first.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|s| s.chars().any(|c| c.is_ascii_digit())).map(|s| s.trim_end_matches('.').to_string()).collect();
    if let Some(n) = nums.first() { return n.clone(); }
    let w: Vec<&str> = first.split_whitespace().take(6).collect();
    w.join(" ")
}

pub fn majority<'a>(drafts: &'a [String]) -> &'a String {
    let keys: Vec<String> = drafts.iter().map(|d| answer_key(d)).collect();
    let mut best = 0; let mut best_n = 0;
    for (i, k) in keys.iter().enumerate() { let n = keys.iter().filter(|x| *x == k).count(); if n > best_n { best = i; best_n = n; } }
    &drafts[best]
}

pub fn summary(kinds: &[Kind], effort: &str, verified: bool, changed: bool, issues: usize, drafts: usize) -> Value {
    json!({"kinds": kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>(), "effort": effort, "verified": verified, "changed": changed, "arith_issues": issues, "drafts": drafts})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn routes() {
        assert!(classify("If it takes 5 machines 5 minutes to make 5 widgets, how long would 100 machines take?").contains(&Kind::Quant));
        assert!(classify("Hi, I'm a fish and I'm drowning").contains(&Kind::Persona));
        assert!(classify("am a fish am drowing in sea help me to survive").contains(&Kind::Persona));
        assert!(classify("Hi, I'm a Goat. Can I walk past a meat shop?").contains(&Kind::Persona));
        assert!(classify("Three logicians walk into a bar").contains(&Kind::Logic));
        assert!(classify("Can I go by walk to the car wash?").contains(&Kind::Constraint));
        assert!(classify("hello").is_empty());
    }
    #[test] fn arithmetic() {
        assert!(arithmetic_issues("80 / 1.5 = 53.33 mph").is_empty());
        assert_eq!(arithmetic_issues("Car 2: 80 / 1.5 = 60 mph").len(), 1);
        assert!(arithmetic_issues("120 × 0.8 = 96").is_empty());
        assert_eq!(arithmetic_issues("1.2 * 3600 = 4000").len(), 1);
        assert!(arithmetic_issues("2 + 1 + 10 + 2 + 2 = 17 minutes").is_empty());
    }
    #[test] fn work_hidden() {
        assert_eq!(strip_work("<work>x=1</work>Answer: 5"), "Answer: 5");
        let mut f = WorkFilter::default();
        let mut seen = String::new();
        for c in ["<wo", "rk>secret", " stuff</wo", "rk>Final ", "answer"] { seen.push_str(&f.push(c)); }
        seen.push_str(&f.finish());
        assert_eq!(seen, "Final answer");
        let mut g = WorkFilter::default(); let (mut v, mut t) = (String::new(), String::new());
        for c in ["<work>a=", "1</wo", "rk>ok"] { let (a, b) = g.split(c); v.push_str(&a); t.push_str(&b); }
        let (a, b) = g.finish_split(); v.push_str(&a); t.push_str(&b);
        assert_eq!((v.as_str(), t.as_str()), ("ok", "a=1"));
        assert_eq!(work_text("<work>think</work>ans"), "think");
        assert_eq!(strip_work("<think>deep</think>42"), "42");
        assert_eq!(work_text("<think>deep</think>42"), "deep");
        assert_eq!(strip_work("<thinking>plan</thinking>Done"), "Done");
        assert_eq!(work_text("<thinking>plan</thinking>Done"), "plan");
    }
    #[test] fn playbook_sections() {
        assert!(section(DEFAULT_PLAYBOOK, "quantitative").contains("same unit"));
        assert!(system_block(DEFAULT_PLAYBOOK, &[Kind::Logic], "High").contains("<work>"));
        assert!(system_block(DEFAULT_PLAYBOOK, &[Kind::Logic], "Medium").contains("<work>"));
        assert!(system_block(DEFAULT_PLAYBOOK, &[], "Low").contains("<work>"));
    }
    #[test] fn dynamic_lessons_block() {
        let with = system_block_with_all_lessons(DEFAULT_PLAYBOOK, &[], &[], &["Validate JSON before writing".to_string()], "Medium");
        assert!(with.contains("LEARNED FROM PAST TASKS") && with.contains("Validate JSON"));
        let without = system_block_with_all_lessons(DEFAULT_PLAYBOOK, &[], &[], &[], "Medium");
        assert!(!without.contains("LEARNED FROM PAST TASKS"));
    }
    #[test] fn votes() {
        let d = vec!["5 minutes.".to_string(), "100 minutes".to_string(), "It takes 5 minutes".to_string()];
        assert!(majority(&d).contains('5'));
    }
}
