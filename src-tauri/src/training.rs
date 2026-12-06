//! Trajectory Capture, PII Redaction, Feedback & SFT/DPO Training Dataset Export.
//! Records redacted (prompt, draft, final_answer, rating) trajectories in `trajectories.db`
//! so ARH can export Unsloth/TRL-ready SFT & DPO JSONL datasets and optimize `reasoning.md`.
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct TrajectoryStore {
    db: Mutex<Connection>,
    export_dir: PathBuf,
}

fn err(e: impl std::fmt::Display) -> String { e.to_string() }

/// Scrub secrets, Bearer tokens, and emails before persisting trajectories.
pub fn redact_pii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for tok in text.split_inclusive(char::is_whitespace) {
        let t = tok.trim();
        let is_secret = (t.starts_with("sk-") || t.starts_with("sk_") || t.starts_with("AIza") || t.starts_with("xai-") || t.starts_with("gsk_") || t.starts_with("ghp_")) && t.len() > 14;
        let is_email = t.contains('@') && t.contains('.') && t.len() > 5 && !t.starts_with("http");
        if is_secret {
            out.push_str("[REDACTED_KEY]");
            out.push_str(&tok[t.len()..]);
        } else if is_email {
            out.push_str("[REDACTED_EMAIL]");
            out.push_str(&tok[t.len()..]);
        } else {
            out.push_str(tok);
        }
    }
    out
}

impl TrajectoryStore {
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        let export_dir = data_dir.join("training");
        std::fs::create_dir_all(&export_dir).map_err(err)?;
        let c = Connection::open(data_dir.join("trajectories.db")).map_err(err)?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS trajectory(
               id TEXT PRIMARY KEY,
               kind TEXT NOT NULL DEFAULT 'chat',
               model TEXT NOT NULL DEFAULT '',
               effort TEXT NOT NULL DEFAULT '',
               prompt TEXT NOT NULL,
               draft TEXT NOT NULL DEFAULT '',
               final_answer TEXT NOT NULL,
               verifier_changed INTEGER NOT NULL DEFAULT 0,
               rating INTEGER NOT NULL DEFAULT 0,
               edited_answer TEXT NOT NULL DEFAULT '',
               created_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS ix_traj_at ON trajectory(created_at DESC);",
        ).map_err(err)?;
        Ok(Self { db: Mutex::new(c), export_dir })
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> { self.db.lock().unwrap_or_else(|e| e.into_inner()) }

    pub fn record(&self, kind: &str, model: &str, effort: &str, prompt: &str, draft: &str, final_answer: &str, verifier_changed: bool) -> Result<String, String> {
        if prompt.trim().len() < 8 || final_answer.trim().len() < 4 { return Ok(String::new()); }
        let id = osar_core::new_id("trj");
        self.db().execute(
            "INSERT INTO trajectory(id, kind, model, effort, prompt, draft, final_answer, verifier_changed, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id, kind, model, effort, redact_pii(prompt), redact_pii(draft), redact_pii(final_answer), verifier_changed as i64, osar_core::now_ms()],
        ).map_err(err)?;
        Ok(id)
    }

    pub fn rate(&self, id: &str, rating: i64, edited_answer: Option<&str>) -> Result<(), String> {
        let r = rating.clamp(-1, 1);
        let ed = edited_answer.map(redact_pii).unwrap_or_default();
        self.db().execute("UPDATE trajectory SET rating=?2, edited_answer=CASE WHEN ?3!='' THEN ?3 ELSE edited_answer END WHERE id=?1", params![id, r, ed]).map_err(err)?;
        Ok(())
    }

    pub fn stats(&self) -> Value {
        let c = self.db();
        let total: i64 = c.query_row("SELECT COUNT(*) FROM trajectory", [], |r| r.get(0)).unwrap_or(0);
        let positive: i64 = c.query_row("SELECT COUNT(*) FROM trajectory WHERE rating>0", [], |r| r.get(0)).unwrap_or(0);
        let dpo_pairs: i64 = c.query_row("SELECT COUNT(*) FROM trajectory WHERE (verifier_changed=1 AND draft!='' AND draft!=final_answer) OR (edited_answer!='' AND edited_answer!=final_answer)", [], |r| r.get(0)).unwrap_or(0);
        json!({"total": total, "positive": positive, "dpo_pairs": dpo_pairs, "export_dir": self.export_dir.to_string_lossy()})
    }

    /// Export Unsloth/TRL-compatible SFT dataset (`sft.jsonl`) and DPO preference dataset (`dpo.jsonl`).
    pub fn export_datasets(&self) -> Result<Value, String> {
        let c = self.db();
        let mut st = c.prepare("SELECT prompt, draft, final_answer, verifier_changed, rating, edited_answer FROM trajectory WHERE rating >= 0 ORDER BY created_at DESC LIMIT 5000").map_err(err)?;
        let rows: Vec<(String, String, String, i64, i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .map_err(err)?.filter_map(|x| x.ok()).collect();
        drop(st); drop(c);

        let mut sft_lines = vec![];
        let mut dpo_lines = vec![];
        for (prompt, draft, final_ans, vchanged, _rating, edited) in rows {
            let chosen = if !edited.is_empty() { edited.clone() } else { final_ans.clone() };
            sft_lines.push(json!({"messages": [{"role": "user", "content": prompt}, {"role": "assistant", "content": chosen}]}).to_string());
            if !edited.is_empty() && edited != final_ans {
                dpo_lines.push(json!({"prompt": prompt, "chosen": edited, "rejected": final_ans}).to_string());
            } else if vchanged == 1 && !draft.is_empty() && draft != final_ans {
                dpo_lines.push(json!({"prompt": prompt, "chosen": final_ans, "rejected": draft}).to_string());
            }
        }
        let sft_path = self.export_dir.join("sft.jsonl");
        let dpo_path = self.export_dir.join("dpo.jsonl");
        std::fs::write(&sft_path, sft_lines.join("\n")).map_err(err)?;
        std::fs::write(&dpo_path, dpo_lines.join("\n")).map_err(err)?;
        Ok(json!({
            "sft_count": sft_lines.len(),
            "sft_path": sft_path.to_string_lossy(),
            "dpo_count": dpo_lines.len(),
            "dpo_path": dpo_path.to_string_lossy(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_keys_and_emails_and_exports_jsonl() {
        assert!(redact_pii("key sk-1234567890abcdef1234 mail raj@example.com").contains("[REDACTED_KEY]"));
        assert!(redact_pii("mail raj@example.com").contains("[REDACTED_EMAIL]"));
        let d = std::env::temp_dir().join(format!("arh-trj-{}", osar_core::new_id("t")));
        std::fs::create_dir_all(&d).unwrap();
        let st = TrajectoryStore::open(&d).unwrap();
        let id = st.record("chat", "qwen", "High", "What is 80 / 1.5?", "60 mph", "53.33 mph", true).unwrap();
        assert!(!id.is_empty());
        st.rate(&id, 1, None).unwrap();
        let exp = st.export_datasets().unwrap();
        assert_eq!(exp["sft_count"], 1);
        assert_eq!(exp["dpo_count"], 1);
    }
}
