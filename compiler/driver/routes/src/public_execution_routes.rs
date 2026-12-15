//! Checked projection of the V09 public execution routes selected in RFCPEH.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

use reml_contracts::stdlib_api::{manifest, StdApiCategory};

pub const PUBLIC_ROUTE_SCHEMA_VERSION: &str = "reml.rfcpeh-public-execution-routes/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PublicRouteAvailability {
    Supported,
    Unsupported,
    NotAudited,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicRouteEntry {
    pub source_path: String,
    pub capability: String,
    pub fixture: String,
    pub runtime_owner: String,
    pub mir: PublicRouteAvailability,
    pub llvm: PublicRouteAvailability,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicRoutes {
    pub schema_version: String,
    pub source: String,
    pub entries: Vec<PublicRouteEntry>,
}

pub fn routes() -> PublicRoutes {
    serde_json::from_str(include_str!("../data/public_execution_routes.json"))
        .expect("RFCPEH route projectionはJSONとして妥当")
}

pub fn validate_routes(routes: &PublicRoutes) -> Result<(), String> {
    if routes.schema_version != PUBLIC_ROUTE_SCHEMA_VERSION || routes.source.trim().is_empty() {
        return Err("RFCPEH route headerが不正です".into());
    }
    let canonical = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category == StdApiCategory::Value)
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut selected = BTreeSet::new();
    for entry in &routes.entries {
        if !selected.insert(entry.source_path.as_str()) {
            return Err(format!("RFCPEH route重複: {}", entry.source_path));
        }
        if !canonical.contains(&entry.source_path) {
            return Err(format!(
                "canonical manifestにないroute: {}",
                entry.source_path
            ));
        }
        if entry.mir != PublicRouteAvailability::Supported {
            return Err(format!(
                "選定routeがMIR supportedでない: {}",
                entry.source_path
            ));
        }
        if !matches!(
            entry.capability.as_str(),
            "pure" | "filesystem" | "environment" | "time"
        ) {
            return Err(format!("未知のcapability分類: {}", entry.capability));
        }
        if !repository_root.join(&entry.fixture).is_file()
            || !repository_root.join(&entry.runtime_owner).is_file()
        {
            return Err(format!("route evidenceが存在しない: {}", entry.source_path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfcpeh_selected_routes_are_canonical_and_have_evidence() {
        let routes = routes();
        validate_routes(&routes).expect("RFCPEH routes valid");
        assert_eq!(routes.entries.len(), 31);
    }
}
