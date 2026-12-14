//! Lesson confidence lifecycle (redesign spec v2 §4): explicit user signals outweigh implicit
//! outcomes; a lesson becomes active only after enough weighted evidence, and only active
//! lessons promote into long-term memory. Deterministic, offline, no LLM required.
use crate::arh_eval::replay::verify_lesson_candidate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Weighted learning signals. Explicit confirmation/rejection is ~4x an implicit outcome,
/// so one user correction is never drowned out by a streak of lucky successes (spec §4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    ExplicitConfirm,
    ExplicitReject,
    ImplicitSuccess,
    ImplicitFailure,
    Reuse,
}

impl Signal {
    pub fn weight(&self) -> f64 {
        match self {
            Signal::ExplicitConfirm => 0.20,
            Signal::ExplicitReject => -0.25,
            Signal::ImplicitSuccess => 0.05,
            Signal::ImplicitFailure => -0.08,
            Signal::Reuse => 0.02,
        }
    }
    pub fn parse(s: &str) -> Option<Signal> {
        match s {
            "confirm" => Some(Signal::ExplicitConfirm),
            "reject" => Some(Signal::ExplicitReject),
            "success" => Some(Signal::ImplicitSuccess),
            "failure" => Some(Signal::ImplicitFailure),
            "reuse" => Some(Signal::Reuse),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LessonStatus {
    #[default]
    Candidate,
    Active,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub text: String,
    pub confidence: f64,
    pub evidence_count: u32,
    pub success_count: u32,
    pub failure_count: u32,
    /// "explicit" (user stated) or "implicit" (observed outcome).
    pub source: String,
    pub status: LessonStatus,
    #[serde(default)]
    pub promoted: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Minimum weighted evidence before a candidate may become active (spec: no overreaction
/// to a single success or failure).
pub const MIN_EVIDENCE: u32 = 3;
pub const ACTIVE_THRESHOLD: f64 = 0.7;
pub const REJECT_THRESHOLD: f64 = 0.2;

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoreFile {
    lessons: Vec<Lesson>,
}

pub struct LessonStore {
    path: PathBuf,
    lessons: Vec<Lesson>,
}

impl LessonStore {
    /// Open (or create) the durable lesson store at `path` (JSON, zero setup).
    pub fn open(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let lessons = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoreFile>(&raw).ok())
            .map(|f| f.lessons)
            .unwrap_or_default();
        Self { path, lessons }
    }

    fn save(&self) {
        if let Some(p) = self.path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Ok(body) = serde_json::to_string_pretty(&StoreFile { lessons: self.lessons.clone() }) {
            let _ = std::fs::write(&self.path, body);
        }
    }

    /// Add a candidate lesson; the deterministic quality gate rejects noise/non-actionable text.
    pub fn add(&mut self, text: &str, source: &str) -> Result<Lesson, &'static str> {
        verify_lesson_candidate(text)?;
        let now = crate::osar_core::now_ms();
        let l = Lesson {
            id: crate::osar_core::new_id("lesson"),
            text: text.trim().to_string(),
            confidence: if source == "explicit" { 0.6 } else { 0.5 },
            evidence_count: 1,
            success_count: 0,
            failure_count: 0,
            source: source.into(),
            status: LessonStatus::Candidate,
            promoted: false,
            created_at: now,
            updated_at: now,
        };
        self.lessons.push(l.clone());
        self.save();
        Ok(l)
    }

    pub fn get(&self, id: &str) -> Option<&Lesson> {
        self.lessons.iter().find(|l| l.id == id)
    }

    pub fn list(&self) -> &[Lesson] {
        &self.lessons
    }

    pub fn active(&self) -> Vec<&Lesson> {
        self.lessons.iter().filter(|l| l.status == LessonStatus::Active).collect()
    }

    /// Apply a weighted signal and re-evaluate the lifecycle status.
    pub fn signal(&mut self, id: &str, sig: Signal) -> Option<Lesson> {
        let l = self.lessons.iter_mut().find(|l| l.id == id)?;
        l.confidence = (l.confidence + sig.weight()).clamp(0.0, 1.0);
        l.evidence_count += 1;
        match sig {
            Signal::ImplicitSuccess | Signal::Reuse => l.success_count += 1,
            Signal::ImplicitFailure | Signal::ExplicitReject => l.failure_count += 1,
            _ => {}
        }
        l.status = if l.confidence <= REJECT_THRESHOLD {
            LessonStatus::Rejected
        } else if l.confidence >= ACTIVE_THRESHOLD && l.evidence_count >= MIN_EVIDENCE {
            LessonStatus::Active
        } else if l.status == LessonStatus::Rejected && l.confidence > REJECT_THRESHOLD {
            LessonStatus::Candidate
        } else if l.status == LessonStatus::Active && l.confidence < ACTIVE_THRESHOLD {
            // Lost confidence (e.g. an explicit rejection): demote so it stops being applied.
            LessonStatus::Candidate
        } else {
            l.status
        };
        l.updated_at = crate::osar_core::now_ms();
        let out = l.clone();
        self.save();
        Some(out)
    }

    /// Promote active, not-yet-promoted lessons into long-term memory as shared facts.
    /// Returns the number promoted. Rejected/candidate lessons never promote.
    pub async fn promote_to_memory(&mut self, mem: &crate::arh_memory::MemoryEngine, ns: &str) -> usize {
        let mut n = 0;
        let ids: Vec<(String, String)> = self.lessons.iter()
            .filter(|l| l.status == LessonStatus::Active && !l.promoted)
            .map(|l| (l.id.clone(), l.text.clone()))
            .collect();
        for (id, text) in ids {
            let opts = crate::arh_memory::AddOpts {
                source: Some(format!("lesson:{id}")),
                confidence: Some(self.get(&id).map(|l| l.confidence).unwrap_or(0.7)),
                status: Some(crate::arh_memory::MemStatus::Confirmed),
                ..Default::default()
            };
            if mem.add(ns, crate::arh_memory::Kind::Shared, &text, opts).await.is_ok() {
                if let Some(l) = self.lessons.iter_mut().find(|l| l.id == id) {
                    l.promoted = true;
                }
                n += 1;
            }
        }
        if n > 0 {
            self.save();
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (LessonStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("arh_lessons_{}", crate::osar_core::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        (LessonStore::open(dir.join("lessons.json")), dir)
    }

    #[test]
    fn quality_gate_rejects_noise_and_non_actionable_text() {
        let (mut s, dir) = store();
        assert!(s.add("Great job, the user asked for a tool test.", "implicit").is_err());
        assert!(s.add("Always verify the schema before calling the API.", "implicit").is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_success_never_activates_but_explicit_reject_outweighs_implicit_streak() {
        let (mut s, dir) = store();
        let l = s.add("Always check disk space before large writes.", "implicit").unwrap();
        // One implicit success: still a candidate (min evidence not met).
        let after = s.signal(&l.id, Signal::ImplicitSuccess).unwrap();
        assert_eq!(after.status, LessonStatus::Candidate);
        // A streak of implicit successes activates only after enough evidence (0.5 + 4 x 0.05).
        s.signal(&l.id, Signal::ImplicitSuccess).unwrap();
        let after = s.signal(&l.id, Signal::ImplicitSuccess).unwrap();
        assert_eq!(after.status, LessonStatus::Candidate, "3 implicit successes are not enough");
        let after = s.signal(&l.id, Signal::ImplicitSuccess).unwrap();
        assert_eq!(after.status, LessonStatus::Active);
        // One explicit rejection outweighs the whole implicit streak and demotes the lesson.
        let after = s.signal(&l.id, Signal::ExplicitReject).unwrap();
        assert!(after.confidence < ACTIVE_THRESHOLD);
        assert_eq!(after.status, LessonStatus::Candidate);
        s.signal(&l.id, Signal::ExplicitReject).unwrap();
        let after = s.signal(&l.id, Signal::ExplicitReject).unwrap();
        assert_eq!(after.status, LessonStatus::Rejected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn only_active_lessons_promote_and_persist_roundtrips() {
        let (mut s, dir) = store();
        let a = s.add("Always run the probe before claiming done.", "explicit").unwrap();
        let b = s.add("Never edit generated files by hand.", "implicit").unwrap();
        for _ in 0..3 {
            s.signal(&a.id, Signal::ExplicitConfirm).unwrap();
        }
        s.signal(&b.id, Signal::ImplicitFailure).unwrap();
        assert_eq!(s.get(&a.id).unwrap().status, LessonStatus::Active);
        assert_ne!(s.get(&b.id).unwrap().status, LessonStatus::Active);

        let mem = crate::arh_memory::MemoryEngine::in_memory().unwrap();
        let n = s.promote_to_memory(&mem, "local").await;
        assert_eq!(n, 1);
        assert!(s.get(&a.id).unwrap().promoted);
        // Idempotent: a second promote adds nothing.
        assert_eq!(s.promote_to_memory(&mem, "local").await, 0);
        let hits = mem.search("local", "probe before claiming done", 5, false).await.unwrap();
        assert!(hits.iter().any(|h| h.node.text.contains("probe")));

        // Persistence roundtrip.
        let s2 = LessonStore::open(dir.join("lessons.json"));
        assert_eq!(s2.list().len(), 2);
        assert_eq!(s2.get(&a.id).unwrap().status, LessonStatus::Active);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
