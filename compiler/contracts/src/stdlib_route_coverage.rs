//! Public route coverage projection for standard APIs.
//!
//! Tracks canonical registration, frontend types, engine implementation, and runtime
//! ownership together. Current public coverage requires evidence across all layers.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

use crate::stdlib_api::{manifest, StdApiCategory};

pub const STDLIB_ROUTE_COVERAGE_SCHEMA_VERSION: &str = "reml.stdlib-route-coverage/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RouteAvailability {
    Supported,
    Unsupported,
    NotAudited,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibRouteCoverageEntry {
    pub source_path: String,
    pub frontend: RouteAvailability,
    pub mir: RouteAvailability,
    pub runtime: RouteAvailability,
    pub llvm: RouteAvailability,
    pub runtime_symbol: String,
    pub fixture: String,
    pub frontend_evidence: String,
    pub mir_evidence: String,
    pub runtime_evidence: String,
    pub llvm_evidence: String,
    pub owner: String,
    pub reopen_condition: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibRouteCoverage {
    pub schema_version: String,
    pub source: String,
    pub entries: Vec<StdlibRouteCoverageEntry>,
}

pub fn coverage() -> StdlibRouteCoverage {
    serde_json::from_str(include_str!("../data/stdlib_route_coverage.json"))
        .expect("checked-in stdlib route coverageはJSONとして妥当")
}

pub fn validate_coverage(coverage: &StdlibRouteCoverage) -> Result<(), String> {
    if coverage.schema_version != STDLIB_ROUTE_COVERAGE_SCHEMA_VERSION {
        return Err(format!(
            "未対応route coverage schema: {}",
            coverage.schema_version
        ));
    }
    if coverage.source.trim().is_empty() {
        return Err("route coverage sourceが空です".into());
    }

    let canonical_values = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let mut paths = BTreeSet::new();
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for entry in &coverage.entries {
        if !paths.insert(entry.source_path.as_str()) {
            return Err(format!("route coverage path重複: {}", entry.source_path));
        }
        if !canonical_values.contains(&entry.source_path) {
            return Err(format!(
                "canonical manifestにないroute: {}",
                entry.source_path
            ));
        }
        if entry.frontend == RouteAvailability::NotAudited {
            return Err(format!(
                "selected routeのfrontendは監査必須: {}",
                entry.source_path
            ));
        }
        if [entry.mir, entry.runtime, entry.llvm].contains(&RouteAvailability::NotAudited) {
            return Err(format!(
                "selected routeの全layerはG2で監査済みである必要があります: {}",
                entry.source_path
            ));
        }
        if entry.runtime == RouteAvailability::Supported && entry.runtime_symbol.trim().is_empty() {
            return Err(format!(
                "runtime supported routeにsymbolがない: {}",
                entry.source_path
            ));
        }
        if entry.fixture.trim().is_empty()
            || entry.frontend_evidence.trim().is_empty()
            || entry.mir_evidence.trim().is_empty()
            || entry.runtime_evidence.trim().is_empty()
            || entry.llvm_evidence.trim().is_empty()
            || entry.owner.trim().is_empty()
            || entry.reopen_condition.trim().is_empty()
        {
            return Err(format!("route metadata不備: {}", entry.source_path));
        }
        for locator in [
            entry.fixture.as_str(),
            entry.frontend_evidence.as_str(),
            entry.mir_evidence.as_str(),
            entry.runtime_evidence.as_str(),
            entry.llvm_evidence.as_str(),
        ] {
            let relative_path = locator
                .split("::")
                .next()
                .expect("splitは必ず先頭要素を返す");
            if !repository_root.join(relative_path).is_file() {
                return Err(format!(
                    "route evidence locatorのファイルがない: {} ({})",
                    entry.source_path, locator
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_route_coverage_is_canonical_and_has_owners() {
        let coverage = coverage();
        validate_coverage(&coverage).expect("stdlib route coverage valid");
        assert_eq!(coverage.entries.len(), 12);
    }
}
