//! Cross-layer baseline inventory of standard library implementation.
//!
//! This inventory joins the canonical manifest with each layer's current state
//! by path and ID to detect changes across the contract-first migration.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::stdlib_api::{manifest, StdApiCategory};

pub const STDLIB_IMPLEMENTATION_INVENTORY_SCHEMA_VERSION: &str =
    "reml.stdlib-implementation-inventory/2";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InventoryCategory {
    Value,
    Type,
    Constructor,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationStatus {
    Observed,
    MissingExpected,
    NotAudited,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendRouteObservation {
    DirectNative,
    CustomLlvm,
    DirectNativeAndCustomLlvm,
    FrontendOnlyCandidate,
    UnsupportedCandidate,
    Unclassified,
    NotApplicable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerObservation {
    pub status: ObservationStatus,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendObservation {
    pub route: BackendRouteObservation,
    pub direct_symbol: Option<String>,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeObservation {
    pub candidate_symbols: Vec<String>,
    pub rust: LayerObservation,
    pub native_c: LayerObservation,
    pub native_header: LayerObservation,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImplementationInventoryEntry {
    pub category: InventoryCategory,
    pub source_path: String,
    pub std_api_id: Option<u64>,
    pub owner_namespace: String,
    pub runtime_owner: String,
    pub frontend: LayerObservation,
    pub backend: BackendObservation,
    pub runtime: RuntimeObservation,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImplementationInventoryFinding {
    pub finding_id: String,
    pub source_path: String,
    pub kind: String,
    pub summary: String,
    pub owner: String,
    pub reopen_condition: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImplementationInventoryCounts {
    pub values: usize,
    pub types: usize,
    pub constructors: usize,
    pub total: usize,
    pub frontend_observed: usize,
    pub backend_direct_native: usize,
    pub backend_custom_llvm: usize,
    pub backend_unclassified: usize,
    pub backend_unmatched_route_ids: usize,
    pub runtime_rust_observed: usize,
    pub runtime_native_c_observed: usize,
    pub runtime_native_header_observed: usize,
    pub findings: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibImplementationInventory {
    pub schema_version: String,
    pub source: Vec<String>,
    pub generated_by: String,
    pub counts: ImplementationInventoryCounts,
    pub entries: Vec<ImplementationInventoryEntry>,
    pub unmatched_backend_route_ids: Vec<u64>,
    pub findings: Vec<ImplementationInventoryFinding>,
}

pub fn inventory() -> StdlibImplementationInventory {
    serde_json::from_str(include_str!("../data/stdlib_implementation_inventory.json"))
        .expect("checked-in stdlib implementation inventoryはschemaに適合する")
}

pub fn validate_inventory(inventory: &StdlibImplementationInventory) -> Result<(), String> {
    validate_inventory_against_manifest(inventory, &manifest())
}

pub fn validate_inventory_against_manifest(
    inventory: &StdlibImplementationInventory,
    canonical: &crate::stdlib_api::StdApiManifest,
) -> Result<(), String> {
    if inventory.schema_version != STDLIB_IMPLEMENTATION_INVENTORY_SCHEMA_VERSION {
        return Err(format!(
            "未対応implementation inventory schema: {}",
            inventory.schema_version
        ));
    }
    if inventory.source.is_empty()
        || inventory
            .source
            .iter()
            .any(|source| source.trim().is_empty())
    {
        return Err("inventory sourceが空です".into());
    }
    if inventory.generated_by.trim().is_empty() {
        return Err("inventory generatorが空です".into());
    }

    if inventory.counts.values != canonical.counts.values
        || inventory.counts.types != canonical.counts.types
        || inventory.counts.constructors != canonical.counts.constructors
        || inventory.counts.total != canonical.counts.total
        || inventory.entries.len() != canonical.counts.total
    {
        return Err("inventory countがcanonical manifestと一致しません".into());
    }

    let canonical_entries = canonical
        .entries
        .iter()
        .map(|entry| {
            let id = entry.id().map(|id| id.0);
            let category = match entry.category {
                StdApiCategory::Value => InventoryCategory::Value,
                StdApiCategory::Type => InventoryCategory::Type,
                StdApiCategory::Constructor => InventoryCategory::Constructor,
            };
            ((category, entry.source_path.clone()), id)
        })
        .collect::<BTreeMap<_, _>>();

    let mut keys = BTreeSet::new();
    let mut frontend_observed = 0;
    let mut backend_direct_native = 0;
    let mut backend_custom_llvm = 0;
    let mut backend_unclassified = 0;
    let mut runtime_rust_observed = 0;
    let mut runtime_native_c_observed = 0;
    let mut runtime_native_header_observed = 0;
    for entry in &inventory.entries {
        let key = (entry.category, entry.source_path.clone());
        if !keys.insert(key.clone()) {
            return Err(format!("inventory entry重複: {}", entry.source_path));
        }
        let Some(expected_id) = canonical_entries.get(&key) else {
            return Err(format!(
                "canonical manifestにないentry: {}",
                entry.source_path
            ));
        };
        if &entry.std_api_id != expected_id {
            return Err(format!("StdApiId不一致: {}", entry.source_path));
        }
        if entry.owner_namespace.trim().is_empty() || entry.runtime_owner.trim().is_empty() {
            return Err(format!("owner不備: {}", entry.source_path));
        }
        if entry.frontend.status == ObservationStatus::Observed {
            frontend_observed += 1;
        }
        if matches!(
            entry.backend.route,
            BackendRouteObservation::DirectNative
                | BackendRouteObservation::DirectNativeAndCustomLlvm
        ) {
            backend_direct_native += 1;
            if entry
                .backend
                .direct_symbol
                .as_deref()
                .is_none_or(str::is_empty)
            {
                return Err(format!(
                    "direct native routeにsymbolがない: {}",
                    entry.source_path
                ));
            }
        }
        if matches!(
            entry.backend.route,
            BackendRouteObservation::CustomLlvm
                | BackendRouteObservation::DirectNativeAndCustomLlvm
        ) {
            backend_custom_llvm += 1;
        }
        if entry.backend.route == BackendRouteObservation::Unclassified {
            backend_unclassified += 1;
        }
        if entry.runtime.rust.status == ObservationStatus::Observed {
            runtime_rust_observed += 1;
        }
        if entry.runtime.native_c.status == ObservationStatus::Observed {
            runtime_native_c_observed += 1;
        }
        if entry.runtime.native_header.status == ObservationStatus::Observed {
            runtime_native_header_observed += 1;
        }
        for observation in [
            &entry.runtime.rust,
            &entry.runtime.native_c,
            &entry.runtime.native_header,
        ] {
            if observation.status == ObservationStatus::Observed && observation.evidence.is_empty()
            {
                return Err(format!(
                    "observedなのにevidenceがない: {}",
                    entry.source_path
                ));
            }
            if observation.status == ObservationStatus::NotAudited
                && !observation.evidence.is_empty()
            {
                return Err(format!(
                    "not_auditedにevidenceがある: {}",
                    entry.source_path
                ));
            }
        }
    }

    let observed_counts = (
        frontend_observed,
        backend_direct_native,
        backend_custom_llvm,
        backend_unclassified,
        inventory.unmatched_backend_route_ids.len(),
        runtime_rust_observed,
        runtime_native_c_observed,
        runtime_native_header_observed,
        inventory.findings.len(),
    );
    let declared_counts = (
        inventory.counts.frontend_observed,
        inventory.counts.backend_direct_native,
        inventory.counts.backend_custom_llvm,
        inventory.counts.backend_unclassified,
        inventory.counts.backend_unmatched_route_ids,
        inventory.counts.runtime_rust_observed,
        inventory.counts.runtime_native_c_observed,
        inventory.counts.runtime_native_header_observed,
        inventory.counts.findings,
    );
    if observed_counts != declared_counts {
        return Err("inventory observation countがentriesと一致しません".into());
    }
    if inventory
        .unmatched_backend_route_ids
        .windows(2)
        .any(|pair| pair[0] >= pair[1])
    {
        return Err("unmatched backend route IDは一意な昇順である必要があります".into());
    }

    let mut finding_ids = BTreeSet::new();
    let value_paths = inventory
        .entries
        .iter()
        .filter(|entry| entry.category == InventoryCategory::Value)
        .map(|entry| entry.source_path.as_str())
        .collect::<BTreeSet<_>>();
    for finding in &inventory.findings {
        if !finding_ids.insert(finding.finding_id.as_str())
            || !value_paths.contains(finding.source_path.as_str())
            || finding.kind.trim().is_empty()
            || finding.summary.trim().is_empty()
            || finding.owner.trim().is_empty()
            || finding.reopen_condition.trim().is_empty()
        {
            return Err(format!("finding metadata不備: {}", finding.finding_id));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_checked_in_inventory_entry_joins_the_canonical_manifest() {
        let inventory = inventory();
        validate_inventory(&inventory).expect("implementation inventory valid");
        let expected = manifest().counts.total;
        assert_eq!(inventory.entries.len(), expected);
        assert_eq!(inventory.counts.frontend_observed, expected);
    }

    #[test]
    fn known_route_differences_are_resolved_for_migrated_pilots() {
        let inventory = inventory();
        let paths = inventory
            .findings
            .iter()
            .map(|finding| finding.source_path.as_str())
            .collect::<BTreeSet<_>>();
        assert!(!paths.contains("std.collections.iter.collect_list"));
        for member in ["borrow", "borrow_mut", "clone_ref", "get", "new_ref", "set"] {
            assert!(!paths.contains(format!("std.collections.ref.{member}").as_str()));
        }
    }
}
