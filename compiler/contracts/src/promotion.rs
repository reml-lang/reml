//! Local read-only promotion contract that checks artifact, profile, and evidence identities.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const PROMOTION_REQUEST_SCHEMA: &str = "reml.promotion-request/1";
pub const PROMOTION_DECISION_SCHEMA: &str = "reml.promotion-decision/1";
pub const PROMOTION_REQUEST_V2_SCHEMA: &str = "reml.promotion-request/2";
pub const PROMOTION_DECISION_V2_SCHEMA: &str = "reml.promotion-decision/2";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PromotionGateStatus {
    Pass,
    Fail,
    Unknown,
    NotApplicable,
    Waived,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PromotionGateEvidence {
    pub gate: String,
    pub status: PromotionGateStatus,
    pub artifact_sha256: String,
    pub evidence_sha256: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PromotionWaiver {
    pub gate: String,
    pub scope_artifact_sha256: String,
    pub expires_at_epoch_seconds: u64,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PromotionRequest {
    pub schema: String,
    pub artifact_sha256: String,
    pub profile_artifact_sha256: String,
    pub required_gates: BTreeSet<String>,
    pub evidence: Vec<PromotionGateEvidence>,
    #[serde(default)]
    pub waivers: Vec<PromotionWaiver>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PromotionDecisionStatus {
    Pass,
    Fail,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PromotionDecision {
    pub schema: String,
    pub status: PromotionDecisionStatus,
    pub artifact_sha256: String,
    pub gate_statuses: BTreeMap<String, PromotionGateStatus>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromotionUnknownGovernance {
    pub claim: String,
    pub impact: String,
    pub owner: String,
    pub recheck_method: String,
    pub expires_at_epoch_seconds: u64,
    pub safe_fallback: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromotionGateEvidenceV2 {
    pub gate: String,
    pub status: PromotionGateStatus,
    pub artifact_sha256: String,
    pub evidence_sha256: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub unknown: Option<PromotionUnknownGovernance>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromotionWaiverV2 {
    pub gate: String,
    pub scope_artifact_sha256: String,
    pub expires_at_epoch_seconds: u64,
    pub reason: String,
    pub owner: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PromotionRequestV2 {
    pub schema: String,
    pub artifact_sha256: String,
    pub profile_artifact_sha256: String,
    pub required_gates: BTreeSet<String>,
    pub evidence: Vec<PromotionGateEvidenceV2>,
    #[serde(default)]
    pub waivers: Vec<PromotionWaiverV2>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PromotionDecisionV2 {
    pub schema: String,
    pub status: PromotionDecisionStatus,
    pub artifact_sha256: String,
    pub gate_statuses: BTreeMap<String, PromotionGateStatus>,
    pub governance_checked: bool,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum PromotionDecisionDocument {
    V1(PromotionDecision),
    V2(PromotionDecisionV2),
}

impl PromotionDecisionDocument {
    pub fn passed(&self) -> bool {
        match self {
            Self::V1(decision) => decision.status == PromotionDecisionStatus::Pass,
            Self::V2(decision) => decision.status == PromotionDecisionStatus::Pass,
        }
    }
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub fn verify_promotion(request: &PromotionRequest, now_epoch_seconds: u64) -> PromotionDecision {
    let mut problems = Vec::new();
    let mut gate_statuses = BTreeMap::new();
    if request.schema != PROMOTION_REQUEST_SCHEMA {
        problems.push("promotion.schema_mismatch".into());
    }
    if !valid_digest(&request.artifact_sha256) || !valid_digest(&request.profile_artifact_sha256) {
        problems.push("promotion.digest_invalid".into());
    } else if request.artifact_sha256 != request.profile_artifact_sha256 {
        problems.push("promotion.profile_artifact_mismatch".into());
    }
    let evidence_by_gate = request
        .evidence
        .iter()
        .map(|item| (item.gate.as_str(), item))
        .collect::<BTreeMap<_, _>>();
    if evidence_by_gate.len() != request.evidence.len() {
        problems.push("promotion.evidence_gate_duplicate".into());
    }
    for gate in &request.required_gates {
        let Some(evidence) = evidence_by_gate.get(gate.as_str()) else {
            gate_statuses.insert(gate.clone(), PromotionGateStatus::Unknown);
            problems.push(format!("promotion.evidence_missing: gate={gate}"));
            continue;
        };
        gate_statuses.insert(gate.clone(), evidence.status);
        if !valid_digest(&evidence.evidence_sha256)
            || evidence.artifact_sha256 != request.artifact_sha256
        {
            problems.push(format!("promotion.evidence_digest_mismatch: gate={gate}"));
            continue;
        }
        match evidence.status {
            PromotionGateStatus::Pass => {}
            PromotionGateStatus::Fail => {
                problems.push(format!("promotion.gate_failed: gate={gate}"));
            }
            PromotionGateStatus::Unknown => {
                problems.push(format!("promotion.gate_unknown: gate={gate}"));
            }
            PromotionGateStatus::NotApplicable => {
                if evidence
                    .reason
                    .as_deref()
                    .is_none_or(|value| value.trim().is_empty())
                {
                    problems.push(format!(
                        "promotion.not_applicable_reason_missing: gate={gate}"
                    ));
                }
            }
            PromotionGateStatus::Waived => {
                let waiver = request.waivers.iter().find(|waiver| waiver.gate == *gate);
                match waiver {
                    None => problems.push(format!("promotion.waiver_missing: gate={gate}")),
                    Some(waiver) if waiver.scope_artifact_sha256 != request.artifact_sha256 => {
                        problems.push(format!("promotion.waiver_scope_mismatch: gate={gate}"));
                    }
                    Some(waiver) if waiver.expires_at_epoch_seconds <= now_epoch_seconds => {
                        problems.push(format!("promotion.waiver_expired: gate={gate}"));
                    }
                    Some(waiver) if waiver.reason.trim().is_empty() => {
                        problems.push(format!("promotion.waiver_reason_missing: gate={gate}"));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    let status = if problems.iter().any(|problem| {
        !problem.starts_with("promotion.gate_unknown")
            && !problem.starts_with("promotion.evidence_missing")
    }) {
        PromotionDecisionStatus::Fail
    } else if problems.is_empty() {
        PromotionDecisionStatus::Pass
    } else {
        PromotionDecisionStatus::Unknown
    };
    PromotionDecision {
        schema: PROMOTION_DECISION_SCHEMA.into(),
        status,
        artifact_sha256: request.artifact_sha256.clone(),
        gate_statuses,
        problems,
    }
}

pub fn verify_promotion_v2(
    request: &PromotionRequestV2,
    now_epoch_seconds: u64,
) -> PromotionDecisionV2 {
    let v1 = PromotionRequest {
        schema: PROMOTION_REQUEST_SCHEMA.into(),
        artifact_sha256: request.artifact_sha256.clone(),
        profile_artifact_sha256: request.profile_artifact_sha256.clone(),
        required_gates: request.required_gates.clone(),
        evidence: request
            .evidence
            .iter()
            .map(|evidence| PromotionGateEvidence {
                gate: evidence.gate.clone(),
                status: evidence.status,
                artifact_sha256: evidence.artifact_sha256.clone(),
                evidence_sha256: evidence.evidence_sha256.clone(),
                reason: evidence.reason.clone(),
            })
            .collect(),
        waivers: request
            .waivers
            .iter()
            .map(|waiver| PromotionWaiver {
                gate: waiver.gate.clone(),
                scope_artifact_sha256: waiver.scope_artifact_sha256.clone(),
                expires_at_epoch_seconds: waiver.expires_at_epoch_seconds,
                reason: waiver.reason.clone(),
            })
            .collect(),
    };
    let base = verify_promotion(&v1, now_epoch_seconds);
    let mut problems = base.problems;
    if request.schema != PROMOTION_REQUEST_V2_SCHEMA {
        problems.push("promotion.schema_mismatch".into());
    }
    for evidence in &request.evidence {
        match evidence.status {
            PromotionGateStatus::Unknown => match &evidence.unknown {
                None => problems.push(format!(
                    "promotion.unknown_governance_missing: gate={}",
                    evidence.gate
                )),
                Some(unknown) => {
                    for (field, value) in [
                        ("claim", unknown.claim.as_str()),
                        ("impact", unknown.impact.as_str()),
                        ("owner", unknown.owner.as_str()),
                        ("recheck_method", unknown.recheck_method.as_str()),
                        ("safe_fallback", unknown.safe_fallback.as_str()),
                    ] {
                        if value.trim().is_empty() {
                            problems.push(format!(
                                "promotion.unknown_governance_invalid: gate={}; field={field}",
                                evidence.gate
                            ));
                        }
                    }
                    if unknown.expires_at_epoch_seconds <= now_epoch_seconds {
                        problems.push(format!("promotion.unknown_expired: gate={}", evidence.gate));
                    }
                }
            },
            _ if evidence.unknown.is_some() => problems.push(format!(
                "promotion.unknown_governance_unexpected: gate={}",
                evidence.gate
            )),
            _ => {}
        }
    }
    for waiver in &request.waivers {
        if waiver.owner.trim().is_empty() {
            problems.push(format!(
                "promotion.waiver_owner_missing: gate={}",
                waiver.gate
            ));
        }
    }
    problems.sort();
    problems.dedup();
    let status = if problems.iter().any(|problem| {
        !problem.starts_with("promotion.gate_unknown")
            && !problem.starts_with("promotion.evidence_missing")
    }) {
        PromotionDecisionStatus::Fail
    } else if problems.is_empty() {
        PromotionDecisionStatus::Pass
    } else {
        PromotionDecisionStatus::Unknown
    };
    PromotionDecisionV2 {
        schema: PROMOTION_DECISION_V2_SCHEMA.into(),
        status,
        artifact_sha256: request.artifact_sha256.clone(),
        gate_statuses: base.gate_statuses,
        governance_checked: true,
        problems,
    }
}

pub fn verify_promotion_document(
    bytes: &[u8],
    now_epoch_seconds: u64,
) -> Result<PromotionDecisionDocument, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| format!("promotion.input_invalid: {error}"))?;
    match value.get("schema").and_then(serde_json::Value::as_str) {
        Some(PROMOTION_REQUEST_SCHEMA) => {
            let request: PromotionRequest = serde_json::from_value(value)
                .map_err(|error| format!("promotion.input_invalid: {error}"))?;
            Ok(PromotionDecisionDocument::V1(verify_promotion(
                &request,
                now_epoch_seconds,
            )))
        }
        Some(PROMOTION_REQUEST_V2_SCHEMA) => {
            let request: PromotionRequestV2 = serde_json::from_value(value)
                .map_err(|error| format!("promotion.input_invalid: {error}"))?;
            Ok(PromotionDecisionDocument::V2(verify_promotion_v2(
                &request,
                now_epoch_seconds,
            )))
        }
        Some(_) | None => Err("promotion.input_invalid: unsupported or missing schema".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(status: PromotionGateStatus) -> PromotionRequest {
        PromotionRequest {
            schema: PROMOTION_REQUEST_SCHEMA.into(),
            artifact_sha256: "a".repeat(64),
            profile_artifact_sha256: "a".repeat(64),
            required_gates: BTreeSet::from(["runtime".into()]),
            evidence: vec![PromotionGateEvidence {
                gate: "runtime".into(),
                status,
                artifact_sha256: "a".repeat(64),
                evidence_sha256: "b".repeat(64),
                reason: None,
            }],
            waivers: Vec::new(),
        }
    }

    #[test]
    fn positive_unknown_and_digest_reattachment_are_distinct() {
        assert_eq!(
            verify_promotion(&request(PromotionGateStatus::Pass), 100).status,
            PromotionDecisionStatus::Pass
        );
        assert_eq!(
            verify_promotion(&request(PromotionGateStatus::Unknown), 100).status,
            PromotionDecisionStatus::Unknown
        );
        let mut rebound = request(PromotionGateStatus::Pass);
        rebound.evidence[0].artifact_sha256 = "c".repeat(64);
        assert_eq!(
            verify_promotion(&rebound, 100).status,
            PromotionDecisionStatus::Fail
        );
    }

    #[test]
    fn expired_waiver_fails_closed() {
        let mut value = request(PromotionGateStatus::Waived);
        value.waivers.push(PromotionWaiver {
            gate: "runtime".into(),
            scope_artifact_sha256: "a".repeat(64),
            expires_at_epoch_seconds: 99,
            reason: "temporary host outage".into(),
        });
        let decision = verify_promotion(&value, 100);
        assert_eq!(decision.status, PromotionDecisionStatus::Fail);
        assert!(decision.problems[0].starts_with("promotion.waiver_expired"));
    }

    #[test]
    fn v2_unknown_requires_owner_expiry_and_fallback() {
        let request = PromotionRequestV2 {
            schema: PROMOTION_REQUEST_V2_SCHEMA.into(),
            artifact_sha256: "a".repeat(64),
            profile_artifact_sha256: "a".repeat(64),
            required_gates: BTreeSet::from(["runtime".into()]),
            evidence: vec![PromotionGateEvidenceV2 {
                gate: "runtime".into(),
                status: PromotionGateStatus::Unknown,
                artifact_sha256: "a".repeat(64),
                evidence_sha256: "b".repeat(64),
                reason: Some("host evidence pending".into()),
                unknown: Some(PromotionUnknownGovernance {
                    claim: "runtime parity".into(),
                    impact: "release remains blocked".into(),
                    owner: "runtime-owner".into(),
                    recheck_method: "run host matrix".into(),
                    expires_at_epoch_seconds: 200,
                    safe_fallback: "do not publish".into(),
                }),
            }],
            waivers: Vec::new(),
        };
        let decision = verify_promotion_v2(&request, 100);
        assert_eq!(decision.status, PromotionDecisionStatus::Unknown);
        let expired = verify_promotion_v2(&request, 200);
        assert_eq!(expired.status, PromotionDecisionStatus::Fail);
        assert!(
            expired.problems[0].starts_with("promotion.gate_unknown")
                || expired.problems[0].starts_with("promotion.unknown_expired")
        );
        assert!(expired
            .problems
            .iter()
            .any(|problem| problem.starts_with("promotion.unknown_expired")));
    }

    #[test]
    fn document_dispatch_preserves_v1_and_adds_v2() {
        let v1 = serde_json::to_vec(&request(PromotionGateStatus::Pass)).expect("v1");
        let decision = verify_promotion_document(&v1, 100).expect("decision");
        assert!(decision.passed());

        let mut value = serde_json::to_value(request(PromotionGateStatus::Pass)).expect("value");
        value["schema"] = serde_json::Value::String(PROMOTION_REQUEST_V2_SCHEMA.into());
        value["waivers"] = serde_json::json!([]);
        let decision =
            verify_promotion_document(&serde_json::to_vec(&value).expect("v2 bytes"), 100)
                .expect("decision");
        assert!(decision.passed());
    }
}
