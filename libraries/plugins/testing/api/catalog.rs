//! `reml-official-testing` package contract.
//!
//! This surface is registered only when the package artifact resolves and stays outside the core standard library.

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
    SurfaceDeclaration, SurfaceKey, TraitAssociatedType, TypeDeclaration, TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-testing";
pub const PACKAGE_NAMESPACE: &str = "official.testing";
pub const ABI_VARIANT: &str = "reml-official-testing-0.1-v1";
const SPEC_OWNER: &str = "libraries/plugins/testing/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_testing.rs";
const CASE_RUNTIME_OWNER: &str = "runtime/src/official_testing/property_cases.rs";
const DOCTEST_RUNTIME_OWNER: &str = "runtime/src/official_testing/doctest_cases.rs";
const SCOPE: &str = "P50-testing-tooling-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.testing.benchmark.benchmark",
    "official.testing.doctest.discover",
    "official.testing.doctest.run",
    "official.testing.doctest.run_cases",
    "official.testing.fuzz.target",
    "official.testing.property.property",
    "official.testing.property.property_with_shrink",
    "official.testing.property.run",
    "official.testing.property.run_cases",
    "official.testing.snapshot.assert_snapshot",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        trait_type("Arbitrary"),
        trait_type("Snapshot"),
        record_type(
            "BenchmarkContext",
            vec![
                field("warmup_iterations", usize_ty(), 0),
                field("sample_iterations", usize_ty(), 1),
                field("sample_time_limit", named("Duration", vec![]), 2),
            ],
        ),
        record_type(
            "Benchmark",
            vec![
                field("name", named("Str", vec![]), 0),
                field("warmup_iterations", usize_ty(), 1),
                field("sample_iterations", usize_ty(), 2),
                field("samples", named("List", vec![named("Duration", vec![])]), 3),
            ],
        ),
        record_type(
            "DocTest",
            vec![
                field("path", named("Path", vec![]), 0),
                field("name", named("Str", vec![]), 1),
                field("source", named("Str", vec![]), 2),
                field("line", usize_ty(), 3),
            ],
        ),
        opaque_type("FuzzTarget"),
        opaque_type("PropertyTest"),
        record_type(
            "PropertyOptions",
            vec![
                field("seed", named("UInt", vec![]), 0),
                field("cases", usize_ty(), 1),
                field("max_shrinks", usize_ty(), 2),
                field("size_limit", usize_ty(), 3),
            ],
        ),
        record_type(
            "PropertyReport",
            vec![
                field("seed", named("UInt", vec![]), 0),
                field("cases_run", usize_ty(), 1),
                field("shrinks_run", usize_ty(), 2),
                field(
                    "failure",
                    named(
                        "Option",
                        vec![named("official.testing.TestFailure", vec![])],
                    ),
                    3,
                ),
            ],
        ),
        record_type(
            "official.testing.CasePolicy",
            vec![
                field("id_prefix", named("Str", vec![]), 0),
                field("selected_ids", option(list("Str")), 1),
                field("case_limit", usize_ty(), 2),
                field("retries", usize_ty(), 3),
            ],
        ),
        record_type(
            "official.testing.CaseReport",
            vec![
                field("seed", named("UInt", vec![]), 0),
                field("cases", list("official.testing.CaseResult"), 1),
                field(
                    "error",
                    option(named("official.testing.TestFailure", vec![])),
                    2,
                ),
            ],
        ),
        record_type(
            "official.testing.CaseResult",
            vec![
                field("id", named("Str", vec![]), 0),
                field("name", named("Str", vec![]), 1),
                field("status", named("TestCaseStatus", vec![]), 2),
                field("reason", option(named("Str", vec![])), 3),
                field("attempts", list("official.testing.CaseAttempt"), 4),
            ],
        ),
        record_type(
            "official.testing.CaseAttempt",
            vec![
                field("attempt", usize_ty(), 0),
                field("status", named("TestCaseStatus", vec![]), 1),
                field("seed", named("UInt", vec![]), 2),
                field(
                    "failure",
                    option(named("official.testing.TestFailure", vec![])),
                    3,
                ),
                field(
                    "counterexample",
                    option(named("official.testing.Counterexample", vec![])),
                    4,
                ),
            ],
        ),
        record_type(
            "official.testing.Counterexample",
            vec![
                field("original", option(named("Str", vec![])), 0),
                field("shrunk", option(named("Str", vec![])), 1),
                field("shrink_attempts", usize_ty(), 2),
                field("evidence_error", option(named("Str", vec![])), 3),
            ],
        ),
        sum_type("SnapshotPolicy", &["Check", "Update"]),
        record_type(
            "official.testing.TestFailure",
            vec![
                field("code", named("Str", vec![]), 0),
                field("message", named("Str", vec![]), 1),
                field(
                    "diagnostic",
                    named("Option", vec![named("Diagnostic", vec![])]),
                    2,
                ),
            ],
        ),
        record_type(
            "official.testing.TestOptions",
            vec![
                field("seed", named("UInt", vec![]), 0),
                field("case_limit", usize_ty(), 1),
                field("output_byte_limit", usize_ty(), 2),
                field("deadline", named("Deadline", vec![]), 3),
            ],
        ),
        record_type(
            "official.testing.TestReport",
            vec![
                field("discovered", usize_ty(), 0),
                field("passed", usize_ty(), 1),
                field("failed", usize_ty(), 2),
                field(
                    "failures",
                    named("List", vec![named("official.testing.TestFailure", vec![])]),
                    3,
                ),
            ],
        ),
    ]);
    surfaces.extend(enum_constructors("SnapshotPolicy", &["Check", "Update"]));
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
                "compiler/analysis/src/typeck/driver.rs::apply_official_testing_package_contract"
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
        "official.testing.benchmark.benchmark" => Some("reml_official_testing_benchmark_v1"),
        "official.testing.doctest.discover" => Some("reml_official_testing_doctest_discover_v1"),
        "official.testing.doctest.run" => Some("reml_official_testing_doctest_run_v1"),
        "official.testing.doctest.run_cases" => Some("reml_official_testing_doctest_run_cases_v1"),
        "official.testing.fuzz.target" => Some("reml_official_testing_fuzz_target_v1"),
        "official.testing.property.property" => Some("reml_official_testing_property_v1"),
        "official.testing.property.property_with_shrink" => {
            Some("reml_official_testing_property_with_shrink_v1")
        }
        "official.testing.property.run" => Some("reml_official_testing_property_run_v1"),
        "official.testing.property.run_cases" => {
            Some("reml_official_testing_property_run_cases_v1")
        }
        "official.testing.snapshot.assert_snapshot" => {
            Some("reml_official_testing_assert_snapshot_v1")
        }
        _ => None,
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn option(ty: TypeExpr) -> TypeExpr {
    named("Option", vec![ty])
}
fn list(path: &str) -> TypeExpr {
    named("List", vec![named(path, vec![])])
}
fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
}
fn usize_ty() -> TypeExpr {
    named("USize", vec![])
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
        catalog_family: "official-testing".into(),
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
fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    surface(
        name,
        StdlibCategory::Type,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
    )
}
fn trait_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Trait {
            associated_types: Vec::<TraitAssociatedType>::new(),
            methods: Vec::new(),
        },
    )
}
fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("packages/{PACKAGE_ID}:{name}"),
        },
    )
}
fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}
fn sum_type(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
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
fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}
fn tp(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|v| (*v).into()).collect(),
    }
}
fn callback(input: TypeExpr) -> TypeExpr {
    TypeExpr::Function {
        parameters: vec![input],
        result: Box::new(named(
            "Result",
            vec![
                TypeExpr::primitive(PrimitiveType::Unit),
                named("official.testing.TestFailure", vec![]),
            ],
        )),
        effects: EffectSet::default(),
    }
}
fn effects(values: &[&str]) -> EffectSet {
    EffectSet {
        effects: values.iter().map(|v| (*v).into()).collect(),
        open_row: None,
    }
}

fn signature(path: &str) -> Signature {
    let (type_parameters, parameters, result, effect_names, ownership) = match path {
        "official.testing.benchmark.benchmark" => (
            vec![],
            vec![
                parameter("name", named("Str", vec![])),
                parameter("context", named("BenchmarkContext", vec![])),
                parameter(
                    "run",
                    TypeExpr::Function {
                        parameters: vec![named("BenchmarkContext", vec![])],
                        result: Box::new(TypeExpr::primitive(PrimitiveType::Unit)),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            named(
                "Result",
                vec![
                    named("Benchmark", vec![]),
                    named("official.testing.TestFailure", vec![]),
                ],
            ),
            vec!["test"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.testing.doctest.discover" => (
            vec![],
            vec![
                parameter("paths", named("List", vec![named("Path", vec![])])),
                parameter("options", named("official.testing.TestOptions", vec![])),
            ],
            named(
                "Result",
                vec![
                    named("List", vec![named("DocTest", vec![])]),
                    named("official.testing.TestFailure", vec![]),
                ],
            ),
            vec!["io"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.testing.doctest.run" => (
            vec![],
            vec![
                parameter("tests", named("List", vec![named("DocTest", vec![])])),
                parameter("options", named("official.testing.TestOptions", vec![])),
            ],
            named("official.testing.TestReport", vec![]),
            vec!["test"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.testing.doctest.run_cases" => (
            vec![],
            vec![
                parameter("tests", list("DocTest")),
                parameter("options", named("official.testing.TestOptions", vec![])),
                parameter("policy", named("official.testing.CasePolicy", vec![])),
                parameter(
                    "evaluate",
                    TypeExpr::Function {
                        parameters: vec![named("DocTest", vec![])],
                        result: Box::new(named(
                            "Result",
                            vec![
                                named("Str", vec![]),
                                named("official.testing.TestFailure", vec![]),
                            ],
                        )),
                        effects: EffectSet {
                            effects: Vec::new(),
                            open_row: Some("e".into()),
                        },
                    },
                ),
            ],
            named("official.testing.CaseReport", vec![]),
            vec!["test"],
            vec![Ownership::Borrowed; 4],
        ),
        "official.testing.fuzz.target" => (
            vec![tp("Input", &["Arbitrary"])],
            vec![
                parameter("name", named("Str", vec![])),
                parameter("check", callback(var("Input"))),
            ],
            named("FuzzTarget", vec![]),
            vec![],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.testing.property.property" => (
            vec![tp("T", &[])],
            vec![
                parameter("name", named("Str", vec![])),
                parameter("generator", named("Generator", vec![var("T")])),
                parameter("check", callback(var("T"))),
            ],
            named("PropertyTest", vec![]),
            vec![],
            vec![Ownership::Borrowed, Ownership::Owned, Ownership::Borrowed],
        ),
        "official.testing.property.property_with_shrink" => (
            vec![tp("T", &[])],
            vec![
                parameter("name", named("Str", vec![])),
                parameter("generator", named("Generator", vec![var("T")])),
                parameter("check", callback(var("T"))),
                parameter(
                    "shrink",
                    TypeExpr::Function {
                        parameters: vec![var("T")],
                        result: Box::new(named("List", vec![var("T")])),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            named("PropertyTest", vec![]),
            vec![],
            vec![
                Ownership::Borrowed,
                Ownership::Owned,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.testing.property.run" => (
            vec![],
            vec![
                parameter("test", named("PropertyTest", vec![])),
                parameter("options", named("PropertyOptions", vec![])),
            ],
            named("PropertyReport", vec![]),
            vec!["test"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.testing.property.run_cases" => (
            vec![],
            vec![
                parameter("test", named("PropertyTest", vec![])),
                parameter("options", named("PropertyOptions", vec![])),
                parameter("policy", named("official.testing.CasePolicy", vec![])),
            ],
            named("official.testing.CaseReport", vec![]),
            vec!["test"],
            vec![Ownership::Borrowed; 3],
        ),
        "official.testing.snapshot.assert_snapshot" => (
            vec![tp("T", &["Snapshot"])],
            vec![
                parameter("name", named("Str", vec![])),
                parameter("value", var("T")),
                parameter("policy", named("SnapshotPolicy", vec![])),
            ],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("official.testing.TestFailure", vec![]),
                ],
            ),
            vec!["io"],
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
        ),
        _ => unreachable!("fixed official.testing path"),
    };
    Signature {
        id: format!("p50-official-testing-v1:{path}"),
        type_parameters,
        parameters,
        result,
        effects: EffectSet {
            open_row: (path == "official.testing.doctest.run_cases").then(|| "e".into()),
            ..effects(&effect_names)
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let runtime_owner = runtime_owner(path);
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-official-testing artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-TESTING".into(),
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
            engines: vec![supported(Engine::Frontend, SPEC_OWNER), supported(Engine::DirectRuntime, runtime_owner), supported(Engine::LlvmAot, "compiler/backend/llvm/src/builtin_api_routes.rs"), not_audited(Engine::Jit), not_audited(Engine::Interpreter), EngineAvailability { engine: Engine::Wasm, availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.testing.unsupported_target".into(), owner: "PKG-OFFICIAL-TESTING".into(), evidence: Vec::new(), reopen_condition: "compatible Wasm package provider and fixture are added".into() } }],
            targets: vec![TargetAvailability { target: "macos-arm64".into(), availability: AvailabilityEvidence { status: Availability::Supported, reason: "bounded deterministic conformance provider".into(), owner: "PKG-OFFICIAL-TESTING".into(), evidence: vec![runtime_owner.into()], reopen_condition: "native provider or ABI changes".into() } }, TargetAvailability { target: "wasm32-*".into(), availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.testing.unsupported_target".into(), owner: "PKG-OFFICIAL-TESTING".into(), evidence: Vec::new(), reopen_condition: "Wasm provider is implemented".into() } }, TargetAvailability { target: "other".into(), availability: AvailabilityEvidence { status: Availability::NotAudited, reason: "macOS arm64 evidence is not extrapolated".into(), owner: SCOPE.into(), evidence: Vec::new(), reopen_condition: "target-specific fixture is added".into() } }],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy { fixtures: vec![runtime_owner.into()], required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot], owner: SCOPE.into() },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol".into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let runtime_owner = runtime_owner(path);
    let parameters = signature(path)
        .ownership
        .parameters
        .into_iter()
        .enumerate()
        .map(|(index, ownership)| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_official_testing_value_v1".into(),
            },
            // ABI v1 used a borrowed pointer for the copyable SnapshotPolicy.
            ownership: if ownership == Ownership::Copy {
                Ownership::Borrowed
            } else {
                ownership
            },
        })
        .collect();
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
                pointee: "reml_official_testing_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.testing path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: runtime_owner.into(),
            implementation_hook: Some(format!("{PACKAGE_ID}@0.1.0")),
        }],
        runtime_owner: runtime_owner.into(),
        native_owner: format!("package-artifact:{PACKAGE_ID}"),
    }
}

fn runtime_owner(path: &str) -> &'static str {
    match path {
        "official.testing.doctest.run_cases" => DOCTEST_RUNTIME_OWNER,
        "official.testing.property.property_with_shrink"
        | "official.testing.property.run_cases" => CASE_RUNTIME_OWNER,
        _ => RUNTIME_OWNER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_testing_defines_versioned_values_and_case_report_types() {
        let contract = catalog_contract();
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 10);
        assert_eq!(count(StdlibCategory::Type), 18);
        assert_eq!(count(StdlibCategory::Constructor), 2);
        assert_eq!(contract.execution.len(), 10);
        assert_eq!(contract.artifact_abis.len(), 10);
    }
    #[test]
    fn signatures_omit_defaults_and_preserve_callback_and_artifact_identity() {
        assert_eq!(
            signature("official.testing.doctest.run").parameters.len(),
            2
        );
        assert_eq!(
            signature("official.testing.snapshot.assert_snapshot")
                .parameters
                .len(),
            3
        );
        assert_eq!(
            signature("official.testing.property.property")
                .ownership
                .parameters[1],
            Ownership::Owned
        );
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-testing.json"
        ))
        .expect("official testing artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        let artifact_types = value["types"]
            .as_array()
            .expect("official testing artifact types")
            .iter()
            .map(|entry| {
                entry["canonicalPath"]
                    .as_str()
                    .expect("canonical type path")
            })
            .collect::<std::collections::BTreeSet<_>>();
        let contract = catalog_contract();
        let catalog_types = contract
            .surfaces
            .iter()
            .filter(|entry| entry.category == StdlibCategory::Type)
            .map(|entry| entry.canonical_path.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(artifact_types, catalog_types);
    }
}
