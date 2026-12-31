//! Integer arithmetic, bit operations and numeric conversions of `base.intrinsics`.

use super::*;

const CHECKED: &str = "base.intrinsics.checked";
const CONVERT: &str = "base.intrinsics.convert";
const PROVIDER: &str = "runtime/src/numeric/checked_convert.rs";
const LOWERING: &str = "compiler/backend/llvm/src/codegen.rs::portable-math-lowering";
const SCHEMES: &str = "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs";
const CHECKED_FIXTURE: &str =
    "tests/examples/runtime_smoke/std-canonical-math-checked-bounds-smoke.reml";
const MODULAR_FIXTURE: &str =
    "tools/reml/tests/fixtures/reliability/modules/modular_arithmetic.reml";
const WASM_CORE_TARGET: &str = "wasm32-unknown-unknown";

const VALUES: &[&str] = &[
    "base.intrinsics.bits.count_ones",
    "base.intrinsics.bits.is_set",
    "base.intrinsics.bits.logical_shift_right",
    "base.intrinsics.bits.lowest_one_mask",
    "base.intrinsics.bits.trailing_zeros",
    "base.intrinsics.checked.add",
    "base.intrinsics.checked.div",
    "base.intrinsics.checked.mul",
    "base.intrinsics.checked.pow",
    "base.intrinsics.checked.shl",
    "base.intrinsics.checked.shr",
    "base.intrinsics.checked.sub",
    "base.intrinsics.convert.round_into",
    "base.intrinsics.convert.try_into",
    "base.intrinsics.saturating.add",
    "base.intrinsics.saturating.sub",
    "base.intrinsics.wrapping.add",
];

pub(super) fn contract() -> StdlibContractV3 {
    let mut contract = StdlibContractV3 {
        surfaces: VALUES
            .iter()
            .map(|path| {
                surface(
                    path,
                    StdlibCategory::Value,
                    SurfaceDeclaration::ValueIdentity,
                )
            })
            .collect(),
        frontend: VALUES.iter().map(|path| frontend(path)).collect(),
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().flat_map(|path| artifact_abis(path)).collect(),
    };
    sum_type(
        &mut contract,
        CHECKED,
        "ArithmeticError",
        &[
            "DivisionByZero",
            "Overflow",
            "NegativeExponent",
            "InvalidShiftCount",
        ],
    );
    sum_type(
        &mut contract,
        CONVERT,
        "NumericConversionError",
        &["NonFinite", "OutOfRange", "Inexact"],
    );
    sum_type(
        &mut contract,
        CONVERT,
        "RoundingMode",
        &[
            "NearestEven",
            "HalfAwayFromZero",
            "TowardZero",
            "Floor",
            "Ceiling",
        ],
    );
    contract
}

fn frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: FrontendBinding::Custom {
            id: CustomSchemeId(format!("{path}.portable-numeric-scheme-v1")),
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: format!("{SCHEMES}::portable_math_scheme"),
    }
}

fn signature(path: &str) -> Signature {
    let t = || TypeExpr::variable("T");
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let result = |ok, error: &str| {
        TypeExpr::named("Result", vec![ok, TypeExpr::named(error, Vec::new())])
    };
    let parameter = |name: &str, constraint: &str| TypeParameter {
        name: name.into(),
        constraints: vec![constraint.into()],
    };
    let (module, operation) = path
        .strip_prefix("base.intrinsics.")
        .and_then(|rest| rest.split_once('.'))
        .expect("numeric operation path");
    let integer = || vec![parameter("T", "Integer")];
    let (type_parameters, inputs, output) = match (module, operation) {
        ("checked", "pow" | "shl" | "shr") => (
            integer(),
            vec![("arg0", t()), ("arg1", int())],
            result(t(), "ArithmeticError"),
        ),
        ("checked", _) => (
            integer(),
            vec![("arg0", t()), ("arg1", t())],
            result(t(), "ArithmeticError"),
        ),
        ("saturating" | "wrapping", _) => {
            (integer(), vec![("arg0", t()), ("arg1", t())], t())
        }
        ("bits", "logical_shift_right") => {
            (integer(), vec![("arg0", t()), ("arg1", int())], t())
        }
        ("bits", "lowest_one_mask") => (integer(), vec![("mask", t())], t()),
        ("bits", "is_set") => (
            integer(),
            vec![("value", t()), ("index", int())],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        ("bits", _) => (integer(), vec![("value", t())], int()),
        ("convert", "try_into") => (
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                },
                parameter("U", "TryFrom<T>"),
            ],
            vec![("arg0", t())],
            result(TypeExpr::variable("U"), "NumericConversionError"),
        ),
        ("convert", "round_into") => (
            vec![parameter("U", "Integer")],
            vec![
                ("arg0", TypeExpr::primitive(PrimitiveType::Float)),
                ("arg1", TypeExpr::named("RoundingMode", Vec::new())),
            ],
            result(TypeExpr::variable("U"), "NumericConversionError"),
        ),
        _ => unreachable!("numeric operation without a signature: {path}"),
    };
    let panics = matches!((module, operation), ("bits", "logical_shift_right" | "is_set"));
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        ownership: OwnershipContract {
            parameters: vec![Ownership::Copy; inputs.len()],
            result: Ownership::Owned,
        },
        parameters: inputs
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet {
            effects: if panics {
                vec!["panic".into()]
            } else {
                Vec::new()
            },
            open_row: None,
        },
    }
}

/// The portable core for `wasm32-unknown-unknown` implements only the checked operations.
fn in_portable_core(path: &str) -> bool {
    path.starts_with("base.intrinsics.checked.")
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "整数と変換の演算を出力して確認"
        } else {
            "WebAssembly の実行ファイルに変換できない"
        }
        .into(),
        owner: NAMESPACE.into(),
        evidence: vec![source.into()],
        reopen_condition: "演算の出力か対象の一覧を変える".into(),
    };
    let supported = |source: &str| evidence(Availability::Supported, source);
    let engine = |engine, availability| EngineAvailability {
        engine,
        availability,
    };
    let target = |target: &str, availability| TargetAvailability {
        target: target.into(),
        availability,
    };
    let mut engines = vec![
        engine(Engine::Frontend, supported("compiler/frontend")),
        engine(Engine::LlvmAot, supported("compiler/backend/llvm")),
    ];
    let mut targets = vec![
        target("aarch64-apple-darwin", supported("compiler/backend/llvm")),
        target(
            "wasm32-wasip2",
            evidence(Availability::Unsupported, "runtime/build.rs"),
        ),
    ];
    let mut fixtures = vec![SCHEMES.into(), PROVIDER.into()];
    if in_portable_core(path) {
        fixtures.push(CHECKED_FIXTURE.into());
        for name in [Engine::PublicMir, Engine::Jit, Engine::Wasm] {
            engines.push(engine(name, supported(CHECKED_FIXTURE)));
        }
        targets.push(target(WASM_CORE_TARGET, supported(CHECKED_FIXTURE)));
    } else {
        let fixture = if path.ends_with(".trailing_zeros") {
            fixtures.push(MODULAR_FIXTURE.into());
            MODULAR_FIXTURE
        } else {
            "compiler/frontend"
        };
        engines.push(engine(Engine::PublicMir, supported(fixture)));
        engines.push(engine(
            Engine::Wasm,
            evidence(Availability::Unsupported, "runtime/build.rs"),
        ));
    }
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(format!("{path}.portable-lowering-v1")),
            abi_keys: artifact_abis(path)
                .into_iter()
                .map(|contract| contract.abi_key)
                .collect(),
        },
        availability: AvailabilityContract {
            engines,
            targets,
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures,
            required_engines: vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot],
            owner: NAMESPACE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: LOWERING.into(),
    }
}

fn artifact_abis(path: &str) -> Vec<ArtifactAbiContractV3> {
    let scalar = |scalar| AbiType::Scalar { scalar };
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let parameter = |name: &str, ty| AbiParameter {
        name: name.into(),
        ty,
        ownership: Ownership::Copy,
    };
    let pair = |ty| {
        vec![
            parameter("left", scalar(ty)),
            parameter("right", scalar(ty)),
        ]
    };
    let width = || {
        [
            parameter("is_unsigned", scalar(AbiScalar::I32)),
            parameter("width", scalar(AbiScalar::I32)),
        ]
    };
    let words = [("i64", AbiScalar::I64), ("u64", AbiScalar::U64)];
    let (module, operation) = path
        .strip_prefix("base.intrinsics.")
        .and_then(|rest| rest.split_once('.'))
        .expect("numeric operation path");
    let variants: Vec<(String, Vec<AbiParameter>, AbiType)> = match (module, operation) {
        ("bits", _) => Vec::new(),
        ("checked", "pow" | "shl" | "shr") => {
            let mut parameters = vec![
                parameter("value", scalar(AbiScalar::U64)),
                parameter("count", scalar(AbiScalar::I64)),
            ];
            parameters.extend(width());
            vec![(
                format!("reml_std_math_checked_{operation}_fixed_v1"),
                parameters,
                pointer(),
            )]
        }
        ("checked", _) => {
            let mut fixed = pair(AbiScalar::U64);
            fixed.extend(width());
            words
                .into_iter()
                .map(|(suffix, ty)| {
                    (
                        format!("reml_std_math_checked_{operation}_{suffix}_v1"),
                        pair(ty),
                        pointer(),
                    )
                })
                .chain([(
                    format!("reml_std_math_checked_{operation}_fixed_v1"),
                    fixed,
                    pointer(),
                )])
                .collect()
        }
        ("saturating" | "wrapping", _) => words
            .into_iter()
            .map(|(suffix, ty)| {
                (
                    format!("reml_std_math_{module}_{operation}_{suffix}_v1"),
                    pair(ty),
                    scalar(ty),
                )
            })
            .collect(),
        ("convert", "try_into") => words
            .into_iter()
            .chain([("f64", AbiScalar::F64)])
            .map(|(suffix, ty)| {
                (
                    format!("reml_std_math_try_from_{suffix}_v1"),
                    vec![
                        parameter("value", scalar(ty)),
                        parameter("target", scalar(AbiScalar::I32)),
                    ],
                    pointer(),
                )
            })
            .collect(),
        ("convert", "round_into") => vec![(
            "reml_std_math_round_into_f64_v1".into(),
            vec![
                parameter("value", scalar(AbiScalar::F64)),
                parameter("mode", pointer()),
                parameter("target", scalar(AbiScalar::I32)),
            ],
            pointer(),
        )],
        _ => unreachable!("numeric operation without an ABI: {path}"),
    };
    let provider = |artifact, target: &str, strength, symbol: &str, owner: &str| ArtifactProvider {
        artifact,
        target: target.into(),
        feature_condition: Vec::new(),
        symbol: symbol.into(),
        role: ProviderRole::Canonical,
        strength,
        abi_variant: "std-math-portable-v1".into(),
        source_owner: owner.into(),
        implementation_hook: Some(format!("{path}.portable-lowering-v1")),
    };
    variants
        .into_iter()
        .map(|(symbol, parameters, result)| {
            let mut providers = ["native", "wasm32-wasip2"]
                .map(|target| {
                    provider(
                        ArtifactKind::RustStaticlib,
                        target,
                        ArtifactProviderStrength::StrongRust,
                        &symbol,
                        PROVIDER,
                    )
                })
                .to_vec();
            if in_portable_core(path) {
                providers.push(provider(
                    ArtifactKind::NativeObject,
                    WASM_CORE_TARGET,
                    ArtifactProviderStrength::StrongC,
                    &symbol,
                    "runtime/wasm/portable_core.c",
                ));
            }
            ArtifactAbiContractV3 {
                abi_key: AbiKey::new(format!("abi:value:{path}:{symbol}")),
                owner: AbiOwnerKey::Surface {
                    key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
                },
                logical_operation: path.into(),
                calling_convention: CallingConvention::C,
                shape: AbiShape::Explicit {
                    parameters,
                    result,
                    result_ownership: Ownership::Owned,
                    failure: FailureEnvelope::None,
                },
                providers,
                runtime_owner: PROVIDER.into(),
                native_owner: PROVIDER.into(),
            }
        })
        .collect()
}
