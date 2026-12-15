//! 実際の成果物と信頼済みポリシーから公開可否を判定する。

use ed25519_dalek::{Signature, VerifyingKey};
use reml_execution::cache::sha256_bytes;
use reml_execution::registry::decode_hex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const REQUEST_SCHEMA: &str = "reml.promotion-request/3";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema: String,
    id: String,
    artifact_signers: BTreeMap<String, String>,
    approvers: BTreeMap<String, String>,
    gates: BTreeMap<String, GatePolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GatePolicy {
    required: bool,
    owner: String,
    recheck_method: String,
    recheck_by_epoch_seconds: u64,
    #[serde(default)]
    exception_approvers: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: String,
    artifact_sha256: String,
    artifact_signature: Option<ArtifactSignature>,
    #[serde(default)]
    evidence: Vec<Evidence>,
    #[serde(default)]
    approvals: Vec<Approval>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtifactSignature {
    key_id: String,
    signature: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum EvidenceStatus {
    Pass,
    Fail,
    Unknown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    gate: String,
    status: EvidenceStatus,
    artifact_sha256: String,
    evidence_sha256: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    gate: String,
    approver: String,
    artifact_sha256: String,
    evidence_sha256: String,
    reason: String,
    expires_at_epoch_seconds: u64,
    signature: String,
}

#[derive(Serialize)]
struct Remediation {
    owner: String,
    recheck_method: String,
    deadline_epoch_seconds: u64,
    overdue: bool,
}

#[derive(Serialize)]
struct GateDecision {
    required: bool,
    original_status: EvidenceStatus,
    evidence_sha256: Option<String>,
    remediation: Option<Remediation>,
    approved_exception: Option<Approval>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Pass,
    PassWithExceptions,
    Hold,
    Fail,
}

#[derive(Serialize)]
pub(crate) struct Report {
    schema: &'static str,
    status: Status,
    artifact_sha256: String,
    policy_id: String,
    policy_sha256: String,
    verified_at_epoch_seconds: u64,
    artifact_hash_verified: bool,
    artifact_signature_verified: bool,
    gates: BTreeMap<String, GateDecision>,
    problems: Vec<String>,
}

impl Report {
    pub(crate) fn permits_release(&self) -> bool {
        matches!(self.status, Status::Pass | Status::PassWithExceptions)
    }
}

pub(crate) fn verify(
    input: &[u8],
    policy_bytes: &[u8],
    actual_sha256: &str,
    now: u64,
) -> Result<Report, String> {
    let request: Request = serde_json::from_slice(input)
        .map_err(|error| format!("promotion.input_invalid: {error}"))?;
    if request.schema != REQUEST_SCHEMA || !valid_digest(&request.artifact_sha256) {
        return Err("promotion.input_invalid: requestの版または成果物ハッシュが不正です".into());
    }
    let policy: Policy = serde_json::from_slice(policy_bytes)
        .map_err(|error| format!("promotion.policy.invalid: {error}"))?;
    policy.validate()?;
    let policy_sha256 = sha256_bytes(policy_bytes);
    let verdict = evaluate(request, policy, policy_sha256, actual_sha256, now);
    Ok(verdict)
}

impl Policy {
    fn validate(&self) -> Result<(), String> {
        if self.schema != "reml.release-policy/1"
            || self.id.trim().is_empty()
            || self.artifact_signers.is_empty()
            || self
                .artifact_signers
                .iter()
                .chain(&self.approvers)
                .any(|(id, key)| id.trim().is_empty() || verifying_key(key).is_none())
            || self.gates.iter().any(|(id, gate)| {
                id.trim().is_empty()
                    || protected_gate(id)
                    || gate.owner.trim().is_empty()
                    || gate.recheck_method.trim().is_empty()
                    || gate.recheck_by_epoch_seconds == 0
                    || gate
                        .exception_approvers
                        .iter()
                        .any(|id| !self.approvers.contains_key(id))
            })
        {
            return Err(
                "promotion.policy.invalid: 信頼鍵、検査項目、責任者、期限を確認してください".into(),
            );
        }
        Ok(())
    }
}

fn evaluate(
    request: Request,
    policy: Policy,
    policy_sha256: String,
    actual_sha256: &str,
    now: u64,
) -> Report {
    let mut problems = Vec::new();
    let mut pending = false;
    let hash_verified = request.artifact_sha256 == actual_sha256;
    if !hash_verified {
        problems.push("promotion.artifact.digest_mismatch".into());
    }
    let signature_verified = request.artifact_signature.as_ref().is_some_and(|proof| {
        let payload = ("reml.release-artifact/1", &policy_sha256, actual_sha256);
        verify_signature(
            policy.artifact_signers.get(&proof.key_id),
            &payload,
            &proof.signature,
        )
    });
    if !signature_verified {
        problems.push("promotion.artifact.signature_unverified".into());
    }

    let mut evidence = BTreeMap::new();
    for original in request.evidence {
        if !policy.gates.contains_key(&original.gate)
            || original.artifact_sha256 != actual_sha256
            || !valid_digest(&original.evidence_sha256)
        {
            problems.push(format!(
                "promotion.evidence.invalid: gate={}",
                original.gate
            ));
        } else if evidence.insert(original.gate.clone(), original).is_some() {
            problems.push("promotion.evidence.duplicate".into());
        }
    }
    let mut submitted = BTreeMap::new();
    for approval in request.approvals {
        if protected_gate(&approval.gate) {
            problems.push(format!(
                "promotion.approval.prohibited: gate={}",
                approval.gate
            ));
        } else if !policy.gates.contains_key(&approval.gate) {
            problems.push(format!(
                "promotion.approval.gate_mismatch: gate={}",
                approval.gate
            ));
        } else if submitted.insert(approval.gate.clone(), approval).is_some() {
            problems.push("promotion.approval.duplicate".into());
        }
    }

    let mut gates = BTreeMap::new();
    for (id, gate) in &policy.gates {
        let original = evidence.remove(id);
        let original_status = original
            .as_ref()
            .map_or(EvidenceStatus::Unknown, |item| item.status);
        let approval = submitted.remove(id).and_then(|approval| {
            let verified = verify_approval(
                &policy,
                gate,
                &policy_sha256,
                &approval,
                original.as_ref(),
                now,
            );
            if let Err(code) = verified {
                problems.push(format!("{code}: gate={id}"));
                None
            } else {
                Some(approval)
            }
        });
        if original_status == EvidenceStatus::Fail && approval.is_none() && gate.required {
            problems.push(format!("promotion.gate.failed: gate={id}"));
        }
        let remediation = (original_status == EvidenceStatus::Unknown).then(|| {
            pending |= gate.required;
            Remediation {
                owner: gate.owner.clone(),
                recheck_method: gate.recheck_method.clone(),
                deadline_epoch_seconds: gate.recheck_by_epoch_seconds,
                overdue: now >= gate.recheck_by_epoch_seconds,
            }
        });
        gates.insert(
            id.clone(),
            GateDecision {
                required: gate.required,
                original_status,
                evidence_sha256: original.map(|item| item.evidence_sha256),
                remediation,
                approved_exception: approval,
            },
        );
    }
    let status = if !problems.is_empty() {
        Status::Fail
    } else if pending {
        Status::Hold
    } else if gates.values().any(|gate| gate.approved_exception.is_some()) {
        Status::PassWithExceptions
    } else {
        Status::Pass
    };
    Report {
        schema: "reml.promotion-decision/3",
        status,
        artifact_sha256: actual_sha256.into(),
        policy_id: policy.id,
        policy_sha256,
        verified_at_epoch_seconds: now,
        artifact_hash_verified: hash_verified,
        artifact_signature_verified: signature_verified,
        gates,
        problems,
    }
}

fn verify_approval(
    policy: &Policy,
    gate: &GatePolicy,
    policy_sha256: &str,
    approval: &Approval,
    original: Option<&Evidence>,
    now: u64,
) -> Result<(), &'static str> {
    let Some(original) = original.filter(|item| item.status == EvidenceStatus::Fail) else {
        return Err("promotion.approval.failure_unconfirmed");
    };
    if !gate.exception_approvers.contains(&approval.approver) {
        return Err("promotion.approval.unauthorized");
    }
    if approval.artifact_sha256 != original.artifact_sha256
        || approval.evidence_sha256 != original.evidence_sha256
    {
        return Err("promotion.approval.scope_mismatch");
    }
    if approval.expires_at_epoch_seconds <= now {
        return Err("promotion.approval.expired");
    }
    if approval.reason.trim().is_empty() {
        return Err("promotion.approval.reason_missing");
    }
    let payload = (
        "reml.release-exception/1",
        policy_sha256,
        &approval.gate,
        &approval.artifact_sha256,
        &approval.evidence_sha256,
        &approval.approver,
        &approval.reason,
        approval.expires_at_epoch_seconds,
    );
    if !verify_signature(
        policy.approvers.get(&approval.approver),
        &payload,
        &approval.signature,
    ) {
        return Err("promotion.approval.signature_invalid");
    }
    Ok(())
}

fn protected_gate(gate: &str) -> bool {
    matches!(gate, "artifact_hash" | "artifact_signature")
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn verifying_key(encoded: &str) -> Option<VerifyingKey> {
    VerifyingKey::from_bytes(&decode_hex(encoded).ok()?).ok()
}

fn verify_signature(key: Option<&String>, payload: &impl Serialize, signature: &str) -> bool {
    let Some(key) = key.and_then(|encoded| verifying_key(encoded)) else {
        return false;
    };
    let (Ok(payload), Ok(signature)) = (serde_json::to_vec(payload), decode_hex(signature)) else {
        return false;
    };
    key.verify_strict(&payload, &Signature::from_bytes(&signature))
        .is_ok()
}
