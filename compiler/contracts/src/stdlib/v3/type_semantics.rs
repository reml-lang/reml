use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{StdlibContractV3, SurfaceDeclaration, SurfaceKey};

pub const STDLIB_TYPE_SEMANTICS_SCHEMA_VERSION: &str = "reml.stdlib-type-semantics/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeSemanticContract {
    pub api_id: String,
    pub surface_key: SurfaceKey,
    pub canonical_name: String,
    pub family: String,
    pub subfamily: String,
    pub decision_wave: String,
    pub public_tier: String,
    pub product: String,
    pub compatibility_status: String,
    pub observed_shape: String,
    pub final_shape: String,
    pub construction_contract: String,
    pub invariant_contract: String,
    pub public_field_contract: String,
    pub ownership_contract: String,
    pub lifecycle_contract: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifecycle_abi: Option<TypeLifecycleAbiContract>,
    pub failure_contract: String,
    pub capability_effect_contract: String,
    pub availability_contract: String,
    pub representation_stability: String,
    pub compatibility_contract: String,
    pub decision_maturity: String,
    pub evidence_refs: Vec<String>,
    pub revisit_trigger: String,
    pub source_declaration: SurfaceDeclaration,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeLifecycleAbiContract {
    pub carrier: String,
    pub clone_strategy: String,
    pub drop_strategy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retain_symbol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_symbol: Option<String>,
    pub backend_lowering_status: String,
    pub evidence_refs: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeSemanticContractCatalog {
    pub schema_version: String,
    pub source: String,
    pub entries: Vec<TypeSemanticContract>,
}

pub fn type_semantic_contract_catalog() -> TypeSemanticContractCatalog {
    serde_json::from_str(include_str!(
        "../../../data/stdlib_type_semantic_contract_authoring.json"
    ))
    .expect("checked-in type semantic contract authoring JSON")
}

pub fn validate_type_semantic_contract_catalog(
    catalog: &TypeSemanticContractCatalog,
    contract: &StdlibContractV3,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if catalog.schema_version != STDLIB_TYPE_SEMANTICS_SCHEMA_VERSION {
        errors.push(format!(
            "type semantics schema version mismatch: {}",
            catalog.schema_version
        ));
    }
    if catalog.entries.len() != 335 {
        errors.push(format!(
            "type semantics entries must be 335: {}",
            catalog.entries.len()
        ));
    }
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface))
        .collect::<BTreeMap<_, _>>();
    let mut api_ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for entry in &catalog.entries {
        if !api_ids.insert(entry.api_id.as_str()) {
            errors.push(format!("duplicate type semantics api id: {}", entry.api_id));
        }
        if !keys.insert(&entry.surface_key) {
            errors.push(format!(
                "duplicate type semantics surface key: {}",
                entry.surface_key.0
            ));
        }
        let required_text = [
            &entry.canonical_name,
            &entry.family,
            &entry.subfamily,
            &entry.decision_wave,
            &entry.public_tier,
            &entry.product,
            &entry.compatibility_status,
            &entry.observed_shape,
            &entry.final_shape,
            &entry.construction_contract,
            &entry.invariant_contract,
            &entry.public_field_contract,
            &entry.ownership_contract,
            &entry.lifecycle_contract,
            &entry.failure_contract,
            &entry.capability_effect_contract,
            &entry.availability_contract,
            &entry.representation_stability,
            &entry.compatibility_contract,
            &entry.decision_maturity,
            &entry.revisit_trigger,
        ];
        if required_text.iter().any(|value| value.trim().is_empty()) {
            errors.push(format!(
                "type semantics required text is empty: {}",
                entry.api_id
            ));
        }
        if entry.evidence_refs.is_empty()
            || entry
                .evidence_refs
                .iter()
                .any(|value| value.trim().is_empty())
        {
            errors.push(format!(
                "type semantics evidence is empty: {}",
                entry.api_id
            ));
        }
        if let Some(lifecycle) = &entry.lifecycle_abi {
            let required = [
                lifecycle.carrier.as_str(),
                lifecycle.clone_strategy.as_str(),
                lifecycle.drop_strategy.as_str(),
                lifecycle.backend_lowering_status.as_str(),
            ];
            if required.iter().any(|value| value.trim().is_empty())
                || lifecycle.evidence_refs.is_empty()
                || lifecycle
                    .evidence_refs
                    .iter()
                    .any(|value| value.trim().is_empty())
            {
                errors.push(format!(
                    "type lifecycle ABI required field is empty: {}",
                    entry.api_id
                ));
            }
            if lifecycle.carrier == "typed-arc"
                && (lifecycle.retain_symbol.as_deref().is_none_or(str::is_empty)
                    || lifecycle
                        .release_symbol
                        .as_deref()
                        .is_none_or(str::is_empty))
            {
                errors.push(format!(
                    "typed ARC lifecycle requires retain/release symbols: {}",
                    entry.api_id
                ));
            }
        }
        if !matches!(
            entry.product.as_str(),
            "portable-std" | "runtime-profile" | "official-package" | "internal"
        ) {
            errors.push(format!("invalid type semantics product: {}", entry.api_id));
        }
        match surfaces.get(&entry.surface_key) {
            None => errors.push(format!(
                "type semantics surface is missing: {}",
                entry.surface_key.0
            )),
            Some(surface) => {
                if surface.catalog_family != entry.family {
                    errors.push(format!("type semantics family mismatch: {}", entry.api_id));
                }
                if surface.declaration != entry.source_declaration {
                    errors.push(format!(
                        "type semantics source declaration drift: {}",
                        entry.api_id
                    ));
                }
                if !matches!(surface.declaration, SurfaceDeclaration::Type(_)) {
                    errors.push(format!(
                        "type semantics owner must be a type: {}",
                        entry.api_id
                    ));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::stdlib::v3::authored_contract;

    #[test]
    fn semantic_catalog_preserves_types_and_testing_case_results() {
        let catalog = type_semantic_contract_catalog();
        validate_type_semantic_contract_catalog(&catalog, &authored_contract())
            .expect("type semantic contracts must match v3 surfaces");
        let waves = catalog
            .entries
            .iter()
            .fold(BTreeMap::new(), |mut counts, entry| {
                *counts.entry(entry.decision_wave.as_str()).or_insert(0usize) += 1;
                counts
            });
        assert_eq!(waves.get("A-parse-tools"), Some(&18));
        assert_eq!(waves.get("B-ownership-concurrency"), Some(&10));
        assert_eq!(waves.get("C-os-resource-boundary"), Some(&22));
        assert_eq!(waves.get("P13-existing-type-closure"), Some(&222));
        assert_eq!(waves.get("N144"), Some(&3));
        assert_eq!(
            waves.get("P50-network-portable-std-multi-layer-gap-001"),
            Some(&5)
        );
    }

    #[test]
    fn semantic_catalog_requires_all_contract_dimensions() {
        let mut catalog = type_semantic_contract_catalog();
        catalog.entries[0].lifecycle_contract.clear();
        let errors = validate_type_semantic_contract_catalog(&catalog, &authored_contract())
            .expect_err("empty lifecycle contract must fail closed");
        assert!(errors
            .iter()
            .any(|error| error.contains("required text is empty")));
    }

    #[test]
    fn first_eight_parse_types_preserve_construction_authority_and_owner_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let parse = catalog
            .entries
            .iter()
            .filter(|entry| {
                entry.family == "parse"
                    && matches!(
                        entry.surface_key.as_str(),
                        "type:BinaryUInt"
                            | "type:CommentPair"
                            | "type:ConfigTriviaProfile"
                            | "type:Continuation"
                            | "type:DemandHint"
                            | "type:EmbeddedMode"
                            | "type:EmbeddedNode"
                            | "type:Feeder"
                    )
            })
            .collect::<Vec<_>>();
        assert_eq!(parse.len(), 8);
        let continuation = parse
            .iter()
            .find(|entry| entry.surface_key.as_str() == "type:Continuation")
            .expect("Continuation semantics");
        assert!(continuation.construction_contract.contains("copyを禁止"));
        assert_eq!(
            continuation
                .lifecycle_abi
                .as_ref()
                .expect("Continuation lifecycle")
                .carrier,
            "unique-owned-handle"
        );
        let feeder = parse
            .iter()
            .find(|entry| entry.surface_key.as_str() == "type:Feeder")
            .expect("Feeder semantics");
        assert_eq!(
            feeder
                .lifecycle_abi
                .as_ref()
                .expect("Feeder lifecycle")
                .carrier,
            "typed-arc"
        );
        let mode = parse
            .iter()
            .find(|entry| entry.surface_key.as_str() == "type:EmbeddedMode")
            .expect("EmbeddedMode semantics");
        assert!(mode.invariant_contract.contains("明示tag 0/1/2"));
    }

    #[test]
    fn second_eight_parse_types_preserve_input_lexer_and_location_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let find = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("type:{name}"))
                .unwrap_or_else(|| panic!("{name} semantics"))
        };
        assert_eq!(
            find("Input").final_shape,
            "operation-generated-opaque-shared-input-view"
        );
        assert!(find("InputPosition").invariant_contract.contains("非負Int"));
        assert!(find("IdentifierProfile")
            .construction_contract
            .contains("literal"));
        assert!(find("LexDiagnostic")
            .construction_contract
            .contains("raw record literal"));
        assert_eq!(
            find("LexProfile")
                .lifecycle_abi
                .as_ref()
                .expect("LexProfile lifecycle")
                .carrier,
            "typed-arc"
        );
        assert_eq!(
            find("LexerOutput")
                .lifecycle_abi
                .as_ref()
                .expect("LexerOutput lifecycle")
                .carrier,
            "typed-arc"
        );
        assert!(find("LexerSpec").construction_contract.contains("decode"));
        assert!(find("Located").ownership_contract.contains("nested T"));
    }

    #[test]
    fn third_eight_parse_types_preserve_result_diagnostic_and_profile_builder_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let find = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("type:{name}"))
                .unwrap_or_else(|| panic!("{name} semantics"))
        };
        assert_eq!(
            find("Parser").final_shape,
            "opaque-generic-shared-parser-owner"
        );
        assert_eq!(
            find("Parser")
                .lifecycle_abi
                .as_ref()
                .expect("Parser lifecycle")
                .carrier,
            "typed-arc"
        );
        assert!(find("ParserId").construction_contract.contains("raw整数"));
        assert!(find("ParseError")
            .public_field_contract
            .contains("Diagnostic投影"));
        assert!(find("ParseFixIt")
            .construction_contract
            .contains("pattern constructor"));
        assert!(find("ParseResult")
            .public_field_contract
            .contains("5 field"));
        assert_eq!(
            find("ParseResult")
                .lifecycle_abi
                .as_ref()
                .expect("ParseResult lifecycle")
                .carrier,
            "owned-aggregate-value"
        );
        assert!(find("ParseResultWithRest")
            .invariant_contract
            .contains("opaque shared Input"));
        assert!(find("ParserProfile")
            .invariant_contract
            .contains("memo_entries"));
        assert!(find("OpBuilder")
            .invariant_contract
            .contains("元snapshotを変更しない"));
        let op_builder = find("OpBuilder")
            .lifecycle_abi
            .as_ref()
            .expect("OpBuilder lifecycle ABI");
        assert_eq!(op_builder.carrier, "typed-arc");
        assert_eq!(
            op_builder.retain_symbol.as_deref(),
            Some("reml_std_parse_opbuilder_retain")
        );
        assert_eq!(
            op_builder.release_symbol.as_deref(),
            Some("reml_std_parse_opbuilder_release")
        );
    }

    #[test]
    fn fourth_five_parse_types_preserve_reply_config_and_token_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let find = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("type:{name}"))
                .unwrap_or_else(|| panic!("{name} semantics"))
        };
        assert_eq!(
            find("Reply").final_shape,
            "provider-generated-owned-generic-closed-sum"
        );
        assert!(find("Reply").construction_contract.contains("raw tag"));
        assert_eq!(
            find("RunConfig")
                .lifecycle_abi
                .as_ref()
                .expect("RunConfig lifecycle")
                .carrier,
            "typed-arc"
        );
        assert!(find("RunConfigBuilder")
            .invariant_contract
            .contains("元builderを変更しない"));
        assert_eq!(
            find("RunConfigBuilder")
                .lifecycle_abi
                .as_ref()
                .expect("RunConfigBuilder lifecycle")
                .carrier,
            "refcounted-runtime-record"
        );
        assert!(find("TokenView")
            .invariant_contract
            .contains("layout index 0〜3"));
        assert!(find("TypedToken")
            .ownership_contract
            .contains("diagnostic、TokenView、value"));
    }

    #[test]
    fn first_eight_encode_types_preserve_manifest_schema_and_quality_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.encode.{name}"))
                .unwrap_or_else(|| panic!("std.encode.{name} semantic contract"))
        };
        for name in ["ChangeSet", "ColumnStats", "DataError"] {
            assert!(entry(name).final_shape.contains("opaque"));
            assert!(entry(name).construction_contract.contains("だけが"));
        }
        for name in ["DataQualityRule", "DslEntry"] {
            assert!(entry(name).final_shape.contains("user-constructible"));
            assert!(entry(name).final_shape.contains("readonly"));
        }
        for name in ["Field", "FieldChange"] {
            assert!(entry(name).final_shape.contains("operation-generated"));
            assert!(entry(name)
                .construction_contract
                .contains("raw record literal"));
        }
        assert!(entry("FieldAttribute")
            .invariant_contract
            .contains("metadata"));
        assert!(entry("FieldAttribute")
            .failure_contract
            .contains("invalid label"));
        assert!(entry("DslCategory").final_shape.contains("string-alias"));
        assert!(entry("DslExportRef")
            .final_shape
            .contains("two-field-record"));
        assert!(entry("QualitySeverity").final_shape.contains("closed-sum"));
        assert!(entry("QualityViolation")
            .public_field_contract
            .contains("diagnostic"));
    }

    #[test]
    fn second_eight_encode_types_preserve_manifest_schema_patch_and_quality_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.encode.{name}"))
                .unwrap_or_else(|| panic!("std.encode.{name} semantic contract"))
        };
        for name in ["Json", "Manifest", "Patch", "QualityReport", "Schema"] {
            assert!(entry(name).final_shape.contains("opaque"));
            assert!(entry(name).construction_contract.contains("だけが"));
        }
        assert!(entry("SchemaBuilder")
            .final_shape
            .contains("unique-mutable"));
        assert!(entry("SchemaBuilder")
            .invariant_contract
            .contains("元builderを無効化"));
        assert!(entry("SchemaDiff")
            .final_shape
            .contains("three-field-record"));
        assert!(entry("SchemaDiff")
            .construction_contract
            .contains("raw record literal"));
        assert!(entry("MetricPoint")
            .final_shape
            .contains("five-field-record"));
        assert!(entry("MetricPoint").invariant_contract.contains("value"));
        for name in [
            "Json",
            "Manifest",
            "MetricPoint",
            "QualityReport",
            "SchemaDiff",
        ] {
            let lifecycle = entry(name)
                .lifecycle_abi
                .as_ref()
                .expect("generic record lifecycle");
            assert_eq!(lifecycle.carrier, "refcounted-runtime-record");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
        }
        for (name, retain, release) in [
            (
                "Schema",
                "reml_std_encode_schema_retain_v1",
                "reml_std_encode_schema_release_v1",
            ),
            (
                "Patch",
                "reml_std_encode_patch_retain_v1",
                "reml_std_encode_patch_release_v1",
            ),
        ] {
            let lifecycle = entry(name)
                .lifecycle_abi
                .as_ref()
                .expect("typed arc lifecycle");
            assert_eq!(lifecycle.carrier, "typed-arc");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some(retain));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some(release));
        }
        assert!(entry("SchemaBuilder").lifecycle_abi.is_none());
        assert_eq!(
            entry("SchemaBuilder").decision_maturity,
            "frontend-verified-runtime-provider-unsupported"
        );
    }

    #[test]
    fn third_two_encode_types_preserve_schema_alias_and_recursive_descriptor_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.encode.{name}"))
                .unwrap_or_else(|| panic!("std.encode.{name} semantic contract"))
        };
        let schema_record = entry("SchemaRecord");
        assert_eq!(
            schema_record.final_shape,
            "semantic-alias-to-schema-generic-snapshot"
        );
        let schema_lifecycle = schema_record
            .lifecycle_abi
            .as_ref()
            .expect("SchemaRecord shared Schema lifecycle");
        assert_eq!(schema_lifecycle.carrier, "typed-arc");
        assert_eq!(
            schema_lifecycle.retain_symbol.as_deref(),
            Some("reml_std_encode_schema_retain_v1")
        );

        let type_ref = entry("TypeRef");
        assert!(type_ref.final_shape.contains("recursive-type-descriptor"));
        assert!(type_ref
            .invariant_contract
            .contains("list/map/reference/object/enum"));
        assert!(type_ref.construction_contract.contains("raw String"));
        let type_ref_lifecycle = type_ref
            .lifecycle_abi
            .as_ref()
            .expect("TypeRef record lifecycle");
        assert_eq!(type_ref_lifecycle.carrier, "refcounted-runtime-record");
        assert_eq!(type_ref_lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
        assert_eq!(
            type_ref_lifecycle.release_symbol.as_deref(),
            Some("dec_ref")
        );
    }

    #[test]
    fn retired_vec_has_no_type_semantics_entry() {
        let catalog = type_semantic_contract_catalog();
        assert!(!catalog
            .entries
            .iter()
            .any(|entry| entry.api_id == "CURRENT-collections-type:Vec"));
    }

    #[test]
    fn platform_process_types_distinguish_nominal_values_from_unique_handles() {
        let catalog = type_semantic_contract_catalog();
        let find = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == name)
                .expect("platform process type semantics")
        };
        let pid = find("std.platform.ProcessId");
        assert_eq!(pid.final_shape, "opaque-process-id-newtype");
        assert!(pid.ownership_contract.contains("copy可能"));
        let status = find("std.platform.ExitStatus");
        assert_eq!(status.final_shape, "opaque-exit-status");
        assert!(status.lifecycle_abi.is_none());
        let handle = find("std.platform.ProcessHandle");
        let lifecycle = handle
            .lifecycle_abi
            .as_ref()
            .expect("ProcessHandle lifecycle");
        assert_eq!(lifecycle.carrier, "unique-owned-handle");
        assert_eq!(lifecycle.clone_strategy, "forbidden");
        assert!(lifecycle.retain_symbol.is_none());
        assert_eq!(
            lifecycle.release_symbol.as_deref(),
            Some("reml_std_platform_process_handle_drop_v1")
        );
    }

    #[test]
    fn text_builder_is_a_unique_owned_mutable_handle() {
        let catalog = type_semantic_contract_catalog();
        let builder = catalog
            .entries
            .iter()
            .find(|entry| entry.canonical_name == "std.text.TextBuilder")
            .expect("TextBuilder semantic contract");
        assert_eq!(builder.final_shape, "opaque-unique-owned-mutable-handle");
        assert_eq!(builder.decision_maturity, "implementation-verified-f2");
        assert!(builder.ownership_contract.contains("暗黙copy/cloneは禁止"));
        assert!(builder.lifecycle_contract.contains("finishはownerを消費"));
        assert!(builder
            .failure_contract
            .contains("ownership.unique.use_after_move"));
        let lifecycle = builder
            .lifecycle_abi
            .as_ref()
            .expect("TextBuilder lifecycle ABI");
        assert_eq!(lifecycle.carrier, "unique-owned-handle");
        assert_eq!(lifecycle.clone_strategy, "forbidden");
        assert!(lifecycle.retain_symbol.is_none());
        assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
        assert_eq!(lifecycle.backend_lowering_status, "connected-p13-006-f2");
    }

    #[test]
    fn text_pattern_is_an_owned_closed_sum_with_two_constructors() {
        let catalog = type_semantic_contract_catalog();
        let pattern = catalog
            .entries
            .iter()
            .find(|entry| entry.canonical_name == "std.text.TextPattern")
            .expect("TextPattern semantic contract");
        assert_eq!(pattern.final_shape, "two-constructor-owned-closed-sum");
        assert_eq!(
            pattern.decision_maturity,
            "implementation-verified-f3-provider-residual"
        );
        assert!(pattern.ownership_contract.contains("入力の寿命から独立"));
        assert!(pattern.lifecycle_contract.contains("nested String"));
        assert!(pattern.failure_contract.contains("未知tag"));
        assert!(pattern.availability_contract.contains("P50までunsupported"));
        assert!(pattern.lifecycle_abi.is_none());
    }

    #[test]
    fn unicode_error_has_four_projected_fields_and_seven_kinds() {
        let catalog = type_semantic_contract_catalog();
        let error = catalog
            .entries
            .iter()
            .find(|entry| entry.canonical_name == "std.text.UnicodeError")
            .expect("UnicodeError semantic contract");
        assert_eq!(
            error.final_shape,
            "operation-generated-nominal-readonly-four-field-record"
        );
        assert!(error.public_field_contract.contains("4 field"));
        assert!(error.failure_contract.contains("internal cause"));
        assert!(error
            .compatibility_contract
            .contains("source/Spanを公開fieldへ昇格しない"));
        let kind = catalog
            .entries
            .iter()
            .find(|entry| entry.canonical_name == "std.text.UnicodeErrorKind")
            .expect("UnicodeErrorKind semantic contract");
        assert_eq!(
            kind.final_shape,
            "seven-constructor-closed-sum-explicit-tags"
        );
        assert!(kind.construction_contract.contains("tag 0..6"));
        assert!(kind.failure_contract.contains("未知tag"));
    }

    #[test]
    fn four_math_types_keep_construction_authority_separate_from_owner_graphs() {
        let catalog = type_semantic_contract_catalog();
        let find = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == name)
                .expect("math type semantic contract")
        };
        let histogram = find("std.math.Histogram");
        assert_eq!(
            histogram.final_shape,
            "frontend-only-opaque-nominal-identity"
        );
        assert_eq!(
            histogram.decision_maturity,
            "type-contract-verified-runtime-unsupported"
        );
        assert!(histogram.lifecycle_abi.is_none());

        let bucket = find("std.math.HistogramBucket");
        assert_eq!(
            bucket.final_shape,
            "user-constructible-readonly-three-field-record"
        );
        assert!(bucket
            .ownership_contract
            .contains("入力bucket/Listをborrow"));

        for name in ["std.math.HistogramBucketState", "std.math.LinearModel"] {
            let output = find(name);
            assert_eq!(
                output.final_shape,
                "operation-generated-nominal-readonly-three-field-record"
            );
            let lifecycle = output.lifecycle_abi.as_ref().expect("math ARC lifecycle");
            assert_eq!(lifecycle.carrier, "typed-arc");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
            assert_eq!(lifecycle.backend_lowering_status, "connected-p13-007-m2");
        }
    }

    #[test]
    fn tools_test_types_and_syntax_dtos_preserve_their_declared_semantics() {
        let catalog = type_semantic_contract_catalog();
        for api_id in [
            "CURRENT-tools-type:ParserCase",
            "CURRENT-tools-type:ParserErrorExpectation",
            "CURRENT-tools-type:ParserExpectation",
            "CURRENT-tools-type:ParserGoldenCase",
            "CURRENT-tools-type:TestAt",
            "CURRENT-tools-type:TestMatcher",
        ] {
            let entry = catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .expect("Tools test type semantics");
            assert_eq!(entry.decision_maturity, "implementation-verified");
            let lifecycle = entry.lifecycle_abi.as_ref().expect("generic ARC lifecycle");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
        }
        for api_id in [
            "P10B-tools-type:DeriveModel",
            "P10B-tools-type:LspCapabilities",
        ] {
            let entry = catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .expect("Tools syntax DTO semantics");
            assert_eq!(entry.final_shape, "opaque-immutable-dto");
            assert_eq!(entry.decision_maturity, "implementation-verified");
        }
    }

    #[test]
    fn channel_codec_and_endpoint_preserve_their_staged_migration() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .expect("channel codec/endpoint semantics")
        };
        let codec = entry("CURRENT-concurrency-type:Codec");
        assert_eq!(codec.final_shape, "opaque-codec-pair");
        assert_eq!(
            codec.decision_maturity,
            "staged-compatibility-runtime-unsupported"
        );
        assert!(codec.construction_contract.contains("identity"));
        assert!(codec.compatibility_contract.contains("M4"));

        for api_id in [
            "CURRENT-concurrency-type:DslSender",
            "CURRENT-concurrency-type:DslReceiver",
        ] {
            let endpoint = entry(api_id);
            assert_eq!(
                endpoint.decision_maturity,
                "type-contract-verified-runtime-unsupported"
            );
            assert!(matches!(
                &endpoint.source_declaration,
                SurfaceDeclaration::Type(declaration)
                    if matches!(&declaration.declaration, super::super::TypeDeclarationKind::Opaque { .. })
            ));
            assert!(endpoint.availability_contract.contains("Unsupported"));
        }
    }

    #[test]
    fn parse_limits_keeps_typed_arc_retain_release_and_backend_state() {
        let catalog = type_semantic_contract_catalog();
        let entry = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:ParseLimits")
            .expect("ParseLimits semantic contract");
        let lifecycle = entry
            .lifecycle_abi
            .as_ref()
            .expect("lifecycle ABI contract");
        assert_eq!(lifecycle.carrier, "typed-arc");
        assert_eq!(
            lifecycle.retain_symbol.as_deref(),
            Some("reml_std_parse_parse_limits_retain_v1")
        );
        assert_eq!(
            lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_parse_limits_release_v1")
        );
        assert_eq!(lifecycle.backend_lowering_status, "connected-verified");
    }

    #[test]
    fn recovery_lifecycles_keep_closed_sums_and_typed_arc_ownership() {
        let catalog = type_semantic_contract_catalog();
        let mode_entry = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:RecoveryMode")
            .expect("RecoveryMode semantic contract");
        assert_eq!(mode_entry.final_shape, "closed-sum");
        assert_eq!(mode_entry.decision_maturity, "implementation-verified");
        assert!(mode_entry
            .construction_contract
            .contains("唯一の公開factory"));
        assert!(mode_entry
            .compatibility_contract
            .contains("公開constructor aliasは追加せず"));
        let mode = mode_entry
            .lifecycle_abi
            .as_ref()
            .expect("RecoveryMode lifecycle ABI");
        assert_eq!(mode.retain_symbol.as_deref(), Some("inc_ref"));
        assert_eq!(mode.release_symbol.as_deref(), Some("dec_ref"));

        let profile_entry = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:RecoveryProfile")
            .expect("RecoveryProfile semantic contract");
        assert_eq!(profile_entry.final_shape, "opaque-immutable-config");
        assert_eq!(profile_entry.decision_maturity, "implementation-verified");
        assert!(profile_entry
            .public_field_contract
            .contains("未承認getterを契約へ先取りしない"));
        assert!(profile_entry
            .failure_contract
            .contains("P50-parse-portable-std-test-only-015"));
        let profile = profile_entry
            .lifecycle_abi
            .as_ref()
            .expect("RecoveryProfile lifecycle ABI");
        assert_eq!(
            profile.retain_symbol.as_deref(),
            Some("reml_std_parse_recovery_profile_retain_v1")
        );
        assert_eq!(
            profile.release_symbol.as_deref(),
            Some("reml_std_parse_recovery_profile_release_v1")
        );
    }

    #[test]
    fn precedence_builder_keeps_persistent_semantics_and_typed_arc_ownership() {
        let catalog = type_semantic_contract_catalog();
        let entry = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:PrecedenceBuilder")
            .expect("PrecedenceBuilder semantic contract");
        assert_eq!(entry.final_shape, "opaque-persistent-builder");
        assert_eq!(entry.decision_maturity, "implementation-verified");
        assert!(entry.invariant_contract.contains("複数分岐・複数build"));
        assert!(entry.ownership_contract.contains("configure callback"));
        assert!(entry
            .failure_contract
            .contains("P50-parse-portable-std-test-only-012"));
        let lifecycle = entry
            .lifecycle_abi
            .as_ref()
            .expect("lifecycle ABI contract");
        assert_eq!(lifecycle.carrier, "typed-arc");
        assert_eq!(
            lifecycle.retain_symbol.as_deref(),
            Some("reml_std_parse_precedence_builder_retain_v1")
        );
        assert_eq!(
            lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_precedence_builder_release_v1")
        );
    }

    #[test]
    fn streaming_config_and_outcome_keep_shared_carriers_and_linear_extraction() {
        let catalog = type_semantic_contract_catalog();
        let config = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:StreamingConfig")
            .expect("StreamingConfig semantic contract");
        assert_eq!(config.final_shape, "opaque-immutable-config");
        assert_eq!(config.decision_maturity, "implementation-verified");
        assert!(config.invariant_contract.contains("v2はwindow"));
        assert!(config.public_field_contract.contains("未承認getter"));
        let config_lifecycle = config.lifecycle_abi.as_ref().expect("config lifecycle ABI");
        assert_eq!(
            config_lifecycle.retain_symbol.as_deref(),
            Some("reml_std_parse_stream_config_retain_v1")
        );
        assert_eq!(
            config_lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_stream_config_drop_v1")
        );

        let outcome = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:StreamOutcome")
            .expect("StreamOutcome semantic contract");
        assert_eq!(outcome.final_shape, "sealed-state-result");
        assert_eq!(outcome.decision_maturity, "implementation-verified");
        assert!(outcome.invariant_contract.contains("need_more"));
        assert!(outcome.ownership_contract.contains("一度だけtransfer"));
        let outcome_lifecycle = outcome
            .lifecycle_abi
            .as_ref()
            .expect("outcome lifecycle ABI");
        assert_eq!(
            outcome_lifecycle.retain_symbol.as_deref(),
            Some("reml_std_parse_stream_outcome_retain_v1")
        );
        assert_eq!(
            outcome_lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_stream_outcome_drop_v1")
        );
    }

    #[test]
    fn cst_node_and_output_keep_public_shapes_and_ownership() {
        let catalog = type_semantic_contract_catalog();
        let node = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:CstNode")
            .expect("CstNode semantic contract");
        assert_eq!(node.final_shape, "opaque-immutable-owned-node");
        assert_eq!(node.decision_maturity, "implementation-verified");
        assert!(node.ownership_contract.contains("独立して生存"));
        let lifecycle = node.lifecycle_abi.as_ref().expect("CstNode lifecycle ABI");
        assert_eq!(lifecycle.carrier, "typed-arc");
        assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
        assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));

        let output = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-parse-type:CstOutput")
            .expect("CstOutput semantic contract");
        assert_eq!(output.final_shape, "readonly-owned-record");
        assert_eq!(output.observed_shape, "record");
        assert_eq!(output.decision_maturity, "implementation-verified");
        assert!(output.public_field_contract.contains("ast: T"));
        assert!(output.public_field_contract.contains("cst: CstNode"));
        let output_lifecycle = output
            .lifecycle_abi
            .as_ref()
            .expect("CstOutput lifecycle ABI");
        assert_eq!(output_lifecycle.carrier, "typed-arc");
        assert_eq!(output_lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
        assert_eq!(output_lifecycle.release_symbol.as_deref(), Some("dec_ref"));
    }

    #[test]
    fn channel_metrics_preserves_label_options_handle_and_snapshot_semantics() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .expect("channel metrics semantic contract")
        };
        let channel_id = entry("CURRENT-concurrency-type:ChannelId");
        assert_eq!(channel_id.final_shape, "string-alias-channel-label");
        assert_eq!(channel_id.decision_maturity, "type-contract-verified");
        assert!(channel_id.invariant_contract.contains("resource identity"));

        let options = entry("CURRENT-concurrency-type:ChannelMetricOptions");
        assert_eq!(options.final_shape, "record-readonly");
        assert_eq!(options.decision_maturity, "type-contract-verified");
        assert!(options.invariant_contract.contains("4 field"));
        assert!(options
            .invariant_contract
            .contains("暗黙defaultを仮定しない"));

        let handle = entry("CURRENT-concurrency-type:ChannelMetricsHandle");
        assert_eq!(handle.final_shape, "opaque-resource-handle");
        assert_eq!(handle.decision_maturity, "implementation-verified");
        assert!(handle.ownership_contract.contains("暗黙copyは禁止"));
        assert!(handle.lifecycle_contract.contains("dropで購読を解除"));
        let lifecycle = handle
            .lifecycle_abi
            .as_ref()
            .expect("metrics lifecycle ABI");
        assert_eq!(lifecycle.carrier, "unique-owned-handle");
        assert_eq!(lifecycle.clone_strategy, "forbidden");
        assert!(lifecycle.retain_symbol.is_none());
        assert_eq!(
            lifecycle.release_symbol.as_deref(),
            Some("reml_std_concurrency_channel_metrics_drop_v1")
        );

        let sample = entry("CURRENT-concurrency-type:ChannelMetricsSample");
        assert_eq!(sample.final_shape, "record-readonly");
        assert_eq!(sample.decision_maturity, "implementation-verified");
        assert!(sample.construction_contract.contains("record literal"));
        assert!(sample.invariant_contract.contains("throughputは有限非負"));
        assert!(sample.invariant_contract.contains("Measurement<T>"));
    }

    #[test]
    fn process_config_and_error_keep_public_shapes_and_unresolved_providers() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .expect("process semantic contract")
        };

        let command = entry("CURRENT-platform-type:Command");
        assert_eq!(
            command.final_shape,
            "record-readonly-user-constructible-with-optional-stdio"
        );
        assert!(command.construction_contract.contains("record literal"));
        assert!(command.invariant_contract.contains("program/argv/env"));

        let options = entry("CURRENT-platform-type:SpawnOptions");
        assert_eq!(options.final_shape, "record-readonly-user-constructible");
        assert!(options.invariant_contract.contains("黙って無視しない"));

        let error = entry("CURRENT-platform-type:ProcessError");
        assert_eq!(error.final_shape, "nominal-readonly-error-record");
        assert!(error.construction_contract.contains("偽造できない"));

        let kind = entry("P12A-platform-type:ProcessErrorKind");
        assert_eq!(kind.final_shape, "closed-sum");
        assert_eq!(kind.decision_maturity, "implementation-verified");
        assert!(kind.compatibility_status.contains("gap-correction"));
    }

    #[test]
    fn daemon_environment_preserves_record_and_error_kind_contracts() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .expect("daemon/environment semantic contract")
        };

        let options = entry("CURRENT-platform-type:DaemonOptions");
        assert_eq!(options.final_shape, "record-readonly-user-constructible");
        assert!(options.compatibility_contract.contains("DaemonOptions"));
        assert!(!options.compatibility_contract.contains("DaemonConfig"));

        for api_id in [
            "CURRENT-platform-type:DaemonError",
            "CURRENT-platform-type:EnvError",
        ] {
            let error = entry(api_id);
            assert_eq!(error.final_shape, "nominal-readonly-error-record");
            assert!(error.construction_contract.contains("偽造できない"));
        }
        for api_id in [
            "P12A-platform-type:DaemonErrorKind",
            "P12A-platform-type:EnvErrorKind",
        ] {
            let kind = entry(api_id);
            assert_eq!(kind.final_shape, "closed-sum");
            assert_eq!(kind.decision_maturity, "implementation-verified");
            assert!(kind.compatibility_status.contains("gap-correction"));
        }
    }

    #[test]
    fn file_preserves_opaque_unique_ownership_and_unresolved_providers() {
        let catalog = type_semantic_contract_catalog();
        let file = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-io-type:File")
            .expect("File semantic contract");
        assert_eq!(file.final_shape, "opaque-resource-handle");
        assert_eq!(
            file.decision_maturity,
            "implementation-verified-function-provider-residual"
        );
        assert!(file.public_field_contract.contains("公開fieldなし"));
        assert!(file.ownership_contract.contains("暗黙copy/cloneは禁止"));
        assert!(file
            .lifecycle_contract
            .contains("最初のcloseまたはdropだけ"));
        assert!(file.availability_contract.contains("Unsupportedを維持"));
        assert!(matches!(
            &file.source_declaration,
            SurfaceDeclaration::Type(declaration)
                if matches!(&declaration.declaration, super::super::TypeDeclarationKind::Opaque { .. })
        ));
    }

    #[test]
    fn file_options_metadata_and_permissions_have_distinct_construction_authorities() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .unwrap_or_else(|| panic!("{api_id} semantic contract"))
        };

        let options = entry("CURRENT-io-type:FileOptions");
        assert_eq!(options.final_shape, "record-readonly-user-constructible");
        assert!(options.construction_contract.contains("record literal"));
        assert!(options.invariant_contract.contains("appendとtruncate"));

        let metadata = entry("CURRENT-io-type:FileMetadata");
        assert_eq!(metadata.final_shape, "nominal-readonly-snapshot-record");
        assert!(metadata.construction_contract.contains("偽造できない"));

        let permissions = entry("P12B-io-type:Permissions");
        assert_eq!(
            permissions.final_shape,
            "record-readonly-user-constructible"
        );
        assert_eq!(
            permissions.compatibility_status,
            "post-freeze-surface-gap-correction"
        );
        assert!(permissions.invariant_contract.contains("file-type bit"));
        assert!(permissions.invariant_contract.contains("silent ignore"));
    }

    #[test]
    fn io_error_preserves_public_records_and_closed_sums() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .unwrap_or_else(|| panic!("{api_id} semantic contract"))
        };

        let error = entry("CURRENT-io-type:IoError");
        assert_eq!(error.final_shape, "nominal-readonly-error-record");
        assert!(error.construction_contract.contains("偽造できない"));
        assert!(error
            .public_field_contract
            .contains("operation: Option<Str>"));
        assert!(error
            .public_field_contract
            .contains("capability: Option<CapabilityId>"));
        assert!(error.representation_stability.contains("IoContext"));

        let kind = entry("P12B-io-type:IoErrorKind");
        assert_eq!(kind.final_shape, "closed-sum");
        assert_eq!(kind.decision_maturity, "implementation-verified");
        assert!(kind.invariant_contract.contains("LimitExceeded"));
        assert!(kind.invariant_contract.contains("Closed"));
        assert!(kind.compatibility_status.contains("gap-correction"));
    }

    #[test]
    fn path_security_preserves_public_records_and_closed_sums() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .unwrap_or_else(|| panic!("{api_id} semantic contract"))
        };

        let policy = entry("CURRENT-path-type:SecurityPolicy");
        assert_eq!(policy.final_shape, "user-constructible-readonly-record");
        assert!(policy.public_field_contract.contains("allow_relative"));
        assert!(policy.compatibility_contract.contains("allow_traversal"));
        assert!(policy.invariant_contract.contains("parent component"));

        let error = entry("CURRENT-path-type:PathSecurityError");
        assert_eq!(error.final_shape, "nominal-readonly-error-record");
        assert!(error.construction_contract.contains("偽造できない"));
        assert!(error.public_field_contract.contains("reason: Str"));

        let kind = entry("P12C-path-type:PathSecurityErrorKind");
        assert_eq!(kind.final_shape, "closed-sum");
        assert_eq!(kind.decision_maturity, "implementation-verified");
        assert!(kind.compatibility_status.contains("gap-correction"));
    }

    #[test]
    fn timestamp_keeps_clock_domains_opaque() {
        let catalog = type_semantic_contract_catalog();
        let timestamp = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-time-type:Timestamp")
            .expect("Timestamp semantic contract");

        assert_eq!(timestamp.final_shape, "opaque-normalized-timestamp");
        assert_eq!(timestamp.decision_maturity, "implemented-and-verified");
        assert!(timestamp.invariant_contract.contains("wall-clock"));
        assert!(timestamp.invariant_contract.contains("monotonic"));
        assert!(timestamp.construction_contract.contains("record literal"));
        assert!(timestamp.failure_contract.contains("epoch 0"));
    }
    #[test]
    fn time_semantics_distinguish_public_information_from_availability() {
        let catalog = type_semantic_contract_catalog();
        for name in ["Duration", "Timezone", "TimeError", "TimeFormat"] {
            let entry = catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == format!("CURRENT-time-type:{name}"))
                .unwrap();
            assert!(entry.availability_contract.contains("unsupported"));
            assert!(entry.availability_contract.contains("not-audited"));
            assert_eq!(entry.decision_maturity, "implemented-and-verified");
            let abi = entry.lifecycle_abi.as_ref().unwrap();
            assert_eq!(abi.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(abi.release_symbol.as_deref(), Some("dec_ref"));
        }
    }

    #[test]
    fn first_eight_net_types_separate_construction_authority_from_unique_client_ownership() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.net.{name}"))
                .unwrap_or_else(|| panic!("std.net.{name} semantic contract"))
        };
        let client = entry("Client");
        assert_eq!(client.final_shape, "opaque-unique-owned-resource-handle");
        let lifecycle = client.lifecycle_abi.as_ref().expect("Client lifecycle ABI");
        assert_eq!(lifecycle.carrier, "unique-owned-handle");
        assert_eq!(lifecycle.clone_strategy, "forbidden");
        assert!(lifecycle.retain_symbol.is_none());
        assert_eq!(
            lifecycle.release_symbol.as_deref(),
            Some("reml_std_net_http_client_drop_v1")
        );

        let config = entry("ClientConfig");
        assert_eq!(config.final_shape, "record-readonly-user-constructible");
        assert!(config.construction_contract.contains("record literal"));
        for name in ["Datagram", "HttpError", "NetError"] {
            let record = entry(name);
            assert!(record
                .final_shape
                .contains("operation-generated-nominal-readonly"));
            assert!(record.construction_contract.contains("raw record literal"));
        }
        let kind = entry("NetErrorKind");
        assert!(kind.final_shape.contains("ten-variant-closed-sum"));
        assert!(kind.construction_contract.contains("tag 0..8"));
        assert!(kind
            .construction_contract
            .contains("CapabilityDenied(CapabilityCheckError)"));
        assert!(kind.ownership_contract.contains("38互換alias"));
    }

    #[test]
    fn second_eight_net_types_separate_public_shapes_from_foreign_ownership() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.net.{name}"))
                .unwrap_or_else(|| panic!("std.net.{name} semantic contract"))
        };
        for name in ["Request", "SocketAddr"] {
            assert_eq!(
                entry(name).final_shape,
                "record-readonly-user-constructible"
            );
        }
        assert!(entry("Response")
            .final_shape
            .contains("operation-generated"));
        let url = entry("Url");
        assert!(url.final_shape.contains("operation-generated-normalized"));
        assert!(url
            .public_field_contract
            .contains("scheme/authority/path/query/fragment"));
        for name in ["TcpListener", "TcpStream", "UdpSocket", "Url"] {
            let lifecycle = entry(name)
                .lifecycle_abi
                .as_ref()
                .expect("Net shared lifecycle");
            assert_eq!(lifecycle.carrier, "typed-arc");
            assert_eq!(lifecycle.clone_strategy, "retain");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
        }
        let shutdown = entry("ShutdownMode");
        assert!(shutdown.final_shape.contains("three-variant-closed-sum"));
        assert!(shutdown.invariant_contract.contains("Read=0"));
    }

    #[test]
    fn four_net_url_helper_types_separate_construction_authority_from_seven_field_shape() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.net.{name}"))
                .unwrap_or_else(|| panic!("std.net.{name} semantic contract"))
        };

        for name in ["UrlAuthority", "UrlError"] {
            let record = entry(name);
            assert!(record.final_shape.contains("operation-generated-nominal"));
            assert!(record.construction_contract.contains("raw record literal"));
            let lifecycle = record
                .lifecycle_abi
                .as_ref()
                .expect("nested record lifecycle");
            assert_eq!(lifecycle.carrier, "typed-arc");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
        }

        let kind = entry("UrlErrorKind");
        assert!(kind.final_shape.contains("nine-variant-closed-sum"));
        assert!(kind.invariant_contract.contains("InvalidScheme=0"));
        assert!(kind.invariant_contract.contains("InvalidEncoding=8"));

        let parts = entry("UrlParts");
        assert_eq!(parts.final_shape, "record-readonly-user-constructible");
        assert!(parts.public_field_contract.contains("7 field"));
        assert!(parts.ownership_contract.contains("call中だけborrow"));
        let fields = match &parts.source_declaration {
            SurfaceDeclaration::Type(declaration) => match &declaration.declaration {
                crate::stdlib::v3::TypeDeclarationKind::Record { fields } => fields,
                other => panic!("UrlParts record expected: {other:?}"),
            },
            other => panic!("UrlParts record expected: {other:?}"),
        };
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[0].name, "scheme");
        assert_eq!(fields[6].name, "fragment");
    }

    #[test]
    fn net_address_and_resolver_types_preserve_owners_and_construction_authority() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.net.{name}"))
                .unwrap_or_else(|| panic!("std.net.{name} semantic contract"))
        };
        for name in ["IpAddress", "AddressError", "ResolveError"] {
            assert_eq!(
                entry(name).final_shape,
                "operation-generated-shared-owner-opaque"
            );
        }
        for name in ["SocketAddress", "ResolveOptions"] {
            assert_eq!(
                entry(name).final_shape,
                "record-readonly-user-constructible"
            );
        }
        for name in [
            "IpAddress",
            "SocketAddress",
            "AddressError",
            "ResolveOptions",
            "ResolveError",
        ] {
            let lifecycle = entry(name).lifecycle_abi.as_ref().expect("lifecycle ABI");
            assert_eq!(lifecycle.carrier, "typed-arc");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
        }
    }

    #[test]
    fn concurrency_and_reference_types_preserve_payloads_and_construction_authority() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.concurrency.{name}"))
                .unwrap_or_else(|| panic!("std.concurrency.{name} semantic contract"))
        };
        for name in [
            "AdaptiveStrategy",
            "AsyncError",
            "AsyncErrorKind",
            "AsyncStream",
            "BackpressurePolicy",
            "CpuQuota",
            "CpuQuotaNormalized",
            "ErrorPropagationPolicy",
            "AsyncErrorLink",
            "AsyncErrorOrigin",
            "RetryPolicy",
            "BackoffStrategy",
        ] {
            assert_eq!(entry(name).decision_wave, "P13-existing-type-closure");
        }
        assert!(entry("AsyncError")
            .public_field_contract
            .contains("5 field"));
        assert!(entry("AsyncErrorLink")
            .construction_contract
            .contains("raw record literal"));
        assert!(entry("AsyncErrorOrigin")
            .invariant_contract
            .contains("Capability/External"));
        assert!(entry("ErrorPropagationPolicy")
            .final_shape
            .contains("payload"));
        assert!(entry("RetryPolicy")
            .construction_contract
            .contains("record literal"));
        assert!(entry("BackpressurePolicy")
            .invariant_contract
            .contains("DropNewest"));
        assert!(entry("AsyncStream")
            .construction_contract
            .contains("null stub"));
    }

    #[test]
    fn eight_concurrency_plan_resource_and_future_types_preserve_authority_and_invariants() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.concurrency.{name}"))
                .unwrap_or_else(|| panic!("std.concurrency.{name} semantic contract"))
        };
        assert_eq!(
            entry("ExecutionPlan").final_shape,
            "record-readonly-user-constructible"
        );
        assert!(entry("ExecutionPlanDigest")
            .final_shape
            .contains("snapshot-alias"));
        assert!(entry("ExecutionStrategy")
            .invariant_contract
            .contains("tag 0..2"));
        assert!(entry("Future")
            .invariant_contract
            .contains("stable unsupported"));
        assert!(entry("MemoryLimit")
            .ownership_contract
            .contains("ResourceLimitSet"));
        assert!(entry("MemoryLimitResolved")
            .construction_contract
            .contains("raw literal"));
        assert!(entry("ResourceLimitError")
            .invariant_contract
            .contains("Str縮退"));
        assert!(entry("ResourceLimitSet")
            .invariant_contract
            .contains("3 field"));
    }

    #[test]
    fn seven_concurrency_task_scope_and_scheduler_types_preserve_consume_and_borrow_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.concurrency.{name}"))
                .unwrap_or_else(|| panic!("std.concurrency.{name} semantic contract"))
        };
        for name in [
            "RestartStrategy",
            "SchedulerHandle",
            "SchedulingPolicy",
            "StreamBatch",
            "Task",
            "TaskScope",
            "TaskScopeOptions",
        ] {
            assert_eq!(entry(name).decision_wave, "P13-existing-type-closure");
        }
        assert!(entry("SchedulerHandle").final_shape.contains("registered"));
        assert!(entry("SchedulingPolicy")
            .invariant_contract
            .contains("Explicit=1"));
        assert!(entry("RestartStrategy")
            .invariant_contract
            .contains("within > 0"));
        assert!(entry("StreamBatch")
            .ownership_contract
            .contains("元stream drop後"));
        assert!(entry("Task").final_shape.contains("unique-consumable"));
        assert!(entry("TaskScope")
            .ownership_contract
            .contains("terminal state"));
        assert!(entry("TaskScopeOptions")
            .construction_contract
            .contains("nominal record literal"));
    }

    #[test]
    fn first_eight_interop_types_and_error_kind_preserve_alias_shapes_and_owner_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.interop.c.{name}"))
                .unwrap_or_else(|| panic!("std.interop.c.{name} semantic contract"))
        };

        for name in [
            "ConstPtr",
            "FfiArgs",
            "FfiCapability",
            "FfiError",
            "FfiErrorKind",
            "FfiFnSig",
            "FfiLibrary",
            "FfiRawFn",
            "FfiType",
        ] {
            let semantic = entry(name);
            assert_eq!(semantic.decision_wave, "P13-existing-type-closure");
            assert_eq!(semantic.decision_maturity, "provider-owner-verified");
        }

        assert!(entry("ConstPtr").final_shape.contains("nonowning"));
        assert!(entry("ConstPtr").lifecycle_abi.is_none());
        let ffi_args = entry("FfiArgs");
        assert_eq!(ffi_args.final_shape, "semantic-alias-to-span-u8");
        assert!(ffi_args.lifecycle_abi.is_none());
        let args_target = match &ffi_args.source_declaration {
            SurfaceDeclaration::Type(declaration) => match &declaration.declaration {
                crate::stdlib::v3::TypeDeclarationKind::Alias { target } => target,
                other => panic!("FfiArgs alias expected: {other:?}"),
            },
            other => panic!("FfiArgs type expected: {other:?}"),
        };
        assert!(matches!(
            args_target,
            crate::stdlib::signature::TypeExpr::Named { path, arguments }
                if path == "Span"
                    && matches!(arguments.as_slice(), [crate::stdlib::signature::TypeExpr::Named { path, arguments }] if path == "UInt8" && arguments.is_empty())
        ));

        let ffi_error = entry("FfiError");
        let error_fields = match &ffi_error.source_declaration {
            SurfaceDeclaration::Type(declaration) => match &declaration.declaration {
                crate::stdlib::v3::TypeDeclarationKind::Record { fields } => fields,
                other => panic!("FfiError record expected: {other:?}"),
            },
            other => panic!("FfiError type expected: {other:?}"),
        };
        assert_eq!(
            error_fields
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [
                ("kind", 0),
                ("message", 1),
                ("library_path", 2),
                ("symbol_name", 3)
            ]
        );

        let error_kind = entry("FfiErrorKind");
        let error_constructors = match &error_kind.source_declaration {
            SurfaceDeclaration::Type(declaration) => match &declaration.declaration {
                crate::stdlib::v3::TypeDeclarationKind::Sum { constructors } => constructors,
                other => panic!("FfiErrorKind sum expected: {other:?}"),
            },
            other => panic!("FfiErrorKind type expected: {other:?}"),
        };
        assert_eq!(error_constructors.len(), 9);
        let interop = crate::stdlib::v3::interop_declarations_catalog::catalog_contract();
        for (name, tag) in [
            ("LibraryNotFound", 0),
            ("SymbolNotFound", 1),
            ("InvalidSignature", 2),
            ("InvalidArgument", 3),
            ("NullReturn", 4),
            ("OwnershipViolation", 5),
            ("UnsupportedPlatform", 6),
            ("CallFailed", 7),
            ("PermissionDenied", 8),
        ] {
            let constructor_path = format!("FfiErrorKind::{name}");
            let variant = interop
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == constructor_path)
                .unwrap();
            let SurfaceDeclaration::Constructor(constructor) = &variant.declaration else {
                panic!("{constructor_path} はコンストラクターである");
            };
            assert_eq!(constructor.explicit_tag, Some(tag), "{constructor_path}");
            assert!(constructor.parameters.is_empty(), "{constructor_path}");
        }
        assert_eq!(
            error_kind.lifecycle_abi.as_ref().unwrap().carrier,
            "typed-arc"
        );

        for name in ["FfiCapability", "FfiError", "FfiFnSig", "FfiLibrary"] {
            let lifecycle = entry(name).lifecycle_abi.as_ref().unwrap();
            assert_eq!(lifecycle.carrier, "refcounted-runtime-record");
            assert_eq!(lifecycle.retain_symbol.as_deref(), Some("inc_ref"));
            assert_eq!(lifecycle.release_symbol.as_deref(), Some("dec_ref"));
            assert_eq!(lifecycle.backend_lowering_status, "connected-p13-024-e3");
        }
        assert_eq!(
            entry("FfiRawFn").lifecycle_abi.as_ref().unwrap().carrier,
            "refcounted-runtime-closure"
        );
        assert_eq!(
            entry("FfiType").lifecycle_abi.as_ref().unwrap().carrier,
            "typed-arc"
        );
        assert_eq!(
            entry("FfiType")
                .lifecycle_abi
                .as_ref()
                .unwrap()
                .backend_lowering_status,
            "connected-p13-024-e3"
        );
        assert!(entry("FfiRawFn").ownership_contract.contains("FfiLibrary"));
        assert!(entry("FfiType").final_shape.contains("recursive"));
    }

    #[test]
    fn second_eight_interop_types_preserve_safe_dsl_and_raw_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |name: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.canonical_name == format!("std.interop.c.{name}"))
                .unwrap_or_else(|| panic!("std.interop.c.{name} semantic contract"))
        };
        for name in [
            "FfiValue",
            "FfiWrapSpec",
            "FfiWrappedFn",
            "ForeignFunction",
            "LibraryHandle",
            "MutPtr",
            "NonNullPtr",
            "Ownership",
        ] {
            assert_eq!(entry(name).decision_wave, "P13-existing-type-closure");
            assert_eq!(
                entry(name).decision_maturity,
                "provider-owner-verified-p13-025-e3"
            );
        }
        assert_eq!(entry("FfiValue").final_shape, "semantic-alias-to-span-u8");
        assert!(entry("FfiWrapSpec")
            .public_field_contract
            .contains("ownership_mode"));
        assert_eq!(
            entry("FfiWrappedFn")
                .lifecycle_abi
                .as_ref()
                .unwrap()
                .carrier,
            "refcounted-runtime-closure"
        );
        for name in [
            "FfiWrapSpec",
            "FfiWrappedFn",
            "ForeignFunction",
            "LibraryHandle",
        ] {
            assert_eq!(
                entry(name)
                    .lifecycle_abi
                    .as_ref()
                    .unwrap()
                    .backend_lowering_status,
                "connected-p13-025-e3"
            );
        }
        assert!(entry("ForeignFunction").final_shape.contains("ffi-raw-fn"));
        assert!(entry("LibraryHandle").final_shape.contains("ffi-library"));
        assert!(entry("MutPtr").final_shape.contains("mutable"));
        assert!(entry("NonNullPtr")
            .invariant_contract
            .contains("address != 0"));
        let ownership = entry("Ownership");
        assert!(ownership.invariant_contract.contains("tag 0..2"));
        assert!(ownership.invariant_contract.contains("Pinned"));
        assert!(ownership.lifecycle_abi.is_none());
    }

    #[test]
    fn interop_ptr_is_nullable_nonowning_and_opaque() {
        let catalog = type_semantic_contract_catalog();
        let ptr = catalog
            .entries
            .iter()
            .find(|entry| entry.api_id == "CURRENT-interop-type:Ptr")
            .expect("Ptr semantic contract");
        assert_eq!(
            ptr.final_shape,
            "opaque-nonowning-immutable-nullable-raw-pointer-token"
        );
        assert_eq!(
            ptr.decision_maturity,
            "provider-owner-lowering-verified-p13-026-e3"
        );
        assert!(ptr.public_field_contract.contains("公開fieldなし"));
        assert!(ptr.ownership_contract.contains("retain/releaseしない"));
        assert!(ptr.lifecycle_contract.contains("dropはno-op"));
        assert!(ptr
            .invariant_contract
            .contains("nullをOptionと同一視しない"));
        assert!(ptr.lifecycle_abi.is_none());
        assert!(
            format!("{:?}", ptr.source_declaration).contains("runtime/src/runtime/unsafe_ops.rs")
        );
    }

    #[test]
    fn five_platform_signal_types_preserve_alias_record_and_nominal_error_boundaries() {
        let catalog = type_semantic_contract_catalog();
        let entry = |api_id: &str| {
            catalog
                .entries
                .iter()
                .find(|entry| entry.api_id == api_id)
                .unwrap_or_else(|| panic!("{api_id} semantic contract"))
        };
        let signal = entry("CURRENT-platform-type:Signal");
        assert_eq!(signal.final_shape, "semantic-transparent-alias-to-int");
        assert!(signal.lifecycle_abi.is_none());
        let info = entry("CURRENT-platform-type:SignalInfo");
        assert!(info
            .public_field_contract
            .contains("sender: Option<ProcessId>"));
        let detail = entry("CURRENT-platform-type:SignalDetail");
        assert!(detail.public_field_contract.contains("timestamp/payload"));
        assert!(detail.ownership_contract.contains("Timestamp/Json"));
        let error = entry("CURRENT-platform-type:SignalError");
        assert_eq!(error.final_shape, "nominal-readonly-two-field-signal-error");
        assert!(error.invariant_contract.contains("private診断metadata"));
        for record in [info, detail, error] {
            let lifecycle = record.lifecycle_abi.as_ref().expect("record lifecycle");
            assert_eq!(lifecycle.carrier, "refcounted-runtime-record");
            assert_eq!(lifecycle.backend_lowering_status, "connected-p13-027-e3");
        }
        let kind = entry("P13-platform-type:SignalErrorKind");
        assert_eq!(kind.final_shape, "owned-nullary-five-case-closed-sum");
        assert!(kind.invariant_contract.contains("tag 0..4"));
        assert!(kind.lifecycle_abi.is_none());
    }
}
