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
pub enum Kind { Quant, Constraint, Persona, Logic }

impl Kind {
    pub fn as_str(&self) -> &'static str { match self { Kind::Quant => "quantitative", Kind::Constraint => "real-world", Kind::Persona => "roleplay", Kind::Logic => "logic" } }
}

/// Cheap router: which checklists apply to this question.
pub fn classify(q: &str) -> Vec<Kind> {
    let t = q.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
    let mut k = vec![];
    if digits >= 2 && has(&["%", "per ", "rate", "speed", "faster", "how many", "how much", "how long", "total", "price", "cost", "minutes", "hours", "seconds", "miles", "km", "requests", "probability", "odds", "times", "/"]) {
        k.push(Kind::Quant);
    }
    if has(&["i'm a ", "i am a ", "im a ", "hi, i'm", "pretend", "as a "]) { k.push(Kind::Persona); }
    if has(&["can i ", "should i", "fastest way", "best way", "is it ok", "is it safe", "how do i get", "walk", "drive", "dead", "locked", "without", "battery", "charger"]) { k.push(Kind::Constraint); }
    if has(&["logician", "puzzle", "riddle", "guard", "liar", "truth", "door", "drawer", "label", "jug", "bridge", "flashlight", "minimum", "fewest", "every trip", "prove", "deduce", "why did", "monty"]) { k.push(Kind::Logic); }
    if k.is_empty() && digits >= 3 { k.push(Kind::Quant); }
    k
}

/// Default playbook. General principles only — no benchmark answers (that would be teaching to the test).
pub const DEFAULT_PLAYBOOK: &str = r#"# ARH reasoning playbook
The user is always a human. Even when they speak as an animal, object or character, a real person is playing; answer in that spirit.

## core
- Read the question twice. Ask: what is the user actually trying to achieve? Answer that goal, not only the literal words.
- Before answering, check the premise. If the premise is false or impossible, say so first, kindly.
- Lead with the answer in one line, then at most 2-3 short supporting lines.
- If you are not sure, say what you are unsure about instead of guessing.

## quantitative
- Write down each quantity with its unit. Convert everything to the same unit before comparing.
- Compute step by step; never jump to a rounded result. Re-do the key division/multiplication once.
- Percent changes apply to the current value, not the original. Successive +x% and -x% do not cancel.
- Work done in parallel does not scale time with count; find the rate per worker first.
- For probability, count the cases or use the host's/agent's knowledge explicitly; "two options left" does not mean 50/50.
- Sanity-check: is the size of the answer plausible? Does it answer the exact thing asked ("by how much", "per hour")?

## real-world
- List the physical preconditions of the plan (what object must be where, what must have power, what is reachable).
- If a precondition fails (the object stays behind, the device is off, the item is locked inside the thing you can't open), point that out and give the workable alternative.
- Prefer the simple practical answer a sensible friend would give.

## roleplay
- Stay playful and in character; never lecture that "you are a human".
- Keep facts true inside the role: biology, physics and the character's own rules (folklore, the setting) still apply.
- If the scenario contains an impossibility, gently point it out within the joke, then give the useful answer.
- Think about what the character's situation really implies (danger, what helps, what hurts) before advising.

## logic
- Restate the constraints as a short list. Track the state after every step (who/what is where).
- Do not take the first greedy strategy; compare at least two candidate plans and pick the better one.
- For statements by others, ask "what would they have said if X were false?" and deduce from the difference.
- Every label/statement marked wrong or lying is information: use it to eliminate cases.
- Show the steps when the question asks for them; otherwise give the result plus the key insight.

## format
- Default to SHORT & CRISP (1-4 lines). Offer: "Want the full reasoning?" Only go long when the user asks to explain in detail.
"#;

/// Load the editable playbook from ARH's data folder, writing the default on first run.
pub fn load_playbook(dir: &std::path::Path) -> String {
    let p = dir.join("reasoning.md");
    match std::fs::read_to_string(&p) {
        Ok(s) if s.trim().len() > 50 => s,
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
    let head = playbook.lines().take_while(|l| !l.starts_with("## ")).filter(|l| !l.starts_with("# ")).collect::<Vec<_>>().join("\n");
    let mut s = format!("REASONING PLAYBOOK\n{}\n\nCORE:\n{}", head.trim(), section(playbook, "core"));
    for k in kinds {
        let name = match k { Kind::Quant => "quantitative", Kind::Constraint => "real-world", Kind::Persona => "roleplay", Kind::Logic => "logic" };
        let sec = section(playbook, name);
        if !sec.is_empty() { s.push_str(&format!("\n\n{}:\n{}", name.to_uppercase(), sec)); }
    }
    s.push_str(&format!("\n\nFORMAT:\n{}", section(playbook, "format")));
    if effort != "Low" && !kinds.is_empty() {
        s.push_str("\n\nWORKING: First think inside <work>...</work> (premise check, quantities/state, candidate answers, check). The user never sees it. After </work>, write only the final answer.");
    }
    s
}

/// Remove the hidden working section (complete or still open) from model output.
pub fn strip_work(text: &str) -> String {
    let mut out = String::new(); let mut rest = text;
    loop {
        match rest.find("<work>") {
            Some(i) => {
                out.push_str(&rest[..i]);
                match rest[i..].find("</work>") { Some(j) => rest = &rest[i + j + 7..], None => { rest = ""; } }
            }
            None => { out.push_str(rest); break; }
        }
    }
    out.trim().to_string()
}

/// Streaming splitter: separates the hidden <work>…</work> thinking from the visible answer as chunks arrive.
#[derive(Default)]
pub struct WorkFilter { buf: String, inside: bool }
impl WorkFilter {
    /// Returns (visible answer text, thinking text) available so far.
    pub fn split(&mut self, chunk: &str) -> (String, String) {
        self.buf.push_str(chunk);
        let (mut vis, mut think) = (String::new(), String::new());
        loop {
            if self.inside {
                match self.buf.find("</work>") {
                    Some(j) => { think.push_str(&self.buf[..j]); self.buf.drain(..j + 7); self.inside = false; }
                    None => { let cut = floor(&self.buf, self.buf.len().saturating_sub(7)); think.push_str(&self.buf[..cut]); self.buf.drain(..cut); return (vis, think); }
                }
            } else {
                match self.buf.find("<work>") {
                    Some(i) => { vis.push_str(&self.buf[..i]); self.buf.drain(..i + 6); self.inside = true; }
                    None => { let cut = floor(&self.buf, self.buf.len().saturating_sub(6)); vis.push_str(&self.buf[..cut]); self.buf.drain(..cut); return (vis, think); }
                }
            }
        }
    }
    pub fn push(&mut self, chunk: &str) -> String { self.split(chunk).0 }
    /// Flush at the end: (visible, thinking).
    pub fn finish_split(&mut self) -> (String, String) { let rest = std::mem::take(&mut self.buf); if self.inside { (String::new(), rest) } else { (rest, String::new()) } }
    pub fn finish(&mut self) -> String { self.finish_split().0 }
}
/// The thinking inside <work>…</work> (for the read-only thinking view).
pub fn work_text(text: &str) -> String {
    let mut out = String::new(); let mut rest = text;
    while let Some(i) = rest.find("<work>") {
        let after = &rest[i + 6..];
        match after.find("</work>") { Some(j) => { out.push_str(&after[..j]); rest = &after[j + 7..]; } None => { out.push_str(after); break; } }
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
    }
    #[test] fn playbook_sections() {
        assert!(section(DEFAULT_PLAYBOOK, "quantitative").contains("same unit"));
        assert!(system_block(DEFAULT_PLAYBOOK, &[Kind::Logic], "Medium").contains("<work>"));
        assert!(!system_block(DEFAULT_PLAYBOOK, &[], "Medium").contains("<work>"));
    }
    #[test] fn votes() {
        let d = vec!["5 minutes.".to_string(), "100 minutes".to_string(), "It takes 5 minutes".to_string()];
        assert!(majority(&d).contains('5'));
    }
}
