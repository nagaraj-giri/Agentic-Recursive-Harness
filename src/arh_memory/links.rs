//! Entity resolution and relationship proposals (redesign spec v2, Phase 3).
//!
//! Deterministic and offline: no LLM, no embedder needed. Proposals are only suggestions —
//! nothing changes in the graph until a proposal is applied (`arh memory links accept`).
use super::{EdgeKind, MemStatus, MemoryEngine, Node, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalKind {
    /// Two records say the same thing: keep one, supersede the other.
    Duplicate,
    /// Two records talk about the same entity: link them so recall pulls both.
    Related,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkProposal {
    pub kind: ProposalKind,
    /// For `Duplicate`, `a` is the record to keep (confirmed / more evidence / newer).
    pub a: String,
    pub b: String,
    pub a_text: String,
    pub b_text: String,
    pub entity: Option<String>,
    pub score: f64,
    pub reason: String,
}

impl LinkProposal {
    /// Order-independent identity, used to remember rejected proposals.
    pub fn key(&self) -> String {
        let (x, y) = if self.a <= self.b { (&self.a, &self.b) } else { (&self.b, &self.a) };
        let k = match self.kind {
            ProposalKind::Duplicate => "dup",
            ProposalKind::Related => "rel",
        };
        format!("{k}:{x}:{y}")
    }
}

const STOP: &[&str] = &[
    "the", "this", "that", "these", "those", "when", "where", "what", "which", "who", "why", "how",
    "always", "never", "user", "users", "use", "uses", "and", "but", "for", "with", "from", "into",
    "prefer", "prefers", "likes", "our", "their", "his", "her", "its", "yes", "not", "after",
    "before", "every", "each", "all", "some", "any", "today", "tomorrow", "yesterday", "please",
    "also", "then", "they", "she", "you", "your", "was", "are", "will", "should", "must", "can",
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "january",
    "february", "march", "april", "june", "july", "august", "september", "october", "november",
    "december", "fact", "preference", "note", "todo",
];

fn trim_punct(w: &str) -> &str {
    w.trim_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | '\'' | '`' | '*'))
}

/// Named things a memory mentions: @handles/#tags, CamelCase or ALLCAPS names, capitalised
/// words mid-sentence, and identifiers such as `arh-standalone`, `main.rs`, `snake_case`.
/// Returned lower-cased (the resolution key) and de-duplicated.
pub fn extract_entities(text: &str) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    let mut sentence_start = true;
    for raw in text.split_whitespace() {
        let ends_sentence = raw.ends_with(['.', '!', '?', ':']);
        let w = trim_punct(raw);
        let initial = sentence_start;
        sentence_start = ends_sentence;
        if w.chars().count() < 2 {
            continue;
        }
        if let Some(rest) = w.strip_prefix('@').or_else(|| w.strip_prefix('#')) {
            if rest.chars().count() >= 2 {
                out.insert(rest.to_lowercase());
            }
            continue;
        }
        let lower = w.to_lowercase();
        if STOP.contains(&lower.as_str()) {
            continue;
        }
        let chars: Vec<char> = w.chars().collect();
        let inner_sep = chars.len() >= 4
            && chars[1..chars.len() - 1].iter().any(|c| matches!(c, '-' | '_' | '/' | '.'))
            && chars.first().is_some_and(|c| c.is_alphanumeric())
            && chars.last().is_some_and(|c| c.is_alphanumeric());
        let first_upper = chars[0].is_uppercase();
        let inner_upper = chars[1..].iter().any(|c| c.is_uppercase());
        let is_name = (first_upper && inner_upper) // OneSpace, ARH, OSAR
            || (first_upper && !initial && chars.len() >= 3); // "... with Priya ..."
        if inner_sep || is_name {
            out.insert(lower);
        }
    }
    out.into_iter().collect()
}

fn word_set(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(String::from)
        .collect()
}

/// Word-set Jaccard index |A∩B| / |A∪B| (0..1). Deterministic duplicate signal that works
/// with any embedder, including the offline hash fallback.
pub fn jaccard(a: &str, b: &str) -> f64 {
    let (x, y) = (word_set(a), word_set(b));
    let union = x.union(&y).count();
    if union == 0 {
        return 0.0;
    }
    x.intersection(&y).count() as f64 / union as f64
}

/// Duplicate threshold on word-set Jaccard; tuned so rephrasings with one changed word match
/// but two facts that only share a subject do not.
pub const DUPLICATE_JACCARD: f64 = 0.75;
/// Upper bound on records scanned per pass (most recent first) to keep this O(n²) pass cheap.
pub const MAX_SCAN: usize = 400;

fn rank(n: &Node) -> (u8, i64, i64) {
    (u8::from(n.status == MemStatus::Confirmed), n.evidence_count, n.updated_at)
}

impl MemoryEngine {
    /// Propose duplicate merges and entity links for `ns` (spec v2 Phase 3 "entity resolution and
    /// relationship proposals"). Skips superseded/expired records and pairs that are already linked.
    pub fn propose_links(&self, ns: &str, limit: usize) -> Result<Vec<LinkProposal>> {
        let mut nodes: Vec<Node> = self
            .graph
            .live_nodes(ns, false)
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| !matches!(n.status, MemStatus::Superseded | MemStatus::Expired))
            .collect();
        nodes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        nodes.truncate(MAX_SCAN);

        let ents: Vec<Vec<String>> = nodes.iter().map(|n| extract_entities(&n.text)).collect();
        let linked: HashMap<&str, BTreeSet<String>> = nodes
            .iter()
            .map(|n| (n.id.as_str(), self.graph.related(&n.id).into_iter().map(|(_, _, t)| t).collect()))
            .collect();

        let mut dups = Vec::new();
        let mut rels = Vec::new();
        for i in 0..nodes.len() {
            for j in (i + 1)..nodes.len() {
                let (x, y) = (&nodes[i], &nodes[j]);
                if linked[x.id.as_str()].contains(&y.text) || linked[y.id.as_str()].contains(&x.text) {
                    continue;
                }
                let sim = jaccard(&x.text, &y.text);
                if x.kind == y.kind && sim >= DUPLICATE_JACCARD {
                    let (keep, drop) = if rank(x) >= rank(y) { (x, y) } else { (y, x) };
                    dups.push(LinkProposal {
                        kind: ProposalKind::Duplicate,
                        a: keep.id.clone(),
                        b: drop.id.clone(),
                        a_text: keep.text.clone(),
                        b_text: drop.text.clone(),
                        entity: None,
                        score: sim,
                        reason: format!("{:.0}% word overlap, same kind ({})", sim * 100.0, x.kind.as_str()),
                    });
                    continue;
                }
                if let Some(shared) = ents[i].iter().find(|e| ents[j].contains(e)) {
                    rels.push(LinkProposal {
                        kind: ProposalKind::Related,
                        a: x.id.clone(),
                        b: y.id.clone(),
                        a_text: x.text.clone(),
                        b_text: y.text.clone(),
                        entity: Some(shared.clone()),
                        score: 0.5 + sim / 2.0,
                        reason: format!("both mention '{shared}'"),
                    });
                }
            }
        }
        dups.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        rels.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        dups.extend(rels);
        dups.truncate(limit);
        Ok(dups)
    }

    /// Apply a reviewed proposal. Duplicate: the dropped record is superseded (history kept) and
    /// the kept one gains its evidence. Related: an `extends` edge so recall surfaces both.
    pub fn apply_link(&self, p: &LinkProposal) -> Result<()> {
        match p.kind {
            ProposalKind::Duplicate => {
                self.graph.set_not_latest(&p.b);
                self.graph.set_status(&p.b, MemStatus::Superseded);
                self.graph.relate(&p.a, &p.b, EdgeKind::Supersedes);
                self.graph.bump_evidence(&p.a);
            }
            ProposalKind::Related => self.graph.relate(&p.a, &p.b, EdgeKind::Extends),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arh_memory::{AddOpts, Kind};

    #[test]
    fn extracts_names_handles_and_identifiers_not_sentence_starts() {
        let e = extract_entities("Always ask Priya before touching OneSpace or arh-standalone. @raj owns ARH.");
        assert!(e.contains(&"priya".to_string()));
        assert!(e.contains(&"onespace".to_string()));
        assert!(e.contains(&"arh-standalone".to_string()));
        assert!(e.contains(&"raj".to_string()));
        assert!(e.contains(&"arh".to_string()));
        assert!(!e.contains(&"always".to_string()));
        let e = extract_entities("Deploy on Friday. Then rest.");
        assert!(e.is_empty(), "{e:?}");
    }

    #[test]
    fn jaccard_bounds() {
        assert!((jaccard("run the tests first", "run the tests first") - 1.0).abs() < 1e-9);
        assert_eq!(jaccard("alpha beta", "gamma delta"), 0.0);
    }

    #[tokio::test]
    async fn proposes_duplicates_and_entity_links_then_applies() {
        let m = MemoryEngine::in_memory().unwrap();
        let a = m.add("local", Kind::Fact, "Raj prefers tables with no filler in replies", AddOpts::default()).await.unwrap();
        let b = m
            .add("local", Kind::Fact, "Raj prefers tables and no filler in replies", AddOpts { source: Some("user:explicit".into()), ..Default::default() })
            .await
            .unwrap();
        let c = m.add("local", Kind::Fact, "OneSpace runs on port 3000", AddOpts::default()).await.unwrap();
        let d = m.add("local", Kind::Preference, "Build OneSpace features in Rust", AddOpts::default()).await.unwrap();
        let _ = m.add("local", Kind::Fact, "Deploy after lunch", AddOpts::default()).await.unwrap();

        let ps = m.propose_links("local", 10).unwrap();
        let dup = ps.iter().find(|p| p.kind == ProposalKind::Duplicate).expect("duplicate proposed");
        assert_eq!(dup.a, b.id, "confirmed record is kept");
        assert_eq!(dup.b, a.id);
        let rel = ps.iter().find(|p| p.kind == ProposalKind::Related).expect("entity link proposed");
        assert_eq!(rel.entity.as_deref(), Some("onespace"));
        assert!([&c.id, &d.id].contains(&&rel.a) && [&c.id, &d.id].contains(&&rel.b));

        for p in &ps {
            m.apply_link(p).unwrap();
        }
        assert_eq!(m.get(&a.id).unwrap().status, MemStatus::Superseded);
        assert!(!m.get(&a.id).unwrap().is_latest);
        assert_eq!(m.get(&b.id).unwrap().evidence_count, 2);
        // Applied pairs are not proposed again.
        assert!(m.propose_links("local", 10).unwrap().is_empty());
    }
}
