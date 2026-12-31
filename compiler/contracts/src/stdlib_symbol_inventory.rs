//! Independent inventory contract for source symbols related to the standard library.
//!
//! Starts from all source exports and prototypes and classifies them as contract
//! providers, legacy providers, standard library candidates, runtime primitives,
//! or explicitly out of scope, including symbols with no listed API candidate.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const STDLIB_SYMBOL_INVENTORY_SCHEMA_VERSION: &str = "reml.stdlib-symbol-inventory/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceSymbolKind {
    RustExport,
    NativeDefinition,
    NativePrototype,
    HeaderPrototype,
    FunctionLikeMacro,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderStrength {
    Strong,
    Weak,
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolScopeClassification {
    ContractProvider,
    LegacyStdlibProvider,
    LegacyStdlibCandidate,
    RuntimePrimitive,
    OutOfStdlibScope,
    UnclassifiedStdlibCandidate,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSymbolEntry {
    pub raw_symbol: String,
    pub kind: SourceSymbolKind,
    pub strength: ProviderStrength,
    pub source_path: String,
    pub line: usize,
    pub cfg_conditions: Vec<String>,
    pub classification: SymbolScopeClassification,
    pub classification_reason: String,
    pub canonical_paths: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSymbolCounts {
    pub total: usize,
    pub rust_exports: usize,
    pub native_definitions: usize,
    pub native_prototypes: usize,
    pub header_prototypes: usize,
    pub function_like_macros: usize,
    pub contract_providers: usize,
    pub legacy_stdlib_providers: usize,
    pub legacy_stdlib_candidates: usize,
    pub runtime_primitives: usize,
    pub out_of_stdlib_scope: usize,
    pub unclassified_stdlib_candidates: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibSourceSymbolInventory {
    pub schema_version: String,
    pub source_roots: Vec<String>,
    pub generated_by: String,
    pub counts: SourceSymbolCounts,
    pub entries: Vec<SourceSymbolEntry>,
}

pub fn source_symbol_inventory() -> StdlibSourceSymbolInventory {
    serde_json::from_str(include_str!("../data/stdlib_source_symbol_inventory.json"))
        .expect("checked-in stdlib source symbol inventoryはschemaに適合する")
}

pub fn counts_for(entries: &[SourceSymbolEntry]) -> SourceSymbolCounts {
    SourceSymbolCounts {
        total: entries.len(),
        rust_exports: count_kind(entries, SourceSymbolKind::RustExport),
        native_definitions: count_kind(entries, SourceSymbolKind::NativeDefinition),
        native_prototypes: count_kind(entries, SourceSymbolKind::NativePrototype),
        header_prototypes: count_kind(entries, SourceSymbolKind::HeaderPrototype),
        function_like_macros: count_kind(entries, SourceSymbolKind::FunctionLikeMacro),
        contract_providers: count_class(entries, SymbolScopeClassification::ContractProvider),
        legacy_stdlib_providers: count_class(
            entries,
            SymbolScopeClassification::LegacyStdlibProvider,
        ),
        legacy_stdlib_candidates: count_class(
            entries,
            SymbolScopeClassification::LegacyStdlibCandidate,
        ),
        runtime_primitives: count_class(entries, SymbolScopeClassification::RuntimePrimitive),
        out_of_stdlib_scope: count_class(entries, SymbolScopeClassification::OutOfStdlibScope),
        unclassified_stdlib_candidates: count_class(
            entries,
            SymbolScopeClassification::UnclassifiedStdlibCandidate,
        ),
    }
}

pub fn validate_source_symbol_inventory(
    inventory: &StdlibSourceSymbolInventory,
) -> Result<(), String> {
    if inventory.schema_version != STDLIB_SYMBOL_INVENTORY_SCHEMA_VERSION {
        return Err(format!(
            "未対応source symbol inventory schema: {}",
            inventory.schema_version
        ));
    }
    if inventory.source_roots.is_empty()
        || inventory
            .source_roots
            .iter()
            .any(|root| root.trim().is_empty())
        || inventory.generated_by.trim().is_empty()
    {
        return Err("source symbol inventoryのprovenanceが不完全です".into());
    }
    if inventory.counts != counts_for(&inventory.entries) {
        return Err("source symbol inventory countがentriesと一致しません".into());
    }
    if inventory.counts.unclassified_stdlib_candidates != 0 {
        return Err("stdlib scope候補にunclassified symbolがあります".into());
    }
    let mut keys = BTreeSet::new();
    for entry in &inventory.entries {
        let key = (
            entry.source_path.as_str(),
            entry.line,
            entry.kind,
            entry.raw_symbol.as_str(),
        );
        if !keys.insert(key) {
            return Err(format!(
                "source symbol entry重複: {}:{}:{}",
                entry.source_path, entry.line, entry.raw_symbol
            ));
        }
        if entry.raw_symbol.trim().is_empty()
            || entry.source_path.trim().is_empty()
            || entry.line == 0
            || entry.classification_reason.trim().is_empty()
            || entry
                .cfg_conditions
                .iter()
                .any(|condition| condition.trim().is_empty())
            || entry
                .canonical_paths
                .iter()
                .any(|path| !crate::stdlib_api::is_library_path(path))
        {
            return Err(format!(
                "source symbol metadata不備: {}:{}",
                entry.source_path, entry.line
            ));
        }
        let joined = matches!(
            entry.classification,
            SymbolScopeClassification::ContractProvider
                | SymbolScopeClassification::LegacyStdlibProvider
        );
        if joined == entry.canonical_paths.is_empty() {
            return Err(format!(
                "provider classificationとcanonical joinが不整合: {}:{}",
                entry.source_path, entry.raw_symbol
            ));
        }
    }
    Ok(())
}

fn count_kind(entries: &[SourceSymbolEntry], kind: SourceSymbolKind) -> usize {
    entries.iter().filter(|entry| entry.kind == kind).count()
}

fn count_class(entries: &[SourceSymbolEntry], class: SymbolScopeClassification) -> usize {
    entries
        .iter()
        .filter(|entry| entry.classification == class)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_classification_requires_a_canonical_join() {
        let entry = SourceSymbolEntry {
            raw_symbol: "reml_std_example".into(),
            kind: SourceSymbolKind::RustExport,
            strength: ProviderStrength::Strong,
            source_path: "runtime/src/example.rs".into(),
            line: 1,
            cfg_conditions: Vec::new(),
            classification: SymbolScopeClassification::ContractProvider,
            classification_reason: "fixture".into(),
            canonical_paths: Vec::new(),
        };
        let inventory = StdlibSourceSymbolInventory {
            schema_version: STDLIB_SYMBOL_INVENTORY_SCHEMA_VERSION.into(),
            source_roots: vec!["runtime/src".into()],
            generated_by: "fixture".into(),
            counts: counts_for(std::slice::from_ref(&entry)),
            entries: vec![entry],
        };
        assert!(validate_source_symbol_inventory(&inventory).is_err());
    }

    #[test]
    fn checked_in_source_symbol_inventory_covers_current_v3_providers() {
        let inventory = source_symbol_inventory();
        validate_source_symbol_inventory(&inventory).expect("source symbol inventory valid");
        assert!(inventory.counts.total > 1_000);
        assert_eq!(inventory.counts.unclassified_stdlib_candidates, 0);
        let contract_paths = inventory
            .entries
            .iter()
            .filter(|entry| entry.classification == SymbolScopeClassification::ContractProvider)
            .flat_map(|entry| entry.canonical_paths.iter())
            .collect::<BTreeSet<_>>();
        let authored_paths = crate::stdlib::v3::authored_contract()
            .surfaces
            .into_iter()
            .map(|surface| surface.canonical_path)
            .collect::<BTreeSet<_>>();
        assert!(contract_paths.len() > 700);
        assert!(contract_paths
            .iter()
            .all(|path| authored_paths.contains(path.as_str())));
    }

    #[test]
    fn rejects_unclassified_stdlib_candidates() {
        let entry = SourceSymbolEntry {
            raw_symbol: "reml_std_unclassified".into(),
            kind: SourceSymbolKind::NativeDefinition,
            strength: ProviderStrength::Strong,
            source_path: "runtime/native/src/std_unclassified.c".into(),
            line: 1,
            cfg_conditions: Vec::new(),
            classification: SymbolScopeClassification::UnclassifiedStdlibCandidate,
            classification_reason: "fixture".into(),
            canonical_paths: Vec::new(),
        };
        let inventory = StdlibSourceSymbolInventory {
            schema_version: STDLIB_SYMBOL_INVENTORY_SCHEMA_VERSION.into(),
            source_roots: vec!["runtime/native/src".into()],
            generated_by: "fixture".into(),
            counts: counts_for(std::slice::from_ref(&entry)),
            entries: vec![entry],
        };
        assert!(validate_source_symbol_inventory(&inventory).is_err());
    }
}
