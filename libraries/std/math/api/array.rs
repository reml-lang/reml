//! `std.math.array` の宣言。形を持つ配列の変換と集計。

use super::*;
use crate::stdlib::*;

const MODULE: &str = "std.math.array";
const SPEC: &str = "libraries/std/math/array.md";
const RUNTIME: &str = "libraries/std/numeric/src/array.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/std_math_array.reml";

/// 公開操作とランタイムのシンボル。
const OPERATIONS: &[(&str, &str)] = &[
    (
        "std.math.array.broadcast",
        "reml_std_math_array_broadcast_v1",
    ),
    (
        "std.math.array.correlation",
        "reml_std_math_array_correlation_v1",
    ),
    ("std.math.array.map", "reml_std_math_array_map_v1"),
    ("std.math.array.mean", "reml_std_math_array_mean_v1"),
    ("std.math.array.quantile", "reml_std_math_array_quantile_v1"),
    ("std.math.array.reduce", "reml_std_math_array_reduce_v1"),
    ("std.math.array.variance", "reml_std_math_array_variance_v1"),
];

/// 欄を持たない構成子だけの型。タグは並び順に0から付ける。
const SUMS: &[(&str, &[&str])] = &[
    (
        "ShapeError",
        &[
            "RankMismatch",
            "DimensionMismatch",
            "ElementCountMismatch",
            "LimitExceeded",
        ],
    ),
    (
        "StatsError",
        &[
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
        ],
    ),
    (
        "QuantileMethod",
        &["Lower", "Higher", "Nearest", "Midpoint", "Linear"],
    ),
];

fn values() -> impl Iterator<Item = &'static str> {
    OPERATIONS.iter().map(|(path, _)| *path)
}

/// `std.math.array` の、欄を持たない構成子のタグ。
pub fn math_array_constructor_tag(owner: &str, variant: &str) -> Option<usize> {
    let (_, variants) = SUMS.iter().find(|(name, _)| *name == owner)?;
    variants.iter().position(|name| *name == variant)
}

pub fn catalog_contract() -> StdlibContractV3 {
    let bool = || TypeExpr::primitive(PrimitiveType::Bool);
    let mut surfaces = vec![
        record_type(
            "NdArray",
            &["T"],
            vec![
                ("shape", TypeExpr::named("List", vec![named("UInt")])),
                ("values", TypeExpr::named("List", vec![var("T")])),
            ],
        ),
        record_type(
            "StatsOptions",
            &[],
            vec![("ignore_nan", bool()), ("min_count", named("UInt"))],
        ),
        record_type(
            "VarianceOptions",
            &[],
            vec![
                ("ignore_nan", bool()),
                ("min_count", named("UInt")),
                ("delta_degrees", named("UInt")),
            ],
        ),
        record_type(
            "Reducer",
            &["T", "U"],
            vec![
                ("initial", var("U")),
                (
                    "step",
                    TypeExpr::Function {
                        parameters: vec![var("U"), var("T")],
                        result: Box::new(stats_result(var("U"))),
                        effects: EffectSet::default(),
                    },
                ),
            ],
        ),
    ];
    for (owner, variants) in SUMS {
        let path = |variant: &str| format!("{owner}::{variant}");
        surfaces.push(type_surface(
            owner,
            &[],
            TypeDeclarationKind::Sum {
                constructors: variants
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(StdlibCategory::Constructor, &path(variant))
                    })
                    .collect(),
            },
        ));
        surfaces.extend(variants.iter().enumerate().map(|(tag, variant)| {
            surface(
                &path(variant),
                StdlibCategory::Constructor,
                SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
            )
        }));
    }
    surfaces.extend(values().map(|path| {
        surface(
            path,
            StdlibCategory::Value,
            SurfaceDeclaration::ValueIdentity,
        )
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value {
                FrontendBinding::Generated
            } else {
                FrontendBinding::None
            },
            registration_phase: match surface.category {
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
                StdlibCategory::Value => RegistrationPhase::DependentValue,
                _ => RegistrationPhase::StdlibType,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_math_array".into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = values().map(execution).collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = OPERATIONS
        .iter()
        .map(|(path, symbol)| abi(path, symbol))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn stats_result(value: TypeExpr) -> TypeExpr {
    TypeExpr::named("Result", vec![value, named("StatsError")])
}

fn signature(path: &str) -> Signature {
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let floats = || TypeExpr::named("NdArray", vec![float()]);
    let (type_parameters, parameters, result) = match path {
        "std.math.array.broadcast" => (
            vec![parameter("T")],
            vec![p("left", array("T")), p("right", array("T"))],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("Tuple", vec![array("T"), array("T")]),
                    named("ShapeError"),
                ],
            ),
        ),
        "std.math.array.correlation" => (
            Vec::new(),
            vec![
                p("left", floats()),
                p("right", floats()),
                p("options", named("StatsOptions")),
            ],
            stats_result(float()),
        ),
        "std.math.array.map" => (
            vec![parameter("T"), parameter("U")],
            vec![
                p("values", array("T")),
                p(
                    "f",
                    TypeExpr::Function {
                        parameters: vec![var("T")],
                        result: Box::new(var("U")),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            stats_result(array("U")),
        ),
        "std.math.array.mean" => (
            Vec::new(),
            vec![p("values", floats()), p("options", named("StatsOptions"))],
            stats_result(float()),
        ),
        "std.math.array.quantile" => (
            Vec::new(),
            vec![
                p("values", floats()),
                p("probability", float()),
                p("method", named("QuantileMethod")),
            ],
            stats_result(float()),
        ),
        "std.math.array.reduce" => (
            vec![parameter("T"), parameter("U")],
            vec![
                p("values", array("T")),
                p(
                    "reducer",
                    TypeExpr::named("Reducer", vec![var("T"), var("U")]),
                ),
            ],
            stats_result(var("U")),
        ),
        "std.math.array.variance" => (
            Vec::new(),
            vec![
                p("values", floats()),
                p("options", named("VarianceOptions")),
            ],
            stats_result(float()),
        ),
        _ => unreachable!("std.math.array の固定した操作"),
    };
    Signature {
        id: path.into(),
        type_parameters,
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result,
        effects: EffectSet::default(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "ランタイムの実装または対象環境が変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let unchecked = "配列の操作は LLVM AOT だけで確かめている";
    let wasm = "Wasm のランタイムに配列の実装がない";
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: abi_key(path),
        },
        availability: AvailabilityContract {
            engines: vec![
                engine(
                    Engine::Frontend,
                    Availability::Supported,
                    "契約から署名を登録する",
                    &["compiler/frontend/tests/typeck_std_math_array.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムが配列の形を確かめて計算する",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "実行ファイルの出力で確かめた",
                    &[FIXTURE],
                ),
                engine(Engine::Jit, Availability::NotAudited, unchecked, &[]),
                engine(
                    Engine::Interpreter,
                    Availability::NotAudited,
                    unchecked,
                    &[],
                ),
                engine(Engine::Wasm, Availability::Unsupported, wasm, &[]),
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: evidence(
                        Availability::Supported,
                        "macOS arm64 で確かめた",
                        &[FIXTURE],
                    ),
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: evidence(Availability::Unsupported, wasm, &[]),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), FIXTURE.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/math.rs".into(),
    }
}

fn abi_key(path: &str) -> AbiKey {
    AbiKey::new(format!("abi:std:math:value:{path}"))
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let value = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let parameters = signature(path)
        .parameters
        .into_iter()
        .map(|parameter| AbiParameter {
            name: parameter.name,
            ty: value(),
            ownership: Ownership::Borrowed,
        })
        .collect();
    ArtifactAbiContractV3 {
        abi_key: abi_key(path),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: value(),
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-math-array-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

fn record_type(
    name: &str,
    parameters: &[&str],
    fields: Vec<(&str, TypeExpr)>,
) -> SurfaceCatalogEntry {
    let fields = fields
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect();
    type_surface(name, parameters, TypeDeclarationKind::Record { fields })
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
            type_parameters: parameters.iter().map(|name| parameter(name)).collect(),
            declaration,
        }),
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
        namespace: MODULE.into(),
        catalog_family: "math".into(),
        subfamily: Some("array".into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}
fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}
fn primitive(kind: PrimitiveType) -> TypeExpr {
    TypeExpr::primitive(kind)
}
fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
}
fn array(element: &str) -> TypeExpr {
    TypeExpr::named("NdArray", vec![var(element)])
}
fn parameter(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}
fn p(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_signature_and_an_abi() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        // 7 operations, 7 types, and 19 constructors.
        assert_eq!(contract.surfaces.len(), 33);
        for abi in &contract.artifact_abis {
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("{} の形が明示されていない", abi.logical_operation)
            };
            assert_eq!(
                parameters.len(),
                signature(&abi.logical_operation).parameters.len(),
                "{}",
                abi.logical_operation
            );
        }
        assert_eq!(
            math_array_constructor_tag("StatsError", "LengthMismatch"),
            Some(9)
        );
    }
}
