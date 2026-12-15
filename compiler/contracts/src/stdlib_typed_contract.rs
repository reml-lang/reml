//! Checked projection of the standard library's typed contract.
//!
//! Machine-readable snapshot for detecting drift between the frontend surface,
//! canonical manifest, and engine implementations. The language spec remains authoritative.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::stdlib_api::{manifest, StdApiCategory};

pub const STDLIB_TYPED_CONTRACT_SCHEMA_VERSION: &str = "reml.stdlib-typed-contract-projection/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TypedContractStatus {
    Current,
    Planned,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MirAvailability {
    Supported,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedContractEntry {
    pub source_path: String,
    pub signature: String,
    pub type_fingerprint: String,
    pub failure_envelope: String,
    pub status: TypedContractStatus,
    pub mir_availability: MirAvailability,
    pub fixtures: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedContractEntry {
    pub source_path: String,
    pub status: TypedContractStatus,
    pub mir_availability: MirAvailability,
    pub owner: String,
    pub reopen_condition: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractAllowlistEntry {
    pub finding_id: String,
    pub source_path: String,
    pub owner: String,
    pub reason: String,
    pub deadline: String,
    pub reopen_condition: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibTypedContractProjection {
    pub schema_version: String,
    pub source: String,
    pub entries: Vec<TypedContractEntry>,
    pub planned: Vec<PlannedContractEntry>,
    pub allowlist: Vec<ContractAllowlistEntry>,
}

pub fn projection() -> StdlibTypedContractProjection {
    serde_json::from_str(include_str!(
        "../data/stdlib_typed_contract_projection.json"
    ))
    .expect("checked-in typed contract projectionはschemaに適合する")
}

pub fn type_fingerprint(signature: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in signature.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{hash:016x}")
}

pub fn validate_projection(projection: &StdlibTypedContractProjection) -> Result<(), String> {
    if projection.schema_version != STDLIB_TYPED_CONTRACT_SCHEMA_VERSION {
        return Err(format!(
            "未対応typed contract schema: {}",
            projection.schema_version
        ));
    }
    if projection.source.trim().is_empty() {
        return Err("projection sourceが空です".into());
    }
    let canonical_values = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let mut paths = BTreeSet::new();
    for entry in &projection.entries {
        if !paths.insert(entry.source_path.as_str()) {
            return Err(format!("typed contract path重複: {}", entry.source_path));
        }
        if !canonical_values.contains(&entry.source_path) {
            return Err(format!(
                "canonical manifestにないcurrent path: {}",
                entry.source_path
            ));
        }
        if entry.status != TypedContractStatus::Current {
            return Err(format!("entriesはcurrentのみ: {}", entry.source_path));
        }
        if entry.type_fingerprint != type_fingerprint(&entry.signature) {
            return Err(format!("type fingerprint不一致: {}", entry.source_path));
        }
        if entry.fixtures.is_empty() {
            return Err(format!("fixtureなしcurrent path: {}", entry.source_path));
        }
    }
    for entry in &projection.planned {
        if entry.status != TypedContractStatus::Planned
            || entry.mir_availability != MirAvailability::Unsupported
            || entry.owner.trim().is_empty()
            || entry.reopen_condition.trim().is_empty()
        {
            return Err(format!("planned contract分類不備: {}", entry.source_path));
        }
    }
    for entry in &projection.allowlist {
        if entry.finding_id.trim().is_empty()
            || entry.source_path.trim().is_empty()
            || entry.owner.trim().is_empty()
            || entry.reason.trim().is_empty()
            || entry.deadline.trim().is_empty()
            || entry.reopen_condition.trim().is_empty()
        {
            return Err(
                "allowlistにはfinding/owner/reason/deadline/reopen conditionが必要です".into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_projection_preserves_canonical_paths_and_fingerprints() {
        let projection = projection();
        validate_projection(&projection).expect("typed projection valid");
        assert_eq!(projection.entries.len(), 17);
        assert_eq!(projection.planned.len(), 3);
        assert_eq!(projection.allowlist.len(), 1);
    }
}
