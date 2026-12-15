//! Matrix of public parser routes and evidence stages audited by RPPETH.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use reml_contracts::stdlib_api::{manifest, StdApiCategory};

const MATRIX: &str = include_str!("../data/parse/engine-route-matrix.csv");

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParseRouteRow<'a> {
    pub operation: &'a str,
    pub engine: &'a str,
    pub target: &'a str,
    pub profile: &'a str,
    pub capability: &'a str,
    pub availability: &'a str,
    pub evidence_stage: &'a str,
    pub fixture: &'a str,
    pub evidence: &'a str,
    pub reason: &'a str,
}

pub fn rows() -> Result<Vec<ParseRouteRow<'static>>, String> {
    MATRIX
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let columns = line.split(',').collect::<Vec<_>>();
            if columns.len() != 10 {
                return Err(format!("parse route matrix列数不正: {line}"));
            }
            Ok(ParseRouteRow {
                operation: columns[0],
                engine: columns[1],
                target: columns[2],
                profile: columns[3],
                capability: columns[4],
                availability: columns[5],
                evidence_stage: columns[6],
                fixture: columns[7],
                evidence: columns[8],
                reason: columns[9],
            })
        })
        .collect()
}

pub fn validate_rows(rows: &[ParseRouteRow<'_>]) -> Result<(), String> {
    let canonical = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let interpreter =
        std::fs::read_to_string(repository_root.join("compiler/interpreter/src/operations/mod.rs"))
            .map_err(|error| format!("MIR dispatchを読めません: {error}"))?;
    let registered = interpreter
        .split_once("fn is_registered_std_operation")
        .and_then(|(_, tail)| tail.split_once("\n}").map(|(body, _)| body))
        .ok_or_else(|| "MIR supported operation集合を抽出できません".to_string())?;
    let mut keys = BTreeSet::new();
    let mut engines = BTreeMap::<&str, BTreeSet<&str>>::new();

    for row in rows {
        let key = (
            row.operation,
            row.engine,
            row.target,
            row.profile,
            row.evidence_stage,
        );
        if !keys.insert(key) {
            return Err(format!("parse route matrix重複: {key:?}"));
        }
        if !canonical.contains(row.operation) {
            return Err(format!(
                "canonical manifestにないparse route: {}",
                row.operation
            ));
        }
        if !matches!(
            row.engine,
            "frontend" | "mir" | "runtime" | "fixed" | "aot" | "llvm_jit"
        ) || !matches!(
            row.target,
            "portable" | "host" | "native" | "wasm32-unknown-unknown"
        ) || row.profile != "dev-release"
            || !matches!(row.capability, "none" | "memory" | "stream-feeder")
            || !matches!(
                row.availability,
                "supported"
                    | "unsupported"
                    | "unavailable"
                    | "integration-blocked"
                    | "close-candidate"
                    | "deferred"
            )
            || !matches!(
                row.evidence_stage,
                "typecheck"
                    | "preflight"
                    | "runtime-unit"
                    | "fixed-pipeline"
                    | "public-e2e"
                    | "backend-attempt"
                    | "engine-inspect"
            )
        {
            return Err(format!("parse route分類不正: {key:?}"));
        }
        if row.reason.trim().is_empty() {
            return Err(format!("parse route判断理由が空です: {key:?}"));
        }
        for locator in [row.fixture, row.evidence] {
            let path = locator.split("::").next().expect("splitは先頭要素を返す");
            if !repository_root.join(path).is_file() {
                return Err(format!(
                    "parse route証拠が存在しません: {} ({locator})",
                    row.operation
                ));
            }
        }
        if row.engine == "mir" && row.evidence_stage == "preflight" {
            let in_dispatch = registered.contains(&format!("\"{}\"", row.operation));
            match row.availability {
                "supported" if !in_dispatch => {
                    return Err(format!(
                        "MIR supported集合にないparse route: {}",
                        row.operation
                    ));
                }
                "unsupported" if in_dispatch => {
                    return Err(format!(
                        "MIR supported集合とmatrixが矛盾: {}",
                        row.operation
                    ));
                }
                _ => {}
            }
        }
        engines.entry(row.operation).or_default().insert(row.engine);
    }

    for (operation, route_engines) in engines {
        if !route_engines.contains("frontend") || !route_engines.contains("mir") {
            return Err(format!("frontend/MIR監査が片側だけです: {operation}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rppeth_parse_matrix_preserves_canonical_routes_and_evidence_stages() {
        let rows = rows().expect("matrix parse");
        validate_rows(&rows).expect("matrix valid");
        assert_eq!(rows.len(), 68);
    }
}
