//! Migration tracking projection for SIC2 standard library consolidation.
//!
//! Generated from the canonical manifest and staged migration contracts, these
//! ledgers let tooling check progress by layer, scope changes, and ownership of
//! types and constructors. Authoring stays in the inputs.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    stdlib::v3::{authored_contract, ExecutionRouteV3},
    stdlib::StdlibCategory,
    stdlib_api::{manifest, StdApiCategory, StdApiManifestCounts},
};

pub const MIGRATION_LEDGER_SCHEMA_VERSION: &str = "reml.stdlib-migration-ledger/1";
pub const SCOPE_DELTA_SCHEMA_VERSION: &str = "reml.stdlib-scope-delta/1";
pub const TYPE_ASSIGNMENT_SCHEMA_VERSION: &str = "reml.stdlib-type-assignment/1";
pub const PARSE_MIGRATION_UNITS_SCHEMA_VERSION: &str = "reml.stdlib-parse-migration-units/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationState {
    Legacy,
    Characterized,
    Authored,
    ShadowCompared,
    ConsumerSwitched,
    OldWriterRetired,
    Closed,
    NotApplicable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaneStates {
    pub catalog: MigrationState,
    pub frontend: MigrationState,
    pub execution: MigrationState,
    pub backend: MigrationState,
    pub abi: MigrationState,
    pub availability: MigrationState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationLedgerEntry {
    pub category: StdApiCategory,
    pub surface_key: String,
    pub family: Option<String>,
    pub subfamily: Option<String>,
    pub baseline_presence: bool,
    pub current_presence: bool,
    pub states: PlaneStates,
    pub old_owners: Vec<String>,
    pub findings: Vec<String>,
    pub gate: String,
    pub evidence_package: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationLedgerCounts {
    pub entries: usize,
    pub values: usize,
    pub types: usize,
    pub constructors: usize,
    pub authored_catalog: usize,
    pub legacy_catalog: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationLedger {
    pub schema_version: String,
    pub source: Vec<String>,
    pub generated_by: String,
    pub counts: MigrationLedgerCounts,
    pub entries: Vec<MigrationLedgerEntry>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeDeltaRecord {
    pub delta_id: String,
    pub judgment_owner: String,
    pub before_key: Option<String>,
    pub after_key: Option<String>,
    pub affected_gate: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeDeltaProjection {
    pub schema_version: String,
    pub source: String,
    pub generated_by: String,
    pub baseline: StdApiManifestCounts,
    pub current: StdApiManifestCounts,
    pub deltas: Vec<ScopeDeltaRecord>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeAssignmentState {
    Assigned,
    CrossFamilyShared,
    LanguagePrelude,
    NeedsJudgment,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeAssignmentEntry {
    pub category: StdApiCategory,
    pub surface_key: String,
    pub current_frontend_owner: String,
    pub current_runtime_owner: String,
    pub candidate_family: Option<String>,
    pub candidate_subfamily: Option<String>,
    pub state: TypeAssignmentState,
    pub owner: String,
    pub resolution_gate: String,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeAssignmentCounts {
    pub total: usize,
    pub types: usize,
    pub constructors: usize,
    pub needs_judgment: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeAssignmentQueue {
    pub schema_version: String,
    pub source: Vec<String>,
    pub generated_by: String,
    pub counts: TypeAssignmentCounts,
    pub entries: Vec<TypeAssignmentEntry>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParseMigrationUnitEntry {
    pub canonical_path: String,
    pub unit: String,
    pub owner: String,
    pub resolution_gate: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParseMigrationUnits {
    pub schema_version: String,
    pub source: String,
    pub generated_by: String,
    pub family: String,
    pub total: usize,
    pub maximum_unit_size: usize,
    pub counts_by_unit: BTreeMap<String, usize>,
    pub entries: Vec<ParseMigrationUnitEntry>,
}

pub fn build_migration_ledger() -> MigrationLedger {
    let authored_contract = authored_contract();
    let authored_metadata = authored_contract
        .surfaces
        .iter()
        .flat_map(|surface| {
            let metadata = (surface.catalog_family.clone(), surface.subfamily.clone());
            std::iter::once((
                (surface.category, surface.canonical_path.clone()),
                metadata.clone(),
            ))
            .chain(
                surface
                    .aliases
                    .iter()
                    .map(move |alias| ((surface.category, alias.path.clone()), metadata.clone())),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let authored_execution = authored_contract
        .execution
        .iter()
        .map(|execution| (execution.surface_key.clone(), execution.route.clone()))
        .collect::<BTreeMap<_, _>>();
    let authored_alias_targets = authored_contract
        .surfaces
        .iter()
        .flat_map(|surface| {
            surface.aliases.iter().map(move |alias| {
                (
                    crate::stdlib::v3::SurfaceKey::from_category_path(
                        surface.category,
                        &alias.path,
                    ),
                    surface.key.clone(),
                )
            })
        })
        .collect::<BTreeMap<_, _>>();
    let authored = authored_contract
        .surfaces
        .iter()
        .flat_map(|surface| {
            std::iter::once((surface.category, surface.canonical_path.clone())).chain(
                surface
                    .aliases
                    .iter()
                    .map(|alias| (surface.category, alias.path.clone())),
            )
        })
        .collect::<BTreeSet<_>>();
    let canonical = manifest();
    let mut entries = canonical
        .entries
        .into_iter()
        .map(|entry| {
            let contract_category = match entry.category {
                StdApiCategory::Value => StdlibCategory::Value,
                StdApiCategory::Type => StdlibCategory::Type,
                StdApiCategory::Constructor => StdlibCategory::Constructor,
            };
            let surface_key = entry.identity_path().to_owned();
            let authored_key = (contract_category, surface_key.clone());
            let authored_entry = authored.contains(&authored_key);
            let closed_math_entry = authored_entry && entry.source_path.starts_with("std.math.");
            let family = authored_metadata
                .get(&authored_key)
                .map(|(family, _)| family.clone())
                .or_else(|| value_family(entry.category, &entry.source_path));
            let subfamily = authored_metadata
                .get(&authored_key)
                .and_then(|(_, subfamily)| subfamily.clone())
                .or_else(|| value_subfamily(entry.category, &entry.source_path));
            let route_key = crate::stdlib::v3::SurfaceKey::from_category_path(
                StdlibCategory::Value,
                &surface_key,
            );
            let authored_route = authored_execution.get(&route_key).or_else(|| {
                authored_alias_targets
                    .get(&route_key)
                    .and_then(|canonical| authored_execution.get(canonical))
            });
            let closed_io_entry = family.as_deref() == Some("io");
            let closed_path_entry = family.as_deref() == Some("path");
            let closed_time_entry = family.as_deref() == Some("time");
            let closed_db_entry = family.as_deref() == Some("db");
            let closed_collections_cell_entry = authored_entry
                && family.as_deref() == Some("collections")
                && subfamily.as_deref() == Some("cell");
            let closed_collections_list_entry = authored_entry
                && family.as_deref() == Some("collections")
                && subfamily
                    .as_deref()
                    .is_some_and(|subfamily| subfamily.starts_with("list_"));
            let closed_collections_iter_entry = authored_entry
                && family.as_deref() == Some("collections")
                && subfamily
                    .as_deref()
                    .is_some_and(|subfamily| subfamily == "iter" || subfamily.starts_with("iter_"));
            let closed_collections_container_entry = authored_entry
                && family.as_deref() == Some("collections")
                && subfamily.as_deref().is_some_and(|subfamily| {
                    ["map_", "set_", "vec_", "table_"]
                        .iter()
                        .any(|prefix| subfamily.starts_with(prefix))
                });
            let closed_collections_ref_box_entry = authored_entry
                && family.as_deref() == Some("collections")
                && matches!(subfamily.as_deref(), Some("ref" | "ref_box"));
            let closed_family_entry = closed_io_entry
                || closed_path_entry
                || closed_time_entry
                || closed_db_entry
                || closed_collections_cell_entry
                || closed_collections_list_entry
                || closed_collections_iter_entry
                || closed_collections_container_entry
                || closed_collections_ref_box_entry;
            let states = if authored_entry && entry.category != StdApiCategory::Value {
                PlaneStates {
                    catalog: MigrationState::Closed,
                    frontend: MigrationState::Closed,
                    execution: MigrationState::NotApplicable,
                    backend: MigrationState::NotApplicable,
                    abi: MigrationState::NotApplicable,
                    availability: MigrationState::NotApplicable,
                }
            } else if authored_entry {
                match authored_route {
                    Some(ExecutionRouteV3::DirectNative { .. })
                    | Some(ExecutionRouteV3::RuntimeOperation { .. }) => PlaneStates {
                        catalog: MigrationState::Closed,
                        frontend: MigrationState::Closed,
                        execution: MigrationState::Closed,
                        backend: MigrationState::Closed,
                        abi: MigrationState::Closed,
                        availability: MigrationState::Closed,
                    },
                    Some(ExecutionRouteV3::CustomLlvm { abi_keys, .. }) => PlaneStates {
                        catalog: MigrationState::Closed,
                        frontend: MigrationState::Closed,
                        execution: MigrationState::Closed,
                        backend: MigrationState::Closed,
                        abi: if abi_keys.is_empty() {
                            MigrationState::NotApplicable
                        } else {
                            MigrationState::Closed
                        },
                        availability: MigrationState::Closed,
                    },
                    Some(
                        ExecutionRouteV3::FrontendOnly
                        | ExecutionRouteV3::InterpreterOnly { .. }
                        | ExecutionRouteV3::Unsupported { .. },
                    ) => PlaneStates {
                        catalog: MigrationState::Closed,
                        frontend: MigrationState::Closed,
                        execution: MigrationState::Closed,
                        backend: MigrationState::NotApplicable,
                        abi: MigrationState::NotApplicable,
                        availability: MigrationState::Closed,
                    },
                    _ => panic!(
                        "authored value must have explicit execution route: {}",
                        entry.source_path
                    ),
                }
            } else if closed_math_entry {
                PlaneStates {
                    catalog: MigrationState::Closed,
                    frontend: MigrationState::Closed,
                    execution: MigrationState::Closed,
                    backend: MigrationState::Closed,
                    abi: MigrationState::Closed,
                    availability: MigrationState::Closed,
                }
            } else if closed_family_entry && entry.category != StdApiCategory::Value {
                PlaneStates {
                    catalog: MigrationState::Closed,
                    frontend: MigrationState::Closed,
                    execution: MigrationState::NotApplicable,
                    backend: MigrationState::NotApplicable,
                    abi: MigrationState::NotApplicable,
                    availability: MigrationState::NotApplicable,
                }
            } else if closed_family_entry {
                match authored_route {
                    Some(ExecutionRouteV3::DirectNative { .. })
                    | Some(ExecutionRouteV3::RuntimeOperation { .. }) => PlaneStates {
                        catalog: MigrationState::Closed,
                        frontend: MigrationState::Closed,
                        execution: MigrationState::Closed,
                        backend: MigrationState::Closed,
                        abi: MigrationState::Closed,
                        availability: MigrationState::Closed,
                    },
                    Some(ExecutionRouteV3::CustomLlvm { .. }) => PlaneStates {
                        catalog: MigrationState::Closed,
                        frontend: MigrationState::Closed,
                        execution: MigrationState::Closed,
                        backend: MigrationState::Closed,
                        abi: MigrationState::NotApplicable,
                        availability: MigrationState::Closed,
                    },
                    Some(ExecutionRouteV3::Unsupported { .. }) => PlaneStates {
                        catalog: MigrationState::Closed,
                        frontend: MigrationState::Closed,
                        execution: MigrationState::Closed,
                        backend: MigrationState::NotApplicable,
                        abi: MigrationState::NotApplicable,
                        availability: MigrationState::Closed,
                    },
                    _ => panic!(
                        "closed family value must have explicit execution route: {}",
                        entry.source_path
                    ),
                }
            } else if entry.category == StdApiCategory::Value {
                PlaneStates {
                    catalog: MigrationState::Legacy,
                    frontend: MigrationState::Characterized,
                    execution: MigrationState::Characterized,
                    backend: MigrationState::Characterized,
                    abi: MigrationState::Characterized,
                    availability: MigrationState::Characterized,
                }
            } else {
                PlaneStates {
                    catalog: MigrationState::Legacy,
                    frontend: MigrationState::Characterized,
                    execution: MigrationState::NotApplicable,
                    backend: MigrationState::NotApplicable,
                    abi: MigrationState::NotApplicable,
                    availability: MigrationState::NotApplicable,
                }
            };
            MigrationLedgerEntry {
                category: entry.category,
                surface_key,
                family: family.clone(),
                subfamily,
                baseline_presence: true,
                current_presence: true,
                states,
                old_owners: vec![entry.owner_namespace, entry.runtime_owner],
                findings: Vec::new(),
                gate: if authored_entry {
                    "SIC2-G10".into()
                } else if closed_math_entry {
                    "SIC2-W4/math-FG6".into()
                } else if closed_io_entry {
                    "SIC2-W4/io-FG6".into()
                } else if closed_path_entry {
                    "SIC2-W4/path-FG6".into()
                } else if closed_time_entry {
                    "SIC2-W4/time-FG6".into()
                } else if closed_db_entry {
                    "SIC2-W4/db-FG6".into()
                } else if closed_collections_cell_entry {
                    "SIC2-W5/collections-cell-FG6".into()
                } else if closed_collections_list_entry {
                    "SIC2-W5/collections-list-FG6".into()
                } else if closed_collections_iter_entry {
                    "SIC2-W5/collections-iter-FG6".into()
                } else if closed_collections_container_entry {
                    "SIC2-W5/collections-containers-FG6".into()
                } else if closed_collections_ref_box_entry {
                    "SIC2-W5/collections-ref-box-FG6".into()
                } else {
                    "SIC2-G1".into()
                },
                evidence_package: if authored_entry {
                    Some("reports/build-artifacts/stdlib-consolidation-full/SIC2-G10".into())
                } else if closed_math_entry {
                    Some("reports/build-artifacts/stdlib-consolidation-full/SIC2-W2-math".into())
                } else if closed_io_entry {
                    Some("reports/build-artifacts/stdlib-consolidation-full/SIC2-W4-io-FG6".into())
                } else if closed_path_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W4-path-FG6".into(),
                    )
                } else if closed_time_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W4-time-FG6".into(),
                    )
                } else if closed_db_entry {
                    Some("reports/build-artifacts/stdlib-consolidation-full/SIC2-W4-db-FG6".into())
                } else if closed_collections_cell_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W5-collections-cell-FG6"
                            .into(),
                    )
                } else if closed_collections_list_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W5-collections-list-FG6"
                            .into(),
                    )
                } else if closed_collections_iter_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W5-collections-iter-FG6"
                            .into(),
                    )
                } else if closed_collections_container_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W5-collections-containers-FG6"
                            .into(),
                    )
                } else if closed_collections_ref_box_entry {
                    Some(
                        "reports/build-artifacts/stdlib-consolidation-full/SIC2-W5-collections-ref-box-FG6"
                            .into(),
                    )
                } else {
                    None
                },
            }
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(ledger_key);
    let counts = MigrationLedgerCounts {
        entries: entries.len(),
        values: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Value)
            .count(),
        types: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Type)
            .count(),
        constructors: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Constructor)
            .count(),
        authored_catalog: entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.states.catalog,
                    MigrationState::Authored | MigrationState::Closed
                )
            })
            .count(),
        legacy_catalog: entries
            .iter()
            .filter(|entry| entry.states.catalog == MigrationState::Legacy)
            .count(),
    };
    MigrationLedger {
        schema_version: MIGRATION_LEDGER_SCHEMA_VERSION.into(),
        source: vec![
            "compiler/contracts/data/stdlib_api_manifest.json".into(),
            "compiler/contracts/src/stdlib".into(),
        ],
        generated_by: "cargo xtask stdlib-contract generate".into(),
        counts,
        entries,
    }
}

pub fn build_scope_delta_projection() -> ScopeDeltaProjection {
    let current = manifest().counts;
    ScopeDeltaProjection {
        schema_version: SCOPE_DELTA_SCHEMA_VERSION.into(),
        source: "compiler/contracts/data/stdlib_api_manifest.json".into(),
        generated_by: "cargo xtask stdlib-contract generate".into(),
        baseline: StdApiManifestCounts {
            values: 599,
            types: 258,
            constructors: 246,
            total: 1_103,
        },
        current,
        deltas: [
            (
                "value:std.parse.lexer_spec.decode",
                "G5",
                "G5 lexer engine and lossless token stream",
                "libraries/std/parse/plan/src/lexer_engine.rs",
            ),
            (
                "value:std.parse.tokenize",
                "G5",
                "G5 lexer engine and lossless token stream",
                "libraries/std/parse/plan/src/lexer_engine.rs",
            ),
            (
                "value:std.parse.lexer_output.to_json",
                "G5",
                "G5 lexer engine and lossless token stream",
                "libraries/std/parse/plan/src/lexer_engine.rs",
            ),
            (
                "type:LexerSpec",
                "G5",
                "G5 lexer engine and lossless token stream",
                "libraries/std/parse/plan/src/lexer_engine.rs",
            ),
            (
                "type:LexerOutput",
                "G5",
                "G5 lexer engine and lossless token stream",
                "libraries/std/parse/plan/src/lexer_engine.rs",
            ),
            (
                "value:std.parse.run_tokens",
                "G6",
                "G6 generic input and token parser",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.token_any",
                "G6",
                "G6 generic input and token parser",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.token_kind",
                "G6",
                "G6 generic input and token parser",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.token_lexeme",
                "G6",
                "G6 generic input and token parser",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.token_position",
                "G6",
                "G6 generic input and token parser",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.stream.config",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.feeder",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.run_stream",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.take_continuation",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.resume",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.status",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.to_result",
                "G9",
                "G9 streaming lifecycle",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.bytes.any",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.byte",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.byte_range",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.take",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.u8",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.u16_be",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.u16_le",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.u32_be",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.u32_le",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.remaining",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.length_prefixed_u8",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.length_prefixed_u16_be",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.bytes.length_prefixed_u16_le",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.run_bytes",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.stream.feeder_bytes",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.stream.resume_bytes",
                "G10",
                "G10 binary parsing and bounded substream",
                "libraries/std/parse/plan/src/stream.rs",
            ),
            (
                "value:std.parse.observe",
                "G11",
                "G11 parser observability",
                "libraries/std/parse/plan/src/lib.rs",
            ),
            (
                "value:std.parse.observe_bytes",
                "G11",
                "G11 parser observability",
                "libraries/std/parse/plan/src/lib.rs",
            ),
        ]
        .into_iter()
        .map(
            |(key, gate, affected_gate, implementation)| ScopeDeltaRecord {
                delta_id: format!("STD-PARSE-{gate}-ADD-{}", key.replace([':', '.'], "-")),
                judgment_owner: format!(
                    "docs/plans/reml-std-parse-practicalization-20260829/judgments/{gate}-{}",
                    match gate {
                        "G5" => "lexer-engine.md",
                        "G6" => "token-input.md",
                        "G9" => "streaming-lifecycle.md",
                        "G10" => "binary-parsing.md",
                        "G11" => "cross-engine-performance-safety-observability.md",
                        _ => unreachable!("scope delta gate is closed"),
                    }
                ),
                before_key: None,
                after_key: Some(key.into()),
                affected_gate: affected_gate.into(),
                evidence: vec![
                    "docs/plans/reml-std-parse-practicalization-20260829/README.md".into(),
                    implementation.into(),
                ],
            },
        )
        .collect(),
    }
}

pub fn build_type_assignment_queue() -> TypeAssignmentQueue {
    let authored_assignments = crate::stdlib::v3::authored_contract()
        .surfaces
        .iter()
        .filter(|surface| surface.category != crate::stdlib::StdlibCategory::Value)
        .flat_map(|surface| {
            let assignment = (
                surface.catalog_family.clone(),
                surface
                    .subfamily
                    .clone()
                    .unwrap_or_else(|| "declarations".into()),
            );
            std::iter::once((surface.canonical_path.clone(), assignment.clone())).chain(
                surface
                    .aliases
                    .iter()
                    .map(move |alias| (alias.path.clone(), assignment.clone())),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut entries = manifest()
        .entries
        .into_iter()
        .filter(|entry| entry.category != StdApiCategory::Value)
        .map(|entry| {
            let surface_key = entry.identity_path().to_owned();
            let assignment = authored_assignments.get(&surface_key);
            TypeAssignmentEntry {
                category: entry.category,
                surface_key,
                current_frontend_owner: entry.owner_namespace,
                current_runtime_owner: entry.runtime_owner,
                candidate_family: assignment.map(|(family, _)| family.clone()),
                candidate_subfamily: assignment.map(|(_, subfamily)| subfamily.clone()),
                state: if assignment.is_some() {
                    TypeAssignmentState::Assigned
                } else {
                    TypeAssignmentState::NeedsJudgment
                },
                owner: if let Some((family, _)) = assignment {
                    format!("SIC2-A/{family}-catalog")
                } else {
                    "SIC2-C/type-constructor-assignment".into()
                },
                resolution_gate: if assignment.is_some() {
                    "SIC2-G10".into()
                } else {
                    "SIC2-G3".into()
                },
                evidence: if let Some((family, _)) = assignment {
                    vec![
                        "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
                        "compiler/contracts/src/stdlib/v3".into(),
                        format!("authored family: {family}"),
                    ]
                } else {
                    vec!["compiler/contracts/data/stdlib_api_manifest.json".into()]
                },
            }
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(assignment_key);
    let counts = TypeAssignmentCounts {
        total: entries.len(),
        types: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Type)
            .count(),
        constructors: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Constructor)
            .count(),
        needs_judgment: entries
            .iter()
            .filter(|entry| entry.state == TypeAssignmentState::NeedsJudgment)
            .count(),
    };
    TypeAssignmentQueue {
        schema_version: TYPE_ASSIGNMENT_SCHEMA_VERSION.into(),
        source: vec![
            "compiler/contracts/data/stdlib_api_manifest.json".into(),
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
        ],
        generated_by: "cargo xtask stdlib-contract generate".into(),
        counts,
        entries,
    }
}

pub fn build_parse_migration_units() -> Result<ParseMigrationUnits, String> {
    let mut entries = manifest()
        .entries
        .into_iter()
        .filter(|entry| {
            entry.category == StdApiCategory::Value && entry.source_path.starts_with("std.parse.")
        })
        .map(|entry| {
            let unit = parse_migration_unit(&entry.source_path)
                .ok_or_else(|| format!("parse migration unit未分類: {}", entry.source_path))?;
            Ok(ParseMigrationUnitEntry {
                canonical_path: entry.source_path,
                unit: unit.into(),
                owner: format!("SIC2-F1/{unit}"),
                resolution_gate: "SIC2-G9".into(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    entries.sort_by(|left, right| left.canonical_path.cmp(&right.canonical_path));
    let counts_by_unit = entries.iter().fold(BTreeMap::new(), |mut counts, entry| {
        *counts.entry(entry.unit.clone()).or_default() += 1;
        counts
    });
    let projection = ParseMigrationUnits {
        schema_version: PARSE_MIGRATION_UNITS_SCHEMA_VERSION.into(),
        source: "compiler/contracts/data/stdlib_api_manifest.json".into(),
        generated_by: "cargo xtask stdlib-contract generate".into(),
        family: "parse".into(),
        total: entries.len(),
        maximum_unit_size: 40,
        counts_by_unit,
        entries,
    };
    validate_parse_migration_units(&projection)?;
    Ok(projection)
}

pub fn validate_migration_ledger(ledger: &MigrationLedger) -> Result<(), String> {
    if ledger.schema_version != MIGRATION_LEDGER_SCHEMA_VERSION {
        return Err(format!(
            "未対応migration ledger schema: {}",
            ledger.schema_version
        ));
    }
    let canonical = manifest();
    if ledger.counts.entries != canonical.counts.total
        || ledger.counts.values != canonical.counts.values
        || ledger.counts.types != canonical.counts.types
        || ledger.counts.constructors != canonical.counts.constructors
        || ledger.counts.authored_catalog + ledger.counts.legacy_catalog != canonical.counts.total
        || ledger.entries.len() != canonical.counts.total
    {
        return Err("migration ledger countがcanonical manifestと一致しません".into());
    }
    let mut keys = BTreeSet::new();
    for entry in &ledger.entries {
        if !keys.insert((entry.category, entry.surface_key.as_str())) {
            return Err(format!("migration ledger entry重複: {}", entry.surface_key));
        }
        if entry.category == StdApiCategory::Value && entry.family.is_none() {
            return Err(format!("value family未分類: {}", entry.surface_key));
        }
        if entry.gate.trim().is_empty()
            || entry.old_owners.iter().any(|owner| owner.trim().is_empty())
        {
            return Err(format!(
                "migration ledger control metadata不備: {}",
                entry.surface_key
            ));
        }
        validate_plane_states(entry)?;
    }
    Ok(())
}

pub fn validate_scope_delta(projection: &ScopeDeltaProjection) -> Result<(), String> {
    if projection.schema_version != SCOPE_DELTA_SCHEMA_VERSION {
        return Err(format!(
            "未対応scope delta schema: {}",
            projection.schema_version
        ));
    }
    validate_counts(projection.baseline)?;
    validate_counts(projection.current)?;
    if projection.current != manifest().counts {
        return Err("scope delta current countがcanonical manifestと一致しません".into());
    }
    if projection.deltas.is_empty() && projection.baseline != projection.current {
        return Err("baseline/current差があるのにscope delta recordがありません".into());
    }
    let mut ids = BTreeSet::new();
    for delta in &projection.deltas {
        if !ids.insert(delta.delta_id.as_str())
            || delta.judgment_owner.trim().is_empty()
            || delta.affected_gate.trim().is_empty()
            || (delta.before_key.is_none() && delta.after_key.is_none())
        {
            return Err(format!("scope delta metadata不備: {}", delta.delta_id));
        }
    }
    Ok(())
}

pub fn validate_type_assignment_queue(queue: &TypeAssignmentQueue) -> Result<(), String> {
    if queue.schema_version != TYPE_ASSIGNMENT_SCHEMA_VERSION {
        return Err(format!(
            "未対応type assignment schema: {}",
            queue.schema_version
        ));
    }
    let canonical = manifest();
    if queue.counts.total != canonical.counts.types + canonical.counts.constructors
        || queue.counts.types != canonical.counts.types
        || queue.counts.constructors != canonical.counts.constructors
        || queue.entries.len() != queue.counts.total
    {
        return Err("type assignment countがcanonical manifestと一致しません".into());
    }
    let mut keys = BTreeSet::new();
    let mut needs_judgment = 0;
    for entry in &queue.entries {
        if entry.category == StdApiCategory::Value
            || !keys.insert((entry.category, entry.surface_key.as_str()))
        {
            return Err(format!(
                "type assignment entry不正または重複: {}",
                entry.surface_key
            ));
        }
        if entry.owner.trim().is_empty()
            || entry.resolution_gate.trim().is_empty()
            || entry.evidence.is_empty()
            || entry
                .evidence
                .iter()
                .any(|evidence| evidence.trim().is_empty())
        {
            return Err(format!(
                "type assignment control metadata不備: {}",
                entry.surface_key
            ));
        }
        if entry.state == TypeAssignmentState::NeedsJudgment {
            needs_judgment += 1;
        } else if entry.candidate_family.as_deref().is_none_or(str::is_empty) {
            return Err(format!(
                "帰属済みentryにfamilyがありません: {}",
                entry.surface_key
            ));
        }
    }
    if needs_judgment != queue.counts.needs_judgment {
        return Err("type assignment needs_judgment countがentriesと一致しません".into());
    }
    Ok(())
}

pub fn validate_parse_migration_units(projection: &ParseMigrationUnits) -> Result<(), String> {
    if projection.schema_version != PARSE_MIGRATION_UNITS_SCHEMA_VERSION
        || projection.family != "parse"
        || projection.maximum_unit_size == 0
    {
        return Err("parse migration unit metadata不備".into());
    }
    let expected = manifest()
        .entries
        .into_iter()
        .filter(|entry| {
            entry.category == StdApiCategory::Value && entry.source_path.starts_with("std.parse.")
        })
        .map(|entry| entry.source_path)
        .collect::<BTreeSet<_>>();
    let actual = projection
        .entries
        .iter()
        .map(|entry| entry.canonical_path.clone())
        .collect::<BTreeSet<_>>();
    if projection.entries.len() != projection.total
        || expected != actual
        || actual.len() != projection.total
    {
        return Err("parseの公開操作がいずれか一つのunitに所属していません".into());
    }
    let recomputed = projection
        .entries
        .iter()
        .fold(BTreeMap::new(), |mut counts, entry| {
            *counts.entry(entry.unit.clone()).or_default() += 1;
            counts
        });
    if recomputed != projection.counts_by_unit || recomputed.len() != 12 {
        return Err("parse unit countが12分割と一致しません".into());
    }
    if let Some((unit, count)) = recomputed
        .iter()
        .find(|(_, count)| **count > projection.maximum_unit_size)
    {
        return Err(format!("parse unitが上限超過: {unit}={count}"));
    }
    if projection.entries.iter().any(|entry| {
        entry.owner.trim().is_empty()
            || entry.resolution_gate != "SIC2-G9"
            || parse_migration_unit(&entry.canonical_path) != Some(entry.unit.as_str())
    }) {
        return Err("parse unit owner/Gate/classification不整合".into());
    }
    Ok(())
}

fn validate_plane_states(entry: &MigrationLedgerEntry) -> Result<(), String> {
    let states = [
        entry.states.catalog,
        entry.states.frontend,
        entry.states.execution,
        entry.states.backend,
        entry.states.abi,
        entry.states.availability,
    ];
    if states.contains(&MigrationState::Closed)
        && states.iter().any(|state| {
            !matches!(
                state,
                MigrationState::Closed
                    | MigrationState::OldWriterRetired
                    | MigrationState::NotApplicable
            )
        })
    {
        return Err(format!(
            "Closed entryに未退役planeがあります: {}",
            entry.surface_key
        ));
    }
    Ok(())
}

fn validate_counts(counts: StdApiManifestCounts) -> Result<(), String> {
    if counts.values + counts.types + counts.constructors != counts.total {
        return Err("scope count内訳がtotalと一致しません".into());
    }
    Ok(())
}

fn value_family(category: StdApiCategory, path: &str) -> Option<String> {
    (category == StdApiCategory::Value)
        .then(|| {
            path.strip_prefix("std.")?
                .split('.')
                .next()
                .map(str::to_string)
        })
        .flatten()
}

fn value_subfamily(category: StdApiCategory, path: &str) -> Option<String> {
    if category != StdApiCategory::Value {
        return None;
    }
    let mut segments = path.strip_prefix("std.")?.split('.');
    segments.next()?;
    segments.next().map(str::to_string)
}

fn parse_migration_unit(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix("std.parse.")?;
    let exact_or_prefix = |exact: &[&str], prefixes: &[&str]| {
        exact.contains(&name) || prefixes.iter().any(|prefix| name.starts_with(prefix))
    };
    if exact_or_prefix(&["chainl1", "chainr1", "do_notation"], &["op."]) {
        Some("11-precedence-op-builder")
    } else if name.starts_with("stream.") {
        Some("10-streaming-continuation")
    } else if exact_or_prefix(
        &[
            "layout",
            "layout_token",
            "indent_eq",
            "indent_gt",
            "leading",
        ],
        &["cst."],
    ) {
        Some("08-layout-cst")
    } else if exact_or_prefix(
        &[
            "observe",
            "observe_bytes",
            "parse_all",
            "parse_prefix",
            "run",
            "run_bytes",
            "run_partial",
            "run_tokens",
        ],
        &[
            "config_",
            "run_config.",
            "parse_limits.",
            "recovery_mode.",
            "recovery_profile.",
            "lex_profile.",
        ],
    ) {
        Some("09-run-config-profile-limits")
    } else if exact_or_prefix(&["attempt"], &["cut", "recover", "recovery."]) {
        Some("05-recovery-cut-sync")
    } else if exact_or_prefix(&["repeat", "skip_many", "till"], &["many", "sep_by"]) {
        Some("04-repetition-separator-between")
    } else if exact_or_prefix(
        &[
            "char_lit",
            "float",
            "int",
            "int10",
            "int_auto",
            "parse_f64",
            "parse_i64",
            "parse_u64",
            "grapheme",
            "require_nfc",
            "forbid_bidi_controls",
            "warn_confusable",
        ],
        &["string", "unicode_", "identifier_profile."],
    ) {
        Some("07-lexer-literal-numeric-string-unicode")
    } else if exact_or_prefix(
        &[
            "space",
            "spaces0",
            "vspace0",
            "whitespace",
            "line_ending",
            "identifier",
            "expect_keyword",
            "expect_symbol",
            "padded",
            "tokenize",
        ],
        &[
            "comment_",
            "hspace",
            "keyword",
            "lexer_output.",
            "lexer_spec.",
            "symbol",
            "lexeme",
            "trim",
        ],
    ) {
        Some("06-lexer-base-whitespace-comment")
    } else if exact_or_prefix(
        &[
            "and_then",
            "between",
            "choice",
            "delimited",
            "lookahead",
            "not_followed_by",
            "opt",
            "or",
            "or_with",
            "peek",
            "preceded",
            "recursive",
            "terminated",
        ],
        &["map", "rule", "skip_l", "skip_r", "then", "label"],
    ) {
        Some("03-composition")
    } else if exact_or_prefix(
        &[
            "bytes.bit_fields",
            "bytes.bit_pattern",
            "bytes.crc32",
            "bytes.magic",
            "bytes.signed",
            "bytes.unsigned_wide",
            "bytes.varint",
            "bytes.varint_wide",
            "bytes.zigzag",
        ],
        &[],
    ) {
        Some("12-binary-breadth")
    } else if exact_or_prefix(
        &[
            "bol",
            "eof",
            "eol",
            "char",
            "char_where",
            "none_of",
            "one_of",
            "satisfy",
            "token",
            "token_any",
            "token_decode",
            "token_kind",
            "token_lexeme",
            "token_position",
            "token_view_any",
            "token_view_kind",
            "token_view_lexeme",
        ],
        &["bytes.", "take"],
    ) {
        Some("02-primitive-parser-character-token")
    } else if exact_or_prefix(
        &[
            "column",
            "diagnostics_first_message",
            "located",
            "ok",
            "position",
            "spanned",
            "trace",
        ],
        &["fail", "location.", "numeric_", "span"],
    ) {
        Some("01-core-result-error-span-location")
    } else {
        None
    }
}

fn ledger_key(entry: &MigrationLedgerEntry) -> (String, String) {
    (format!("{:?}", entry.category), entry.surface_key.clone())
}

fn assignment_key(entry: &TypeAssignmentEntry) -> (String, String) {
    (format!("{:?}", entry.category), entry.surface_key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w0_migration_ledger_contains_each_canonical_surface_once() {
        let ledger = build_migration_ledger();
        validate_migration_ledger(&ledger).expect("migration ledger valid");
        let expected = manifest().counts.total;
        assert_eq!(ledger.counts.entries, expected);
        assert_eq!(ledger.counts.authored_catalog, expected);
        assert_eq!(ledger.counts.legacy_catalog, 0);
        assert_eq!(
            ledger
                .entries
                .iter()
                .filter(|entry| entry.states.catalog == MigrationState::Closed)
                .count(),
            expected
        );
        assert_eq!(
            ledger
                .entries
                .iter()
                .filter(|entry| entry.family.as_deref() == Some("io"))
                .count(),
            126
        );
        assert_eq!(
            ledger
                .entries
                .iter()
                .filter(|entry| entry.family.as_deref() == Some("time"))
                .count(),
            42
        );
        assert_eq!(
            ledger
                .entries
                .iter()
                .filter(|entry| entry.family.as_deref() == Some("db"))
                .count(),
            11
        );
    }

    #[test]
    fn w0_scope_delta_reconciles_baseline_and_current_scopes() {
        let projection = build_scope_delta_projection();
        validate_scope_delta(&projection).expect("scope delta valid");
        assert_eq!(projection.baseline.total, 1_103);
        assert_eq!(projection.current.total, manifest().counts.total);
        assert_eq!(projection.deltas.len(), 35);
    }

    #[test]
    fn g10_retirement_covers_all_surfaces_and_routes_in_explicit_contracts() {
        let contract = authored_contract();
        assert_eq!(contract.surfaces.len(), manifest().counts.total);
        assert_eq!(contract.execution.len(), manifest().counts.values);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            833
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            258
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            32
        );
        assert!(contract
            .execution
            .iter()
            .all(|entry| !matches!(entry.route, ExecutionRouteV3::NotClassified { .. })));
        assert_eq!(build_type_assignment_queue().counts.needs_judgment, 0);
        assert!(build_migration_ledger().entries.iter().all(|entry| {
            [
                entry.states.catalog,
                entry.states.frontend,
                entry.states.execution,
                entry.states.backend,
                entry.states.abi,
                entry.states.availability,
            ]
            .into_iter()
            .all(|state| {
                matches!(
                    state,
                    MigrationState::Closed | MigrationState::NotApplicable
                )
            })
        }));
    }

    #[test]
    fn w0_type_assignment_queue_has_owners_and_deadlines_for_all_types_and_constructors() {
        let queue = build_type_assignment_queue();
        validate_type_assignment_queue(&queue).expect("type assignment queue valid");
        let counts = manifest().counts;
        assert_eq!(queue.counts.total, counts.types + counts.constructors);
        assert_eq!(queue.counts.needs_judgment, 0);
        assert_eq!(
            queue
                .entries
                .iter()
                .filter(|entry| entry.candidate_family.as_deref() == Some("io"))
                .count(),
            66
        );
        assert!(queue
            .entries
            .iter()
            .all(|entry| { !entry.owner.is_empty() && !entry.resolution_gate.is_empty() }));
    }

    #[test]
    fn w2_parse_assigns_each_surface_to_one_of_12_units() {
        let projection = build_parse_migration_units().expect("parse units build");
        validate_parse_migration_units(&projection).expect("parse units valid");
        assert_eq!(projection.total, 215);
        assert_eq!(projection.counts_by_unit.len(), 12);
        assert!(projection
            .counts_by_unit
            .values()
            .all(|count| *count <= projection.maximum_unit_size));
    }
}
