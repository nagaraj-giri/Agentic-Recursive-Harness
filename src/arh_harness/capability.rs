//! Capability profiles (redesign spec v2 §2.2): observed per-(provider, model) reliability from
//! the usage ledger, with a minimum sample count and a safe fallback for unseen models.
//! Model family/branding is never treated as capability; only recorded outcomes adapt scaffolds.
use serde_json::Value;

/// Below this many recorded calls, observed stats are too noisy to adapt from.
pub const MIN_SAMPLES: u32 = 8;
/// Window of usage history considered for a profile.
pub const WINDOW_MS: i64 = 30 * 86_400_000;

#[derive(Debug, Clone, PartialEq)]
pub struct CapabilityProfile {
    pub provider_id: String,
    pub model_id: String,
    pub sample_count: u32,
    pub success_rate: Option<f64>,
    pub avg_latency_ms: Option<u64>,
    pub cost_aed: Option<f64>,
    /// Simple count-based confidence (0..1); saturates at 32 samples. Not a calibrated probability.
    pub confidence: Option<f64>,
}

impl CapabilityProfile {
    /// Build from `Store::usage_by_model` rows; `None` when the model has no recorded calls.
    pub fn from_rows(rows: &[Value], provider: &str, model: &str) -> Option<Self> {
        let row = rows.iter().find(|r| {
            r["provider"].as_str() == Some(provider) && r["model"].as_str() == Some(model)
        })?;
        let calls = row["calls"].as_u64()? as u32;
        if calls == 0 {
            return None;
        }
        let errors = row["errors"].as_u64().unwrap_or(0).min(calls as u64);
        Some(Self {
            provider_id: provider.into(),
            model_id: model.into(),
            sample_count: calls,
            success_rate: Some((calls as u64 - errors) as f64 / calls as f64),
            avg_latency_ms: row["avg_ms"].as_u64(),
            cost_aed: row["cost_aed"].as_f64(),
            confidence: Some((calls as f64 / 32.0).min(1.0)),
        })
    }

    /// Enough evidence to adapt from (spec: do not overreact to one success or failure).
    pub fn actionable(&self) -> bool {
        self.sample_count >= MIN_SAMPLES
    }

    /// Demonstrated weak reliability: struggles to complete calls cleanly.
    pub fn weak(&self) -> bool {
        self.actionable() && self.success_rate.map(|s| s < 0.7).unwrap_or(false)
    }

    /// Demonstrated strong reliability: may shed basic scaffolds.
    pub fn strong(&self) -> bool {
        self.actionable() && self.success_rate.map(|s| s >= 0.9).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(calls: u64, errors: u64) -> Vec<Value> {
        vec![json!({"provider": "ollama", "model": "m1", "calls": calls, "errors": errors, "avg_ms": 1200, "cost_aed": 0.0})]
    }

    #[test]
    fn unknown_model_has_no_profile_and_stays_on_safe_defaults() {
        assert!(CapabilityProfile::from_rows(&rows(50, 0), "ollama", "never-seen").is_none());
        assert!(CapabilityProfile::from_rows(&[], "ollama", "m1").is_none());
    }

    #[test]
    fn minimum_sample_count_gates_adaptation() {
        let few = CapabilityProfile::from_rows(&rows(3, 3), "ollama", "m1").unwrap();
        assert!(!few.actionable() && !few.weak());
        let many = CapabilityProfile::from_rows(&rows(MIN_SAMPLES as u64, 6), "ollama", "m1").unwrap();
        assert!(many.actionable() && many.weak());
        let strong = CapabilityProfile::from_rows(&rows(20, 1), "ollama", "m1").unwrap();
        assert!(strong.strong() && !strong.weak());
    }

    #[test]
    fn confidence_saturates_and_success_rate_is_bounded() {
        let p = CapabilityProfile::from_rows(&rows(100, 0), "ollama", "m1").unwrap();
        assert_eq!(p.confidence, Some(1.0));
        assert_eq!(p.success_rate, Some(1.0));
        let bad = CapabilityProfile::from_rows(&rows(10, 99), "ollama", "m1").unwrap();
        assert_eq!(bad.success_rate, Some(0.0));
    }
}
