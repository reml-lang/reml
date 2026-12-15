//! Matrix of public async and concurrency routes selected in RACPEH.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use reml_contracts::stdlib_api::{manifest, StdApiCategory};

const MATRIX: &str = include_str!("../data/async/engine-route-matrix.csv");

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AsyncRouteRow<'a> {
    pub operation: &'a str,
    pub engine: &'a str,
    pub target: &'a str,
    pub profile: &'a str,
    pub capability: &'a str,
    pub availability: &'a str,
    pub fixture: &'a str,
    pub evidence: &'a str,
    pub reason: &'a str,
}

pub fn rows() -> Result<Vec<AsyncRouteRow<'static>>, String> {
    MATRIX
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let columns = line.split(',').collect::<Vec<_>>();
            if columns.len() != 9 {
                return Err(format!("async route matrix列数不正: {line}"));
            }
            Ok(AsyncRouteRow {
                operation: columns[0],
                engine: columns[1],
                target: columns[2],
                profile: columns[3],
                capability: columns[4],
                availability: columns[5],
                fixture: columns[6],
                evidence: columns[7],
                reason: columns[8],
            })
        })
        .collect()
}

pub fn validate_rows(rows: &[AsyncRouteRow<'_>]) -> Result<(), String> {
    let canonical = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let interpreter = std::fs::read_to_string(
        repository_root.join("compiler/interpreter/src/eval/named_operations/mod.rs"),
    )
    .map_err(|error| format!("MIR dispatchを読めません: {error}"))?;
    let mut keys = BTreeSet::new();
    let mut engines = BTreeMap::<&str, BTreeSet<&str>>::new();

    for row in rows {
        let key = (row.operation, row.engine, row.target, row.profile);
        if !keys.insert(key) {
            return Err(format!("async route matrix重複: {key:?}"));
        }
        if !canonical.contains(row.operation) {
            return Err(format!(
                "canonical manifestにない非同期route: {}",
                row.operation
            ));
        }
        if !matches!(row.engine, "mir" | "native")
            || !matches!(row.target, "portable" | "host")
            || row.profile != "dev-release"
            || !matches!(row.capability, "none" | "time" | "threads" | "memory")
            || !matches!(
                row.availability,
                "supported" | "narrow" | "fail-closed" | "unsupported" | "deferred"
            )
        {
            return Err(format!("async route分類不正: {key:?}"));
        }
        if row.reason.trim().is_empty() {
            return Err(format!("async route判断理由が空です: {key:?}"));
        }
        for locator in [row.fixture, row.evidence] {
            let path = locator.split("::").next().expect("splitは先頭要素を返す");
            if !repository_root.join(path).is_file() {
                return Err(format!(
                    "async route証拠が存在しません: {} ({locator})",
                    row.operation
                ));
            }
        }
        if row.engine == "mir" {
            if row.availability != "supported" || row.target != "portable" {
                return Err(format!(
                    "選定MIR routeはportable supported必須: {}",
                    row.operation
                ));
            }
            if !interpreter.contains(&format!("\"{}\"", row.operation)) {
                return Err(format!("MIR dispatch集合にないroute: {}", row.operation));
            }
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
    fn racpeh_async_matrix_defines_engine_boundaries_for_all_selected_routes() {
        let rows = rows().expect("matrix parse");
        validate_rows(&rows).expect("matrix valid");
        assert_eq!(rows.len(), 46);
    }
}
