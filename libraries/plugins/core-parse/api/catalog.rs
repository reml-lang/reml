//! `reml-official-parse` package contract.
//!
//! This surface is separate from the core standard library and enabled only when the package artifact resolves.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration, ConstructorTagPolicy,
    ExecutionContractV3, ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RecordField, RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry,
    SurfaceDeclaration, SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-parse";
pub const PACKAGE_NAMESPACE: &str = "official.parse";
pub const ABI_VARIANT: &str = "reml-official-parse-0.1-v1";
const SPEC_OWNER: &str = "libraries/std/parse/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_parse.rs";
const SCOPE: &str = "P50-parse-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.parse.tooling.concrete_tree",
    "official.parse.tooling.diagnostics",
    "official.parse.tooling.encode_publish_diagnostics",
    "official.parse.tooling.parse_document",
    "official.parse.tooling.source_map",
    "official.parse.tooling.update",
];

pub(crate) fn canonical_value_path(id: reml_api_ids::StdApiId) -> Option<&'static str> {
    VALUES
        .iter()
        .copied()
        .find(|path| reml_api_ids::StdApiId::from_canonical_path(path) == id)
}
const ERRORS: &[&str] = &[
    "InvalidDocument",
    "InvalidChangeSet",
    "StaleSnapshot",
    "LimitExceeded",
    "ParserFailure",
    "DescriptorMismatch",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        opaque_type("ToolingParse", &["T"]),
        opaque_type("ConcreteSyntaxTree", &[]),
        opaque_type("SourceMap", &[]),
        record_type(
            "SourceDocument",
            vec![
                field("source_id", named("Str", vec![]), 0),
                field("text", named("Str", vec![]), 1),
                field("version", int(), 2),
            ],
        ),
        record_type(
            "ToolingParseOptions",
            vec![
                field("max_bytes", int(), 0),
                field("max_diagnostics", int(), 1),
                field("max_nodes", int(), 2),
                field(
                    "preserve_trivia",
                    TypeExpr::primitive(PrimitiveType::Bool),
                    3,
                ),
            ],
        ),
        record_type(
            "TextChange",
            vec![
                field("end_byte", int(), 0),
                field("expected_version", int(), 1),
                field("replacement", named("Str", vec![]), 2),
                field("start_byte", int(), 3),
            ],
        ),
        sum_type("ToolingError", ERRORS),
    ]);
    surfaces.extend(enum_constructors("ToolingError", ERRORS));
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if matches!(
                surface.category,
                StdlibCategory::Value | StdlibCategory::Constructor
            ) {
                FrontendBinding::Generated
            } else {
                FrontendBinding::None
            },
            registration_phase: match surface.category {
                StdlibCategory::Type => RegistrationPhase::StdlibType,
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
                _ => RegistrationPhase::DependentValue,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver.rs::apply_official_parse_package_contract"
                    .into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().map(|path| artifact_abi(path)).collect(),
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "official.parse.tooling.concrete_tree" => {
            Some("reml_official_parse_tooling_concrete_tree_v1")
        }
        "official.parse.tooling.diagnostics" => Some("reml_official_parse_tooling_diagnostics_v1"),
        "official.parse.tooling.encode_publish_diagnostics" => {
            Some("reml_official_parse_tooling_encode_publish_diagnostics_v1")
        }
        "official.parse.tooling.parse_document" => {
            Some("reml_official_parse_tooling_parse_document_v1")
        }
        "official.parse.tooling.source_map" => Some("reml_official_parse_tooling_source_map_v1"),
        "official.parse.tooling.update" => Some("reml_official_parse_tooling_update_v1"),
        _ => None,
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
}
fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}
fn surface(
    path: &str,
    category: StdlibCategory,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Experimental,
        namespace: PACKAGE_NAMESPACE.into(),
        catalog_family: "official-parse".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC_OWNER.into(),
    }
}
fn value_surface(path: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Value,
        SurfaceDeclaration::ValueIdentity,
    )
}
fn type_surface(
    name: &str,
    parameters: &[&str],
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    surface(
        name,
        StdlibCategory::Type,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            declaration,
        }),
    )
}
fn opaque_type(name: &str, parameters: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        parameters,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("packages/{PACKAGE_ID}:{name}"),
        },
    )
}
fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, &[], TypeDeclarationKind::Record { fields })
}
fn sum_type(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        &[],
        TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{name}::{variant}"),
                    )
                })
                .collect(),
        },
    )
}
fn enum_constructors(owner: &str, variants: &[&str]) -> Vec<SurfaceCatalogEntry> {
    variants
        .iter()
        .enumerate()
        .map(|(tag, variant)| {
            let path = format!("{owner}::{variant}");
            let mut entry = surface(
                &path,
                StdlibCategory::Constructor,
                SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
            );
            entry.namespace = format!("{PACKAGE_NAMESPACE}.{owner}");
            entry
        })
        .collect()
}

fn signature(path: &str) -> Signature {
    let tp = TypeParameter {
        name: "T".into(),
        constraints: Vec::new(),
    };
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let snapshot = named("ToolingParse", vec![var("T")]);
    let result = |ok| named("Result", vec![ok, named("ToolingError", vec![])]);
    let (parameters, output, ownership) = match path {
        "official.parse.tooling.concrete_tree" => (
            vec![parameter("result", snapshot)],
            named("ConcreteSyntaxTree", vec![]),
            vec![Ownership::Borrowed],
        ),
        "official.parse.tooling.diagnostics" => (
            vec![parameter("result", snapshot)],
            named("List", vec![named("Diagnostic", vec![])]),
            vec![Ownership::Borrowed],
        ),
        "official.parse.tooling.encode_publish_diagnostics" => (
            vec![
                parameter("snapshot", snapshot),
                parameter(
                    "additional",
                    named("List", vec![named("LspDiagnostic", vec![])]),
                ),
                parameter(
                    "related_documents",
                    named("List", vec![named("SourceDocument", vec![])]),
                ),
            ],
            result(named("Str", vec![])),
            vec![Ownership::Borrowed; 3],
        ),
        "official.parse.tooling.parse_document" => (
            vec![
                parameter("parser", named("Parser", vec![var("T")])),
                parameter("document", named("SourceDocument", vec![])),
                parameter("options", named("ToolingParseOptions", vec![])),
            ],
            result(snapshot),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.parse.tooling.source_map" => (
            vec![parameter("result", snapshot)],
            named("SourceMap", vec![]),
            vec![Ownership::Borrowed],
        ),
        "official.parse.tooling.update" => (
            vec![
                parameter("previous", snapshot.clone()),
                parameter("changes", named("List", vec![named("TextChange", vec![])])),
            ],
            result(snapshot),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed official.parse path"),
    };
    Signature {
        id: format!("p50-official-parse-v1:{path}"),
        type_parameters: vec![tp],
        parameters,
        result: output,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-official-parse artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-PARSE".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "package ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このpackage sliceでは未監査".into(),
            owner: SCOPE.into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine/target fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative { abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")) },
        availability: AvailabilityContract {
            engines: vec![supported(Engine::Frontend, SPEC_OWNER), supported(Engine::DirectRuntime, RUNTIME_OWNER), supported(Engine::LlvmAot, "compiler/backend/llvm/src/builtin_api_routes.rs"), not_audited(Engine::Jit), not_audited(Engine::Interpreter), EngineAvailability { engine: Engine::Wasm, availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.parse.unsupported_target".into(), owner: "PKG-OFFICIAL-PARSE".into(), evidence: Vec::new(), reopen_condition: "compatible Wasm package provider and fixture are added".into() } }],
            targets: vec![TargetAvailability { target: "macos-arm64".into(), availability: AvailabilityEvidence { status: Availability::Supported, reason: "deterministic in-process conformance provider".into(), owner: "PKG-OFFICIAL-PARSE".into(), evidence: vec![RUNTIME_OWNER.into()], reopen_condition: "native provider or ABI changes".into() } }, TargetAvailability { target: "wasm32-*".into(), availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.parse.unsupported_target".into(), owner: "PKG-OFFICIAL-PARSE".into(), evidence: Vec::new(), reopen_condition: "Wasm provider is implemented".into() } }, TargetAvailability { target: "other".into(), availability: AvailabilityEvidence { status: Availability::NotAudited, reason: "macOS arm64 evidence is not extrapolated".into(), owner: SCOPE.into(), evidence: Vec::new(), reopen_condition: "target-specific fixture is added".into() } }],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy { fixtures: vec![RUNTIME_OWNER.into()], required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot], owner: SCOPE.into() },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol".into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let logical = match path {
        "official.parse.tooling.parse_document"
        | "official.parse.tooling.encode_publish_diagnostics" => 3,
        "official.parse.tooling.update" => 2,
        _ => 1,
    };
    let mut parameters = (0..logical)
        .map(|index| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_official_parse_value_v1".into(),
            },
            ownership: Ownership::Borrowed,
        })
        .collect::<Vec<_>>();
    parameters.push(AbiParameter {
        name: "descriptor_bundle".into(),
        ty: AbiType::Pointer {
            mutable: false,
            pointee: "reml_official_parse_descriptor_bundle_v1".into(),
        },
        ownership: Ownership::Borrowed,
    });
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_official_parse_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.parse path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: RUNTIME_OWNER.into(),
            implementation_hook: Some(format!("{PACKAGE_ID}@0.1.0")),
        }],
        runtime_owner: RUNTIME_OWNER.into(),
        native_owner: format!("package-artifact:{PACKAGE_ID}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_parse_defines_six_values_seven_types_and_six_constructors_outside_core() {
        let contract = catalog_contract();
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 6);
        assert_eq!(count(StdlibCategory::Type), 7);
        assert_eq!(count(StdlibCategory::Constructor), 6);
        assert_eq!(contract.execution.len(), 6);
        assert_eq!(contract.artifact_abis.len(), 6);
    }
    #[test]
    fn all_routes_require_descriptor_bundle() {
        for abi in catalog_contract().artifact_abis {
            let AbiShape::Explicit { parameters, .. } = abi.shape else {
                panic!("explicit ABI")
            };
            assert_eq!(
                parameters.last().map(|p| p.name.as_str()),
                Some("descriptor_bundle")
            );
        }
    }
    #[test]
    fn checked_in_artifact_and_result_corrections_are_stable() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-parse.json"
        ))
        .expect("official parse artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        assert_eq!(value["values"].as_array().map(Vec::len), Some(6));
        assert_eq!(value["types"].as_array().map(Vec::len), Some(7));
        for path in [
            "official.parse.tooling.parse_document",
            "official.parse.tooling.update",
        ] {
            assert!(
                matches!(signature(path).result, TypeExpr::Named { ref path, .. } if path == "Result")
            );
        }
    }
}
