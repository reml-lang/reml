//! 台帳の確認済みの事実だけで期限を判定する。時計とファイルシステムには依存しない。
use super::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};
use time::{format_description::well_known::Rfc3339, Duration, OffsetDateTime, UtcOffset};

#[cfg(test)]
mod tests;

const DEFAULTS: &str = include_str!("../../../storage/cleanup.toml");

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    version: u32,
    hours: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<Thresholds>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Thresholds {
    pub critical_gib: u32,
    pub recover_gib: u32,
    pub normal_gib: u32,
}

impl Policy {
    pub fn load(override_text: Option<&str>) -> Result<Self> {
        let defaults: Self = toml::from_str(DEFAULTS)?;
        let Some(text) = override_text else {
            return Ok(defaults);
        };
        let custom: Self = toml::from_str(text)?;
        if custom.version != defaults.version
            || custom.hours.keys().ne(defaults.hours.keys())
            || custom.space.is_some_and(|s| {
                !(0 < s.critical_gib
                    && s.critical_gib < s.recover_gib
                    && s.recover_gib < s.normal_gib)
            })
            || custom.hours.values().any(|&v| v == 0)
        {
            return Err(
                "保存規則の版・種類・保存時間・空き容量のしきい値を確認してください".into(),
            );
        }
        Ok(custom)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub id: String,
    pub path: PathBuf,
    pub purpose: String,
    #[serde(default)]
    keep: bool,
    state: Option<String>,
    last_used: Option<String>,
    #[serde(default)]
    pub events: BTreeMap<String, Option<String>>,
    #[serde(default)]
    evidence: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Outcome {
    Candidate,
    Archive,
    Protected,
    Retain,
    Undetermined,
}

#[derive(Debug, Serialize)]
pub(super) struct Decision {
    pub outcome: Outcome,
    pub reason: String,
    pub expires_at: Option<String>,
}

impl Decision {
    pub fn new(outcome: Outcome, reason: &str) -> Self {
        Self {
            outcome,
            reason: reason.into(),
            expires_at: None,
        }
    }

    pub fn unknown(reason: &str) -> Self {
        Self::new(Outcome::Undetermined, reason)
    }
}

fn timestamp(value: Option<&str>) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(value?, &Rfc3339)
        .ok()?
        .checked_to_offset(UtcOffset::UTC)
}

impl Entry {
    pub fn cache(id: &str, path: PathBuf, rule: &str, since: &str, last: &str) -> Self {
        let evidence = match rule {
            "obsolete" => vec!["retired", "configuration_verified", "unreferenced"],
            "incremental" => vec!["newer_session"],
            _ => vec![],
        };
        Self {
            id: id.into(),
            path,
            purpose: "reusable".into(),
            keep: false,
            state: Some("idle".into()),
            last_used: Some(last.into()),
            events: BTreeMap::from([(rule.into(), Some(since.into()))]),
            evidence: evidence.into_iter().map(String::from).collect(),
        }
    }

    pub fn dedicated(id: String, state: &str, completed: Option<String>, keep: bool) -> Self {
        let mut entry = Self {
            id,
            path: "target".into(),
            purpose: "temporary".into(),
            keep,
            state: Some(state.into()),
            last_used: completed.clone(),
            events: BTreeMap::new(),
            evidence: BTreeSet::new(),
        };
        if completed.is_some() && state == "idle" {
            entry.events.insert("temporary".into(), completed);
            entry
                .evidence
                .extend(["completed", "results_saved", "dedicated_output"].map(String::from));
        }
        entry
    }

    fn missing_evidence(&self, kind: &str) -> Option<&'static str> {
        let required: &[&str] = match kind {
            "temporary" => &["completed", "results_saved", "dedicated_output"],
            "object" => &["final_exists", "unreferenced", "debug_unreferenced"],
            "incremental" => {
                return (!self.evidence.contains("newer_session")
                    && !self.evidence.contains("retired"))
                .then_some("newer_session_or_retired")
            }
            "test_binary" => &["unreferenced", "reproducible"],
            "obsolete" => &["retired", "configuration_verified", "unreferenced"],
            "dependency" => &["unreferenced", "dependencies_locked", "sources_available"],
            "log" => &[],
            _ => return Some("unknown_rule"),
        };
        required
            .iter()
            .copied()
            .find(|key| !self.evidence.contains(*key))
    }

    pub fn decide(&self, policy: &Policy, now: OffsetDateTime) -> Decision {
        use Outcome::*;
        if self.keep || matches!(self.purpose.as_str(), "protected" | "archive") {
            return Decision::new(Protected, "explicit_protection");
        }
        if !matches!(self.purpose.as_str(), "temporary" | "reusable") {
            return Decision::unknown("unknown_purpose");
        }
        match self.state.as_deref() {
            Some("idle") => {}
            Some("active") => return Decision::new(Protected, "in_use"),
            Some("unfinished") => return Decision::unknown("unfinished"),
            Some("invalid_evidence") => return Decision::unknown("invalid_evidence"),
            Some("failed") => return Decision::unknown("run_failed"),
            Some("interrupted") => return Decision::unknown("interrupted"),
            _ => return Decision::unknown("unconfirmed_state"),
        }
        if self.events.is_empty() {
            return Decision::unknown("missing_event");
        }
        if self.events.contains_key("temporary") && self.purpose != "temporary" {
            return Decision::new(Protected, "not_dedicated");
        }
        // 検証用の出力は、個別のキャッシュ規則だけでは完了を証明できない。
        let log = self.events.contains_key("log");
        if self.purpose == "temporary" && !log && !self.events.contains_key("temporary") {
            return Decision::unknown("missing_completion");
        }
        let Some(last) = timestamp(self.last_used.as_deref()) else {
            return Decision::unknown("unknown_last_use");
        };
        let mut deadline = last;
        for (kind, event) in &self.events {
            let Some(hours) = policy.hours.get(kind) else {
                return Decision::unknown("unknown_rule");
            };
            let Some(since) = timestamp(event.as_deref()) else {
                return Decision::unknown("unknown_event_time");
            };
            if last > now || since > now {
                return Decision::unknown("future_timestamp");
            }
            if let Some(key) = self.missing_evidence(kind) {
                return Decision::unknown(&format!("missing:{key}"));
            }
            let Some(due) = last
                .max(since)
                .checked_add(Duration::hours(i64::from(*hours)))
            else {
                return Decision::unknown("invalid_deadline");
            };
            deadline = deadline.max(due);
        }
        let Ok(expires) = deadline.format(&Rfc3339) else {
            return Decision::unknown("invalid_deadline");
        };
        let (outcome, reason) = if now < deadline {
            (Retain, "not_due")
        } else if log {
            (Archive, "archive_only")
        } else {
            (Candidate, "expired_and_verified")
        };
        Decision {
            outcome,
            reason: reason.into(),
            expires_at: Some(expires),
        }
    }
}
