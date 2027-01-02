//! Source of truth for per-engine availability of network and data operations audited by RNDPECH.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use reml_contracts::stdlib_api::{manifest, StdApiCategory};

const MATRIX: &str = include_str!("../data/execution_availability.csv");

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutionAvailabilityRow<'a> {
    pub operation: &'a str,
    pub engine: &'a str,
    pub target: &'a str,
    pub stage: &'a str,
    pub feature: &'a str,
    pub capability: &'a str,
    pub status: &'a str,
    pub evidence_kind: &'a str,
    pub evidence_path: &'a str,
    pub verified_at: &'a str,
    pub fixture: &'a str,
    pub runtime_owner: &'a str,
}

pub fn rows() -> Result<Vec<ExecutionAvailabilityRow<'static>>, String> {
    MATRIX
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let columns = line.split(',').collect::<Vec<_>>();
            if columns.len() != 12 {
                return Err(format!("RNDPECH availability列数不正: {line}"));
            }
            Ok(ExecutionAvailabilityRow {
                operation: columns[0],
                engine: columns[1],
                target: columns[2],
                stage: columns[3],
                feature: columns[4],
                capability: columns[5],
                status: columns[6],
                evidence_kind: columns[7],
                evidence_path: columns[8],
                verified_at: columns[9],
                fixture: columns[10],
                runtime_owner: columns[11],
            })
        })
        .collect()
}

/// `2027-01-02` の形か。
fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

pub fn validate_rows(rows: &[ExecutionAvailabilityRow<'_>]) -> Result<(), String> {
    let canonical = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut keys = BTreeSet::new();
    let mut engines = BTreeMap::<&str, BTreeSet<&str>>::new();

    for row in rows {
        let key = (row.operation, row.engine, row.target);
        if !keys.insert(key) {
            return Err(format!("RNDPECH availability重複: {key:?}"));
        }
        if !canonical.contains(row.operation) {
            return Err(format!(
                "canonical manifestにないoperation: {}",
                row.operation
            ));
        }
        if !matches!(row.engine, "mir" | "native")
            || !matches!(row.target, "portable" | "host")
            || !matches!(row.stage, "current" | "experimental")
            || !matches!(
                row.status,
                "supported" | "narrow" | "unsupported" | "not_audited"
            )
            || row.feature.is_empty()
            || row.capability.is_empty()
            || row.evidence_kind.is_empty()
            || row.runtime_owner.is_empty()
        {
            return Err(format!("RNDPECH availability分類不正: {key:?}"));
        }
        if !repository_root.join(row.evidence_path).is_file()
            || !repository_root.join(row.fixture).is_file()
        {
            return Err(format!(
                "RNDPECH availability証拠が存在しません: {}",
                row.operation
            ));
        }
        if !is_date(row.verified_at) {
            return Err(format!("RNDPECH verified_at不正: {}", row.operation));
        }
        engines.entry(row.operation).or_default().insert(row.engine);
    }

    for (operation, operation_engines) in engines {
        if operation_engines != BTreeSet::from(["mir", "native"]) {
            return Err(format!("engine監査が片側だけです: {operation}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rndpech_availability_is_canonical_and_has_evidence_for_both_engines() {
        let rows = rows().expect("matrix parse");
        validate_rows(&rows).expect("matrix valid");
        assert_eq!(rows.len(), 52);
        assert_eq!(
            rows.iter()
                .map(|row| row.operation)
                .collect::<BTreeSet<_>>()
                .len(),
            26
        );
    }
}
