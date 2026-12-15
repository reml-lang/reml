//! `std.math` portable checked arithmetic / conversion value catalog.

use super::*;
use crate::stdlib::*;

const ANGLE_CONSTANTS: [(&str, f64); 2] = [
    ("std.math.PI", std::f64::consts::PI),
    ("std.math.TAU", std::f64::consts::TAU),
];
pub(super) const SCALAR_FIXTURE: &str =
    "tools/reml/tests/fixtures/reliability/modules/math_scalars.reml";
const IS_FINITE: &str = "std.math.is_finite";

pub fn math_angle_constant(path: &str) -> Option<f64> {
    ANGLE_CONSTANTS
        .iter()
        .find_map(|&(name, value)| (name == path).then_some(value))
}

pub const VALUES: &[&str] = &[
    "std.math.abs",
    "std.math.bits.count_ones",
    "std.math.bits.is_set",
    "std.math.bits.logical_shift_right",
    "std.math.bits.lowest_one_mask",
    "std.math.bits.trailing_zeros",
    "std.math.checked.add",
    "std.math.checked.clamp",
    "std.math.checked.div",
    "std.math.checked.mul",
    "std.math.checked.pow",
    "std.math.checked.shl",
    "std.math.checked.shr",
    "std.math.checked.sub",
    "std.math.convert.round_into",
    "std.math.convert.try_into",
    "std.math.cos",
    "std.math.div_ceil",
    "std.math.exp",
    IS_FINITE,
    "std.math.log",
    "std.math.max",
    "std.math.min",
    "std.math.modular.mul",
    "std.math.modular.pow",
    "std.math.pow",
    "std.math.saturating.add",
    "std.math.saturating.sub",
    "std.math.sign",
    "std.math.sin",
    "std.math.sqrt",
    "std.math.tan",
    "std.math.wrapping.add",
];

const FRONTEND_EVIDENCE: &str = "compiler/frontend/tests/typeck_std_math_bindings.rs";
const RUNTIME_EVIDENCE: &str = "runtime/tests/std_math_surface_contract.rs";
const CHECKED_BOUNDS_FIXTURE: &str =
    "tests/examples/runtime_smoke/std-canonical-math-checked-bounds-smoke.reml";
const WASM_CORE_PROVIDER: &str = "runtime/wasm/portable_core.c";
const WASM_CORE_TARGET: &str = "wasm32-unknown-unknown";

fn is_checked_bounds(path: &str) -> bool {
    path == "std.math.clamp" || path.starts_with("std.math.checked.")
}
const TEST_FIRST_FIXTURE: &str =
    "tests/examples/runtime_smoke/p50-math-portable-test-first-aot-smoke.reml";
const TEST_SECOND_FIXTURE: &str =
    "tests/examples/runtime_smoke/p50-math-portable-test-second-aot-smoke.reml";

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatisticsEvidence {
    Pilot,
    TestFirst,
    TestSecond,
}

#[derive(Clone, Copy)]
struct StatisticsValue {
    path: &'static str,
    signature_id: &'static str,
    symbol: &'static str,
    checked_symbol: &'static str,
    checked_abi_id: &'static str,
    computes_checked_fallback: bool,
}

macro_rules! statistics_value {
    ($member:literal, $signature:literal, $checked_abi:literal, $computes:literal) => {
        StatisticsValue {
            path: concat!("std.math.", $member),
            signature_id: $signature,
            symbol: concat!("std_u002Emath_u002E", $member),
            checked_symbol: concat!("reml_runtime_std_math_", $member, "_checked_v1"),
            checked_abi_id: $checked_abi,
            computes_checked_fallback: $computes,
        }
    };
}

const STATISTICS_VALUES: &[StatisticsValue] = &[
    statistics_value!(
        "round_to",
        "float-int-to-float-v1",
        "abi-f64-result-v1",
        true
    ),
    statistics_value!(
        "truncate_to",
        "float-int-to-float-v1",
        "abi-f64-result-v1",
        true
    ),
    statistics_value!("clamp", "float3-to-float-v1", "abi-f64-result-v1", true),
    statistics_value!(
        "mean",
        "iter-float-to-statistics-result-v1",
        "abi-optional-f64-result-v1",
        false
    ),
    statistics_value!(
        "rolling_average",
        "int-iter-float-to-iter-float-v1",
        "abi-owned-handle-result-v1",
        false
    ),
    statistics_value!(
        "variance",
        "iter-float-to-statistics-result-v1",
        "abi-optional-f64-result-v1",
        false
    ),
    statistics_value!(
        "percentile",
        "iter-float-float-to-option-float-v1",
        "abi-optional-f64-result-v1",
        false
    ),
    statistics_value!(
        "z_score",
        "float3-to-option-float-v1",
        "abi-optional-f64-result-v1",
        true
    ),
    statistics_value!(
        "quantiles",
        "iter-float-list-float-to-statistics-map-v1",
        "abi-owned-handle-result-v1",
        false
    ),
    statistics_value!(
        "histogram",
        "iter-float-buckets-to-histogram-v1",
        "abi-owned-handle-result-v1",
        false
    ),
    statistics_value!(
        "correlation",
        "iter-float2-to-correlation-v1",
        "abi-f64-result-v1",
        false
    ),
    statistics_value!(
        "linear_regression",
        "iter-point-to-linear-model-v1",
        "abi-linear-model-result-v1",
        false
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut contract = StdlibContractV3 {
        surfaces: VALUES.iter().map(|path| surface(path)).collect(),
        frontend: VALUES.iter().map(|path| frontend(path)).collect(),
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().flat_map(|path| artifact_abis(path)).collect(),
    };
    super::math_complex_catalog::extend(&mut contract);
    for (path, _) in ANGLE_CONSTANTS {
        contract.surfaces.push(surface(path));
        contract.frontend.push(angle_constant_frontend(path));
        contract.execution.push(angle_constant_execution(path));
    }
    contract
        .surfaces
        .extend(STATISTICS_VALUES.iter().map(|entry| surface(entry.path)));
    contract
        .frontend
        .extend(STATISTICS_VALUES.iter().map(statistics_frontend));
    contract
        .execution
        .extend(STATISTICS_VALUES.iter().map(statistics_execution));
    contract
        .artifact_abis
        .extend(STATISTICS_VALUES.iter().map(statistics_abi));

    for execution in &mut contract.execution {
        let Some(path) = execution.surface_key.as_str().strip_prefix("value:") else {
            continue;
        };
        if !is_checked_bounds(path) {
            continue;
        }
        let verified = AvailabilityEvidence {
            status: Availability::Supported,
            reason: "N52の公開実行対照".into(),
            owner: "N52".into(),
            evidence: vec![CHECKED_BOUNDS_FIXTURE.into()],
            reopen_condition: "検査付き演算のプロバイダまたは対象が変わる場合".into(),
        };
        for engine in [Engine::PublicMir, Engine::Jit, Engine::Wasm] {
            execution
                .availability
                .engines
                .retain(|row| row.engine != engine);
            execution.availability.engines.push(EngineAvailability {
                engine,
                availability: verified.clone(),
            });
        }
        execution.availability.targets.push(TargetAvailability {
            target: WASM_CORE_TARGET.into(),
            availability: verified,
        });
        execution.availability.required_features.clear();
        execution
            .evidence_policy
            .fixtures
            .push(CHECKED_BOUNDS_FIXTURE.into());
    }

    for abi in &mut contract.artifact_abis {
        if !is_checked_bounds(&abi.logical_operation) {
            continue;
        }
        let canonical = abi
            .providers
            .iter_mut()
            .find(|provider| {
                provider.role == ProviderRole::Canonical && provider.target == "native"
            })
            .expect("N52のネイティブプロバイダ");
        canonical.feature_condition.clear();
        let wasm_provider = ArtifactProvider {
            artifact: ArtifactKind::NativeObject,
            target: WASM_CORE_TARGET.into(),
            feature_condition: Vec::new(),
            symbol: canonical.symbol.clone(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongC,
            abi_variant: canonical.abi_variant.clone(),
            source_owner: WASM_CORE_PROVIDER.into(),
            implementation_hook: canonical.implementation_hook.clone(),
        };
        abi.providers.push(wasm_provider);
    }
    contract
}

fn statistics_frontend(entry: &StatisticsValue) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, entry.path),
        signature: Some(statistics_signature(entry.signature_id)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::BaseValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: entry.path.into(),
    }
}

fn statistics_signature(id: &str) -> Signature {
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let iter_float = || TypeExpr::named("Iter", vec![float()]);
    let option_float = || TypeExpr::named("Option", vec![float()]);
    let (inputs, output) = match id {
        "float-int-to-float-v1" => (vec![float(), int()], float()),
        "float3-to-float-v1" => (vec![float(), float(), float()], float()),
        "iter-float-to-statistics-result-v1" => (
            vec![iter_float()],
            TypeExpr::named(
                "Result",
                vec![float(), TypeExpr::named("StatisticsError", vec![])],
            ),
        ),
        "int-iter-float-to-iter-float-v1" => (vec![int(), iter_float()], iter_float()),
        "iter-float-float-to-option-float-v1" => (vec![iter_float(), float()], option_float()),
        "float3-to-option-float-v1" => (vec![float(), float(), float()], option_float()),
        "iter-float-list-float-to-statistics-map-v1" => (
            vec![iter_float(), TypeExpr::named("List", vec![float()])],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("Map", vec![float(), float()]),
                    TypeExpr::named("StatisticsError", vec![]),
                ],
            ),
        ),
        "iter-float-buckets-to-histogram-v1" => (
            vec![
                iter_float(),
                TypeExpr::named("List", vec![TypeExpr::named("HistogramBucket", vec![])]),
            ],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named(
                        "List",
                        vec![TypeExpr::named("HistogramBucketState", vec![])],
                    ),
                    TypeExpr::named("Diagnostic", vec![]),
                ],
            ),
        ),
        "iter-float2-to-correlation-v1" => (
            vec![iter_float(), iter_float()],
            TypeExpr::named(
                "Result",
                vec![float(), TypeExpr::named("StatisticsError", vec![])],
            ),
        ),
        "iter-point-to-linear-model-v1" => (
            vec![TypeExpr::named(
                "Iter",
                vec![TypeExpr::named("Tuple", vec![float(), float()])],
            )],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("LinearModel", vec![]),
                    TypeExpr::named("StatisticsError", vec![]),
                ],
            ),
        ),
        _ => unreachable!("fixed statistics signature"),
    };
    let ownership = inputs
        .iter()
        .map(|input| match input {
            TypeExpr::Primitive { .. } => Ownership::Copy,
            _ => Ownership::Borrowed,
        })
        .collect();
    Signature {
        id: id.into(),
        type_parameters: Vec::new(),
        parameters: inputs
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result: output,
        effects: if id == "float3-to-float-v1" {
            EffectSet {
                effects: vec!["panic".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn statistics_evidence(path: &str) -> StatisticsEvidence {
    if matches!(
        path,
        "std.math.clamp"
            | "std.math.correlation"
            | "std.math.histogram"
            | "std.math.linear_regression"
            | "std.math.percentile"
            | "std.math.quantiles"
            | "std.math.rolling_average"
            | "std.math.round_to"
            | "std.math.mean"
            | "std.math.variance"
    ) {
        StatisticsEvidence::TestFirst
    } else if matches!(path, "std.math.truncate_to" | "std.math.z_score") {
        StatisticsEvidence::TestSecond
    } else {
        StatisticsEvidence::Pilot
    }
}

fn statistics_execution(entry: &StatisticsValue) -> ExecutionContractV3 {
    let profile = statistics_evidence(entry.path);
    let n50_public = matches!(entry.path, "std.math.correlation" | "std.math.quantiles");
    let n51_public = matches!(entry.path, "std.math.mean" | "std.math.variance");
    let (owner, fixture) = if n51_public {
        (
            "N51 sequential statistics",
            "tests/examples/runtime_smoke/std-canonical-math-sequential-statistics-smoke.reml",
        )
    } else if n50_public {
        (
            "N50 statistics boundaries",
            "tests/examples/runtime_smoke/std-canonical-math-statistics-bounds-smoke.reml",
        )
    } else {
        match profile {
            StatisticsEvidence::Pilot => ("SIC-G2 std.math pilot", RUNTIME_EVIDENCE),
            StatisticsEvidence::TestFirst => {
                ("P50-math-portable-std-test-only-001-C2", TEST_FIRST_FIXTURE)
            }
            StatisticsEvidence::TestSecond => (
                "P50-math-portable-std-test-only-002-C2",
                TEST_SECOND_FIXTURE,
            ),
        }
    };
    let availability = |engine, status, source: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status,
            reason: if status == Availability::Supported {
                "current statistics contract evidence".into()
            } else {
                "engine evidence is not audited for this statistics surface".into()
            },
            owner: owner.into(),
            evidence: vec![source.into()],
            reopen_condition: "statistics provider or target matrix changes".into(),
        },
    };
    let engines = if profile == StatisticsEvidence::Pilot {
        vec![
            availability(Engine::Frontend, Availability::Supported, FRONTEND_EVIDENCE),
            availability(
                Engine::DirectRuntime,
                Availability::Supported,
                RUNTIME_EVIDENCE,
            ),
            availability(
                Engine::PublicMir,
                Availability::NotAudited,
                RUNTIME_EVIDENCE,
            ),
            availability(Engine::LlvmAot, Availability::NotAudited, RUNTIME_EVIDENCE),
            availability(Engine::Jit, Availability::NotAudited, RUNTIME_EVIDENCE),
            availability(Engine::Wasm, Availability::NotAudited, RUNTIME_EVIDENCE),
        ]
    } else {
        vec![
            availability(Engine::Frontend, Availability::Supported, FRONTEND_EVIDENCE),
            availability(
                Engine::DirectRuntime,
                Availability::Supported,
                RUNTIME_EVIDENCE,
            ),
            availability(Engine::PublicMir, Availability::Supported, fixture),
            availability(Engine::LlvmAot, Availability::Supported, fixture),
            availability(
                Engine::Jit,
                if n50_public || n51_public {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                fixture,
            ),
            availability(Engine::Wasm, Availability::Unsupported, fixture),
        ]
    };
    let fallback_id = NativeFallbackId::new(format!("{}.native", entry.path));
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, entry.path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{}", entry.path)),
        },
        availability: AvailabilityContract {
            engines,
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "current statistics native provider".into(),
                    owner: owner.into(),
                    evidence: vec![fixture.into()],
                    reopen_condition: "statistics native provider changes".into(),
                },
            }],
            required_features: statistics_native_features(entry),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![FRONTEND_EVIDENCE.into(), fixture.into()],
            required_engines: if profile == StatisticsEvidence::Pilot {
                vec![Engine::Frontend, Engine::DirectRuntime]
            } else {
                vec![
                    Engine::Frontend,
                    Engine::DirectRuntime,
                    Engine::PublicMir,
                    Engine::LlvmAot,
                ]
            },
            owner: owner.into(),
        },
        native_fallback: if entry.computes_checked_fallback {
            NativeFallbackPolicyV2::ComputesCheckedResult { id: fallback_id }
        } else {
            NativeFallbackPolicyV2::FeatureUnavailable { id: fallback_id }
        },
        backend_owner: "compiler/backend/llvm::direct_native".into(),
    }
}

fn statistics_native_features(entry: &StatisticsValue) -> Vec<String> {
    if matches!(
        entry.path,
        "std.math.correlation"
            | "std.math.quantiles"
            | "std.math.linear_regression"
            | "std.math.mean"
            | "std.math.variance"
    ) {
        Vec::new()
    } else {
        vec!["numeric".into()]
    }
}

fn statistics_abi(entry: &StatisticsValue) -> ArtifactAbiContractV3 {
    let feature_condition = vec!["numeric".into()];
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{}", entry.path)),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, entry.path),
        },
        logical_operation: entry.path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::SignatureDerived {
            signature_id: entry.signature_id.into(),
            adapter: None,
        },
        providers: vec![
            ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition: statistics_native_features(entry),
                symbol: entry.symbol.into(),
                role: ProviderRole::Canonical,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: "canonical".into(),
                source_owner: "runtime/src/stdlib/math/abi.rs".into(),
                implementation_hook: None,
            },
            ArtifactProvider {
                artifact: ArtifactKind::NativeArchive,
                target: "native".into(),
                feature_condition: feature_condition.clone(),
                symbol: entry.checked_symbol.into(),
                role: ProviderRole::CheckedCompanion,
                strength: ArtifactProviderStrength::WeakC,
                abi_variant: entry.checked_abi_id.into(),
                source_owner: "runtime/native/src/std_math_exports.c".into(),
                implementation_hook: Some(format!("{}.native", entry.path)),
            },
            ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition,
                symbol: entry.checked_symbol.into(),
                role: ProviderRole::CheckedCompanion,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: entry.checked_abi_id.into(),
                source_owner: "runtime/src/stdlib/math/abi.rs".into(),
                implementation_hook: None,
            },
        ],
        runtime_owner: "runtime/src/stdlib/math/abi.rs".into(),
        native_owner: "runtime/native/src/std_math_exports.c".into(),
    }
}

fn surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path
            .rsplit_once('.')
            .map_or(path, |(namespace, _)| namespace)
            .into(),
        catalog_family: "math".into(),
        subfamily: path
            .strip_prefix("std.math.")
            .and_then(|rest| rest.split_once('.').map(|(name, _)| name.into())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/math/reference.md".into(),
    }
}

fn frontend(path: &str) -> FrontendSemantics {
    let generated = path == IS_FINITE;
    let source_owner = "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs";
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: if generated {
            FrontendBinding::Generated
        } else {
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("{path}.portable-numeric-scheme-v1")),
            }
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if generated {
            FingerprintPolicy::Exact
        } else {
            FingerprintPolicy::CustomScheme
        },
        source_owner: if generated {
            source_owner.into()
        } else {
            format!("{source_owner}::portable_math_scheme")
        },
    }
}

fn angle_constant_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(Signature {
            id: format!("{}-v1", path.replace('.', "-")),
            type_parameters: Vec::new(),
            parameters: Vec::new(),
            result: TypeExpr::primitive(PrimitiveType::Float),
            effects: EffectSet::default(),
            ownership: OwnershipContract {
                parameters: Vec::new(),
                result: Ownership::Copy,
            },
        }),
        binding: FrontendBinding::Custom {
            id: CustomSchemeId::new(format!("{path}.constant-scheme-v1")),
        },
        registration_phase: RegistrationPhase::BaseValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
            .into(),
    }
}

fn angle_constant_execution(path: &str) -> ExecutionContractV3 {
    let owner = "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs";
    let engines = vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot];
    let evidence = AvailabilityEvidence {
        status: Availability::Supported,
        reason: "コンパイル時に確定する float 定数".into(),
        owner: owner.into(),
        evidence: vec![SCALAR_FIXTURE.into()],
        reopen_condition: "定数の型、値、または定数展開の規則が変わる場合".into(),
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::FrontendOnly,
        availability: AvailabilityContract {
            engines: engines
                .iter()
                .map(|&engine| EngineAvailability {
                    engine,
                    availability: evidence.clone(),
                })
                .collect(),
            targets: Vec::new(),
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![SCALAR_FIXTURE.into()],
            required_engines: engines,
            owner: owner.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: owner.into(),
    }
}

fn signature(path: &str) -> Signature {
    let variable = |name: &str| TypeExpr::variable(name);
    let named_ty = |name: &str, arguments| TypeExpr::named(name, arguments);
    let type_parameter = |name: &str, constraints: &[&str]| TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
    };
    let (type_parameters, inputs, output) = match path {
        IS_FINITE => (
            vec![],
            vec![TypeExpr::primitive(PrimitiveType::Float)],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "std.math.abs" => (
            vec![type_parameter("T", &["Signed"])],
            vec![variable("T")],
            variable("T"),
        ),
        "std.math.checked.clamp" => (
            vec![],
            vec![TypeExpr::primitive(PrimitiveType::Float); 3],
            named_ty(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Float),
                    named_ty("ClampError", Vec::new()),
                ],
            ),
        ),
        "std.math.checked.add"
        | "std.math.checked.mul"
        | "std.math.checked.sub"
        | "std.math.checked.div" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T"), variable("T")],
            named_ty(
                "Result",
                vec![variable("T"), named_ty("ArithmeticError", Vec::new())],
            ),
        ),
        "std.math.checked.pow" | "std.math.checked.shl" | "std.math.checked.shr" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T"), TypeExpr::primitive(PrimitiveType::Int)],
            named_ty(
                "Result",
                vec![variable("T"), named_ty("ArithmeticError", Vec::new())],
            ),
        ),
        "std.math.bits.logical_shift_right" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T"), TypeExpr::primitive(PrimitiveType::Int)],
            variable("T"),
        ),
        "std.math.bits.count_ones" | "std.math.bits.trailing_zeros" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T")],
            TypeExpr::primitive(PrimitiveType::Int),
        ),
        "std.math.bits.lowest_one_mask" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T")],
            variable("T"),
        ),
        "std.math.bits.is_set" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T"), TypeExpr::primitive(PrimitiveType::Int)],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "std.math.convert.try_into" => (
            vec![
                type_parameter("T", &[]),
                type_parameter("U", &["TryFrom<T>"]),
            ],
            vec![variable("T")],
            named_ty(
                "Result",
                vec![
                    variable("U"),
                    named_ty("NumericConversionError", Vec::new()),
                ],
            ),
        ),
        "std.math.convert.round_into" => (
            vec![type_parameter("U", &["Integer"])],
            vec![
                TypeExpr::primitive(PrimitiveType::Float),
                named_ty("RoundingMode", Vec::new()),
            ],
            named_ty(
                "Result",
                vec![
                    variable("U"),
                    named_ty("NumericConversionError", Vec::new()),
                ],
            ),
        ),
        "std.math.cos" => (
            Vec::new(),
            vec![TypeExpr::primitive(PrimitiveType::Float)],
            TypeExpr::primitive(PrimitiveType::Float),
        ),
        "std.math.exp" => (
            vec![type_parameter("T", &["Float"])],
            vec![variable("T")],
            variable("T"),
        ),
        "std.math.log" => (
            vec![type_parameter("T", &["Float"])],
            vec![variable("T"), variable("T")],
            named_ty(
                "Result",
                vec![variable("T"), named_ty("DomainError", Vec::new())],
            ),
        ),
        "std.math.max" | "std.math.min" => (
            vec![type_parameter("T", &["Ord"])],
            vec![variable("T"), variable("T")],
            variable("T"),
        ),
        "std.math.div_ceil" => (
            Vec::new(),
            vec![TypeExpr::primitive(PrimitiveType::Int); 2],
            TypeExpr::primitive(PrimitiveType::Int),
        ),
        "std.math.modular.mul" | "std.math.modular.pow" => (
            Vec::new(),
            vec![named_ty("UInt", Vec::new()); 3],
            named_ty("UInt", Vec::new()),
        ),
        "std.math.pow" => (
            vec![type_parameter("T", &["Number"])],
            vec![variable("T"), variable("T")],
            variable("T"),
        ),
        "std.math.saturating.add" | "std.math.saturating.sub" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T"), variable("T")],
            variable("T"),
        ),
        "std.math.sign" => (
            vec![type_parameter("T", &["Signed"])],
            vec![variable("T")],
            named_ty("Ordering", Vec::new()),
        ),
        "std.math.sin" | "std.math.tan" => (
            vec![type_parameter("T", &["Float"])],
            vec![variable("T")],
            variable("T"),
        ),
        "std.math.sqrt" => (
            vec![type_parameter("T", &["Float"])],
            vec![variable("T")],
            named_ty(
                "Result",
                vec![variable("T"), named_ty("DomainError", Vec::new())],
            ),
        ),
        "std.math.wrapping.add" => (
            vec![type_parameter("T", &["Integer"])],
            vec![variable("T"), variable("T")],
            variable("T"),
        ),
        _ => unreachable!("fixed portable math path"),
    };
    let count = inputs.len();
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters: inputs
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: match (path, index) {
                    (IS_FINITE, 0) => "value".into(),
                    (
                        "std.math.bits.count_ones"
                        | "std.math.bits.is_set"
                        | "std.math.bits.trailing_zeros",
                        0,
                    ) => "value".into(),
                    ("std.math.bits.is_set", 1) => "index".into(),
                    ("std.math.bits.lowest_one_mask", 0) => "mask".into(),
                    ("std.math.modular.mul", 0) => "left".into(),
                    ("std.math.modular.mul", 1) => "right".into(),
                    ("std.math.modular.pow", 0) => "base".into(),
                    ("std.math.modular.pow", 1) => "exponent".into(),
                    ("std.math.modular.mul" | "std.math.modular.pow", 2) => "modulus".into(),
                    _ => format!("arg{index}"),
                },
                ty,
            })
            .collect(),
        result: output,
        effects: if matches!(
            path,
            "std.math.bits.logical_shift_right"
                | "std.math.bits.is_set"
                | "std.math.modular.mul"
                | "std.math.modular.pow"
                | "std.math.div_ceil"
        ) {
            EffectSet {
                effects: vec!["panic".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: vec![Ownership::Copy; count],
            result: if path == IS_FINITE {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    const TRIG_FIXTURE: &str =
        "tools/reml/tests/fixtures/reliability/modules/complex_numbers.reml";
    const SQRT_FIXTURE: &str =
        "tools/reml/tests/fixtures/reliability/modules/text_generation.reml";
    let mir_fixture = match path {
        "std.math.abs" | IS_FINITE => Some(SCALAR_FIXTURE),
        "std.math.min" | "std.math.max" | "std.math.div_ceil" => Some(
            "tools/reml/tests/fixtures/reliability/modules/segmented_sieve_features.reml",
        ),
        "std.math.sin" | "std.math.cos" => Some(TRIG_FIXTURE),
        "std.math.sqrt" => Some(SQRT_FIXTURE),
        "std.math.bits.trailing_zeros" | "std.math.modular.mul" | "std.math.modular.pow" => {
            Some("tools/reml/tests/fixtures/reliability/modules/modular_arithmetic.reml")
        }
        _ => None,
    };
    let mut fixtures = vec![
        "compiler/frontend/tests/typeck_p50_portable_math.rs".into(),
        "runtime/src/numeric/checked_convert.rs".into(),
    ];
    if let Some(fixture) = mir_fixture {
        fixtures.push(fixture.into());
    }
    let slice_owner = if path == IS_FINITE {
        "runtime/src/numeric/checked_convert.rs"
    } else if matches!(
        path,
        "std.math.abs"
            | "std.math.checked.add"
            | "std.math.checked.clamp"
            | "std.math.checked.div"
            | "std.math.checked.mul"
            | "std.math.checked.sub"
            | "std.math.convert.round_into"
            | "std.math.convert.try_into"
            | "std.math.cos"
    ) {
        "P50-math-portable-std-multi-layer-gap-004"
    } else if matches!(
        path,
        "std.math.sin" | "std.math.sqrt" | "std.math.tan" | "std.math.wrapping.add"
    ) {
        "P50-math-portable-std-multi-layer-gap-003"
    } else {
        "P50-math-portable-std-multi-layer-gap-001"
    };
    let wasm_evidence = if path == IS_FINITE {
        "runtime/build.rs"
    } else if slice_owner.ends_with("004") {
        "reports/build-artifacts/stdlib-rebuild-pipeline/p50-math-portable-first/portable-math-core.wasm"
    } else if slice_owner.ends_with("003") {
        "reports/build-artifacts/stdlib-rebuild-pipeline/p50-math-portable-third/portable-math-third-core.wasm"
    } else {
        "reports/build-artifacts/stdlib-rebuild-pipeline/p50-math-portable-second/portable-math-second-core.wasm"
    };
    let owner = if path == IS_FINITE {
        slice_owner.into()
    } else {
        format!("{slice_owner}-C2")
    };
    let evidence = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "portable scalar lowering contractを実装・検証済み".into()
        } else {
            "backend core wasm生成は可能だが、runtime全体の既存host C archive混在をcomponent linkerがfail-closeする".into()
        },
        owner: owner.clone(),
        evidence: vec![source.into()],
        reopen_condition: "portable math lowering or target matrix changes".into(),
    };
    let mut abi_keys = artifact_abis(path)
        .into_iter()
        .map(|contract| contract.abi_key);
    let route = if path == IS_FINITE {
        ExecutionRouteV3::DirectNative {
            abi_key: abi_keys.next().expect("有限値判定の ABI"),
        }
    } else {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(format!("{path}.portable-lowering-v1")),
            abi_keys: abi_keys.collect(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: evidence(Availability::Supported, "compiler/frontend"),
                },
                EngineAvailability {
                    engine: Engine::PublicMir,
                    availability: evidence(
                        Availability::Supported,
                        mir_fixture.unwrap_or("compiler/frontend"),
                    ),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: evidence(Availability::Supported, "compiler/backend/llvm"),
                },
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: evidence(Availability::Unsupported, wasm_evidence),
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: evidence(Availability::Supported, "compiler/backend/llvm"),
                },
                TargetAvailability {
                    target: "wasm32-wasip2".into(),
                    availability: evidence(Availability::Unsupported, "runtime/build.rs"),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures,
            required_engines: vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot],
            owner,
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if path == IS_FINITE {
            "compiler/backend/llvm::direct_native".into()
        } else {
            "compiler/backend/llvm/src/codegen.rs::portable-math-lowering".into()
        },
    }
}

fn scalar(scalar: AbiScalar) -> AbiType {
    AbiType::Scalar { scalar }
}

fn pointer() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

fn abi_parameter(name: &str, ty: AbiType) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty,
        ownership: Ownership::Copy,
    }
}

fn artifact_abis(path: &str) -> Vec<ArtifactAbiContractV3> {
    let variants: Vec<(String, Vec<AbiParameter>, AbiType)> = match path {
        IS_FINITE => vec![(
            "reml_std_math_is_finite_f64_v1".into(),
            vec![abi_parameter("value", scalar(AbiScalar::F64))],
            scalar(AbiScalar::Bool),
        )],
        "std.math.abs" => vec![
            (
                "reml_std_math_abs_i64_v1".into(),
                vec![abi_parameter("value", scalar(AbiScalar::I64))],
                scalar(AbiScalar::I64),
            ),
            (
                "reml_std_math_abs_f64_v1".into(),
                vec![abi_parameter("value", scalar(AbiScalar::F64))],
                scalar(AbiScalar::F64),
            ),
        ],
        "std.math.checked.add"
        | "std.math.checked.sub"
        | "std.math.checked.mul"
        | "std.math.checked.div" => {
            let operation = path.rsplit('.').next().expect("fixed math operation");
            let mut integer_abis: Vec<_> = [("i64", AbiScalar::I64), ("u64", AbiScalar::U64)]
                .into_iter()
                .map(|(suffix, scalar_ty)| {
                    (
                        format!("reml_std_math_checked_{operation}_{suffix}_v1"),
                        vec![
                            abi_parameter("left", scalar(scalar_ty)),
                            abi_parameter("right", scalar(scalar_ty)),
                        ],
                        pointer(),
                    )
                })
                .collect();
            integer_abis.push((
                format!("reml_std_math_checked_{operation}_fixed_v1"),
                vec![
                    abi_parameter("left", scalar(AbiScalar::U64)),
                    abi_parameter("right", scalar(AbiScalar::U64)),
                    abi_parameter("is_unsigned", scalar(AbiScalar::I32)),
                    abi_parameter("width", scalar(AbiScalar::I32)),
                ],
                pointer(),
            ));
            integer_abis
        }
        "std.math.checked.pow" | "std.math.checked.shl" | "std.math.checked.shr" => {
            let operation = path.rsplit('.').next().expect("integer count operation");
            vec![(
                format!("reml_std_math_checked_{operation}_fixed_v1"),
                vec![
                    abi_parameter("value", scalar(AbiScalar::U64)),
                    abi_parameter("count", scalar(AbiScalar::I64)),
                    abi_parameter("is_unsigned", scalar(AbiScalar::I32)),
                    abi_parameter("width", scalar(AbiScalar::I32)),
                ],
                pointer(),
            )]
        }
        "std.math.bits.logical_shift_right"
        | "std.math.bits.count_ones"
        | "std.math.bits.is_set"
        | "std.math.bits.lowest_one_mask"
        | "std.math.bits.trailing_zeros" => {
            vec![]
        }
        "std.math.modular.mul" | "std.math.modular.pow" => {
            let (operation, operands) = if path.ends_with(".mul") {
                ("mul", ["left", "right", "modulus"])
            } else {
                ("pow", ["base", "exponent", "modulus"])
            };
            vec![(
                format!("reml_std_math_modular_{operation}_u64_v1"),
                operands
                    .into_iter()
                    .map(|name| abi_parameter(name, scalar(AbiScalar::U64)))
                    .collect(),
                scalar(AbiScalar::U64),
            )]
        }
        "std.math.div_ceil" => vec![(
            "reml_std_math_div_ceil_i64_v1".into(),
            vec![
                abi_parameter("left", scalar(AbiScalar::I64)),
                abi_parameter("right", scalar(AbiScalar::I64)),
            ],
            scalar(AbiScalar::I64),
        )],
        "std.math.checked.clamp" => vec![(
            "reml_std_math_checked_clamp_v1".into(),
            ["value", "lower", "upper"]
                .into_iter()
                .map(|name| abi_parameter(name, scalar(AbiScalar::F64)))
                .collect(),
            pointer(),
        )],
        "std.math.convert.try_into" => vec![
            (
                "reml_std_math_try_from_i64_v1".into(),
                vec![
                    abi_parameter("value", scalar(AbiScalar::I64)),
                    abi_parameter("target", scalar(AbiScalar::I32)),
                ],
                pointer(),
            ),
            (
                "reml_std_math_try_from_u64_v1".into(),
                vec![
                    abi_parameter("value", scalar(AbiScalar::U64)),
                    abi_parameter("target", scalar(AbiScalar::I32)),
                ],
                pointer(),
            ),
            (
                "reml_std_math_try_from_f64_v1".into(),
                vec![
                    abi_parameter("value", scalar(AbiScalar::F64)),
                    abi_parameter("target", scalar(AbiScalar::I32)),
                ],
                pointer(),
            ),
        ],
        "std.math.convert.round_into" => vec![(
            "reml_std_math_round_into_f64_v1".into(),
            vec![
                abi_parameter("value", scalar(AbiScalar::F64)),
                abi_parameter("mode", pointer()),
                abi_parameter("target", scalar(AbiScalar::I32)),
            ],
            pointer(),
        )],
        "std.math.cos" => vec![(
            "reml_std_math_cos_f64_v1".into(),
            vec![abi_parameter("value", scalar(AbiScalar::F64))],
            scalar(AbiScalar::F64),
        )],
        "std.math.exp" => vec![(
            "reml_std_math_exp_f64_v1".into(),
            vec![abi_parameter("value", scalar(AbiScalar::F64))],
            scalar(AbiScalar::F64),
        )],
        "std.math.log" => vec![(
            "reml_std_math_log_f64_v1".into(),
            vec![
                abi_parameter("value", scalar(AbiScalar::F64)),
                abi_parameter("base", scalar(AbiScalar::F64)),
            ],
            pointer(),
        )],
        "std.math.max" | "std.math.min" => {
            let operation = path.rsplit('.').next().expect("fixed math operation");
            [
                ("i64", AbiScalar::I64),
                ("u64", AbiScalar::U64),
                ("f64", AbiScalar::F64),
            ]
            .into_iter()
            .map(|(suffix, scalar_ty)| {
                (
                    format!("reml_std_math_{operation}_{suffix}_v1"),
                    vec![
                        abi_parameter("left", scalar(scalar_ty)),
                        abi_parameter("right", scalar(scalar_ty)),
                    ],
                    scalar(scalar_ty),
                )
            })
            .collect()
        }
        "std.math.pow" => [
            ("i64", AbiScalar::I64),
            ("u64", AbiScalar::U64),
            ("f64", AbiScalar::F64),
        ]
        .into_iter()
        .map(|(suffix, scalar_ty)| {
            (
                format!("reml_std_math_pow_{suffix}_v1"),
                vec![
                    abi_parameter("base", scalar(scalar_ty)),
                    abi_parameter("exponent", scalar(scalar_ty)),
                ],
                scalar(scalar_ty),
            )
        })
        .collect(),
        "std.math.saturating.add" | "std.math.saturating.sub" => {
            let operation = path.rsplit('.').next().expect("fixed math operation");
            [("i64", AbiScalar::I64), ("u64", AbiScalar::U64)]
                .into_iter()
                .map(|(suffix, scalar_ty)| {
                    (
                        format!("reml_std_math_saturating_{operation}_{suffix}_v1"),
                        vec![
                            abi_parameter("left", scalar(scalar_ty)),
                            abi_parameter("right", scalar(scalar_ty)),
                        ],
                        scalar(scalar_ty),
                    )
                })
                .collect()
        }
        "std.math.sign" => vec![
            (
                "reml_std_math_sign_i64_v1".into(),
                vec![abi_parameter("value", scalar(AbiScalar::I64))],
                pointer(),
            ),
            (
                "reml_std_math_sign_f64_v1".into(),
                vec![abi_parameter("value", scalar(AbiScalar::F64))],
                pointer(),
            ),
        ],
        "std.math.sin" | "std.math.tan" => {
            let operation = path.rsplit('.').next().expect("fixed math operation");
            vec![(
                format!("reml_std_math_{operation}_f64_v1"),
                vec![abi_parameter("value", scalar(AbiScalar::F64))],
                scalar(AbiScalar::F64),
            )]
        }
        "std.math.sqrt" => vec![(
            "reml_std_math_sqrt_f64_v1".into(),
            vec![abi_parameter("value", scalar(AbiScalar::F64))],
            pointer(),
        )],
        "std.math.wrapping.add" => [("i64", AbiScalar::I64), ("u64", AbiScalar::U64)]
            .into_iter()
            .map(|(suffix, scalar_ty)| {
                (
                    format!("reml_std_math_wrapping_add_{suffix}_v1"),
                    vec![
                        abi_parameter("left", scalar(scalar_ty)),
                        abi_parameter("right", scalar(scalar_ty)),
                    ],
                    scalar(scalar_ty),
                )
            })
            .collect(),
        _ => unreachable!("fixed portable math path"),
    };
    variants
        .into_iter()
        .map(|(symbol, parameters, result)| {
            let abi_key = AbiKey::new(format!("abi:value:{path}:{symbol}"));
            let providers = ["native", "wasm32-wasip2"]
                .into_iter()
                .filter(|target| path != IS_FINITE || *target == "native")
                .map(|target| ArtifactProvider {
                    artifact: ArtifactKind::RustStaticlib,
                    target: target.into(),
                    feature_condition: Vec::new(),
                    symbol: symbol.clone(),
                    role: ProviderRole::Canonical,
                    strength: ArtifactProviderStrength::StrongRust,
                    abi_variant: "std-math-portable-v1".into(),
                    source_owner: "runtime/src/numeric/checked_convert.rs".into(),
                    implementation_hook: (path != IS_FINITE)
                        .then(|| format!("{path}.portable-lowering-v1")),
                })
                .collect();
            ArtifactAbiContractV3 {
                abi_key,
                owner: AbiOwnerKey::Surface {
                    key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
                },
                logical_operation: path.into(),
                calling_convention: CallingConvention::C,
                shape: AbiShape::Explicit {
                    parameters,
                    result,
                    result_ownership: if path == IS_FINITE {
                        Ownership::Copy
                    } else {
                        Ownership::Owned
                    },
                    failure: FailureEnvelope::None,
                },
                providers,
                runtime_owner: "runtime/src/numeric/checked_convert.rs".into(),
                native_owner: "runtime/src/numeric/checked_convert.rs".into(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_contract_covers_portable_math_values() {
        let contract = catalog_contract();
        assert_eq!(contract.surfaces.len(), 58);
        assert_eq!(contract.frontend.len(), 58);
        assert_eq!(contract.execution.len(), 58);
        assert_eq!(contract.artifact_abis.len(), 72);
        assert!(contract
            .execution
            .iter()
            .all(|entry| !matches!(&entry.route, ExecutionRouteV3::NotClassified { .. })));
        assert!(contract
            .frontend
            .iter()
            .all(|entry| entry.signature.is_some()));
        assert_eq!(
            contract
                .frontend
                .iter()
                .filter(|entry| matches!(entry.binding, FrontendBinding::Custom { .. }))
                .count(),
            34
        );
        assert_eq!(
            contract
                .frontend
                .iter()
                .filter(|entry| entry.binding == FrontendBinding::Generated)
                .count(),
            24
        );
        for (path, _) in ANGLE_CONSTANTS {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            assert!(contract
                .execution
                .iter()
                .any(|entry| entry.surface_key == key
                    && entry.route == ExecutionRouteV3::FrontendOnly));
            assert!(!contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
    }
}
