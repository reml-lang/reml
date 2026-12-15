//! `reml-official-math` package contract.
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

pub const PACKAGE_ID: &str = "reml-official-math";
pub const PACKAGE_NAMESPACE: &str = "official.math";
pub const ABI_VARIANT: &str = "reml-official-math-0.1-v1";

const SPEC_OWNER: &str = "libraries/plugins/math/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_math.rs";
const SCOPE: &str = "P50-math-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.math.array.broadcast",
    "official.math.correlation",
    "official.math.map",
    "official.math.mean",
    "official.math.quantile",
    "official.math.reduce",
    "official.math.variance",
];
const SHAPE_ERRORS: &[&str] = &[
    "RankMismatch",
    "DimensionMismatch",
    "ElementCountMismatch",
    "LimitExceeded",
];
const STATS_ERRORS: &[&str] = &[
    "EmptyInput",
    "InvalidProbability",
    "NonFiniteInput",
    "ZeroVariance",
    "InsufficientData",
    "CallbackFailure",
    "LimitExceeded",
    "InvalidShape",
    "NumericalInstability",
    "LengthMismatch",
];
const QUANTILE_METHODS: &[&str] = &["Lower", "Higher", "Nearest", "Midpoint", "Linear"];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        generic_record("Array", &["T"], array_fields()),
        alias_type("ArrayView", &["T"], named("Array", vec![var("T")])),
        sum_type("ShapeError", SHAPE_ERRORS),
        record_type("StatsOptions", stats_options_fields()),
        sum_type("StatsError", STATS_ERRORS),
        sum_type("QuantileMethod", QUANTILE_METHODS),
        generic_record("Reducer", &["T", "U"], reducer_fields()),
        record_type("VarianceOptions", variance_options_fields()),
    ]);
    surfaces.extend(enum_constructors("ShapeError", SHAPE_ERRORS));
    surfaces.extend(enum_constructors("StatsError", STATS_ERRORS));
    surfaces.extend(enum_constructors("QuantileMethod", QUANTILE_METHODS));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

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
                "compiler/analysis/src/typeck/driver.rs::apply_official_math_package_contract"
                    .into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().map(|path| artifact_abi(path)).collect(),
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "official.math.array.broadcast" => Some("reml_official_math_array_broadcast_v1"),
        "official.math.correlation" => Some("reml_official_math_correlation_v1"),
        "official.math.map" => Some("reml_official_math_map_v1"),
        "official.math.mean" => Some("reml_official_math_mean_v1"),
        "official.math.quantile" => Some("reml_official_math_quantile_v1"),
        "official.math.reduce" => Some("reml_official_math_reduce_v1"),
        "official.math.variance" => Some("reml_official_math_variance_v1"),
        _ => None,
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
}
fn uint() -> TypeExpr {
    named("UInt", Vec::new())
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Value,
        SurfaceDeclaration::ValueIdentity,
    )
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
        catalog_family: "official-math".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC_OWNER.into(),
    }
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

fn fields(entries: Vec<(&str, TypeExpr)>) -> Vec<RecordField> {
    entries
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect()
}

fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, &[], TypeDeclarationKind::Record { fields })
}
fn generic_record(
    name: &str,
    parameters: &[&str],
    fields: Vec<RecordField>,
) -> SurfaceCatalogEntry {
    type_surface(name, parameters, TypeDeclarationKind::Record { fields })
}
fn alias_type(name: &str, parameters: &[&str], target: TypeExpr) -> SurfaceCatalogEntry {
    type_surface(name, parameters, TypeDeclarationKind::Alias { target })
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

fn array_fields() -> Vec<RecordField> {
    fields(vec![
        ("shape", named("List", vec![uint()])),
        ("values", named("List", vec![var("T")])),
    ])
}
fn stats_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("ignore_nan", TypeExpr::primitive(PrimitiveType::Bool)),
        ("min_count", uint()),
    ])
}
fn variance_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("ignore_nan", TypeExpr::primitive(PrimitiveType::Bool)),
        ("min_count", uint()),
        ("delta_degrees", uint()),
    ])
}
fn reducer_fields() -> Vec<RecordField> {
    fields(vec![
        ("initial", var("U")),
        (
            "step",
            TypeExpr::Function {
                parameters: vec![var("U"), var("T")],
                result: Box::new(named(
                    "Result",
                    vec![var("U"), named("StatsError", Vec::new())],
                )),
                effects: EffectSet::default(),
            },
        ),
    ])
}

fn signature(path: &str) -> Signature {
    let array = |name| named("ArrayView", vec![var(name)]);
    let result = |ok, err| named("Result", vec![ok, err]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let tp = |name: &str, constraints: &[&str]| TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|item| (*item).into()).collect(),
    };
    let (type_parameters, parameters, output) = match path {
        "official.math.array.broadcast" => (
            vec![tp("T", &["Number"])],
            vec![
                parameter("left", array("T")),
                parameter("right", array("T")),
            ],
            result(
                named("Tuple", vec![array("T"), array("T")]),
                named("ShapeError", Vec::new()),
            ),
        ),
        "official.math.correlation" => (
            vec![tp("T", &["Float"])],
            vec![
                parameter("left", array("T")),
                parameter("right", array("T")),
                parameter("options", named("StatsOptions", Vec::new())),
            ],
            result(var("T"), named("StatsError", Vec::new())),
        ),
        "official.math.map" => (
            vec![tp("T", &[]), tp("U", &[])],
            vec![
                parameter("values", array("T")),
                parameter(
                    "f",
                    TypeExpr::Function {
                        parameters: vec![var("T")],
                        result: Box::new(var("U")),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            result(
                named("Array", vec![var("U")]),
                named("StatsError", Vec::new()),
            ),
        ),
        "official.math.mean" => (
            vec![tp("T", &["Float"])],
            vec![
                parameter("values", array("T")),
                parameter("options", named("StatsOptions", Vec::new())),
            ],
            result(var("T"), named("StatsError", Vec::new())),
        ),
        "official.math.quantile" => (
            vec![tp("T", &["Float"])],
            vec![
                parameter("values", array("T")),
                parameter("probability", var("T")),
                parameter("method", named("QuantileMethod", Vec::new())),
            ],
            result(var("T"), named("StatsError", Vec::new())),
        ),
        "official.math.reduce" => (
            vec![tp("T", &[]), tp("U", &[])],
            vec![
                parameter("values", array("T")),
                parameter("reducer", named("Reducer", vec![var("T"), var("U")])),
            ],
            result(var("U"), named("StatsError", Vec::new())),
        ),
        "official.math.variance" => (
            vec![tp("T", &["Float"])],
            vec![
                parameter("values", array("T")),
                parameter("options", named("VarianceOptions", Vec::new())),
            ],
            result(var("T"), named("StatsError", Vec::new())),
        ),
        _ => unreachable!("fixed official.math path"),
    };
    Signature {
        id: path.into(),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: match path {
                "official.math.array.broadcast" | "official.math.correlation" => vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ][..parameters_len(path)]
                    .to_vec(),
                "official.math.quantile" => {
                    vec![Ownership::Borrowed, Ownership::Copy, Ownership::Copy]
                }
                _ => vec![Ownership::Borrowed; parameters_len(path)],
            },
            result: Ownership::Owned,
        },
    }
}

fn parameters_len(path: &str) -> usize {
    match path {
        "official.math.correlation" | "official.math.quantile" => 3,
        _ => 2,
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-official-math artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-MATH".into(),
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
            engines: vec![
                supported(Engine::Frontend, SPEC_OWNER), supported(Engine::DirectRuntime, RUNTIME_OWNER),
                supported(Engine::LlvmAot, "compiler/backend/llvm/src/builtin_api_routes.rs"),
                not_audited(Engine::Jit), not_audited(Engine::Interpreter), not_audited(Engine::Wasm),
            ],
            targets: vec![
                TargetAvailability { target: "macos-arm64".into(), availability: AvailabilityEvidence {
                    status: Availability::Supported, reason: "in-process conformance provider staticlib fixture".into(),
                    owner: "PKG-OFFICIAL-MATH".into(), evidence: vec![RUNTIME_OWNER.into()],
                    reopen_condition: "native providerまたはABIが変化する".into(),
                }},
                TargetAvailability { target: "other".into(), availability: AvailabilityEvidence {
                    status: Availability::NotAudited, reason: "macOS arm64証拠を他targetへ外挿しない".into(),
                    owner: SCOPE.into(), evidence: Vec::new(), reopen_condition: "target固有fixtureを追加する".into(),
                }},
            ],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy { fixtures: vec![RUNTIME_OWNER.into()], required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot], owner: SCOPE.into() },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol".into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let parameters = (0..parameters_len(path))
        .map(|index| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            ownership: Ownership::Borrowed,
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
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.math path")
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
    fn math_package_defines_seven_values_eight_types_and_19_constructors_outside_core() {
        let contract = catalog_contract();
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 7);
        assert_eq!(count(StdlibCategory::Type), 8);
        assert_eq!(count(StdlibCategory::Constructor), 19);
        assert_eq!(contract.execution.len(), 7);
        assert_eq!(contract.artifact_abis.len(), 7);
    }

    #[test]
    fn checked_in_package_artifact_preserves_identity() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-math.json"
        ))
        .expect("official math artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        assert_eq!(value["values"].as_array().map(Vec::len), Some(7));
        assert_eq!(value["types"].as_array().map(Vec::len), Some(8));
        assert_eq!(
            value["constructorCount"]
                .as_u64()
                .map(|count| count as usize),
            Some(
                catalog_contract()
                    .surfaces
                    .iter()
                    .filter(|surface| surface.category == StdlibCategory::Constructor)
                    .count()
            ),
        );
    }

    #[test]
    fn signatures_distinguish_shape_errors_from_statistics_errors() {
        assert_eq!(
            signature("official.math.array.broadcast").result,
            named(
                "Result",
                vec![
                    named(
                        "Tuple",
                        vec![
                            named("ArrayView", vec![var("T")]),
                            named("ArrayView", vec![var("T")])
                        ]
                    ),
                    named("ShapeError", Vec::new()),
                ],
            )
        );
        assert_eq!(
            signature("official.math.map").result,
            named(
                "Result",
                vec![
                    named("Array", vec![var("U")]),
                    named("StatsError", Vec::new()),
                ],
            )
        );
    }
}
