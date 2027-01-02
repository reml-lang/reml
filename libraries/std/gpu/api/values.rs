//! `std.gpu` の宣言。GPU の列挙、バッファ、計算の送信と待機。

use crate::stdlib::*;

use super::*;

const FAMILY: &str = "gpu";
const MODULE: &str = "std.gpu";
const SPEC: &str = "libraries/std/gpu/reference.md";
const RUNTIME: &str = "libraries/std/gpu/src/mod.rs";
const METAL_FIXTURE: &str = "tools/reml/tests/fixtures/graphics/system-metal.reml";
const AFFINE_EXAMPLE: &str = "docs/examples/numerics/gpu_affine/main.reml";

/// 公開操作、ランタイムのシンボル、起動時の権限を受け取るか。
const OPERATIONS: &[(&str, &str, bool)] = &[
    ("std.gpu.affine_into", "reml_std_gpu_affine_into_v1", true),
    ("std.gpu.close", "reml_std_gpu_close_v1", false),
    ("std.gpu.devices", "reml_std_gpu_devices_v1", true),
    ("std.gpu.download", "reml_std_gpu_download_v1", true),
    ("std.gpu.open", "reml_std_gpu_open_v1", true),
    ("std.gpu.submit", "reml_std_gpu_submit_v1", false),
    ("std.gpu.upload", "reml_std_gpu_upload_v1", true),
    ("std.gpu.wait", "reml_std_gpu_wait_v1", false),
    ("std.gpu.with_device", "reml_std_gpu_with_device_v1", true),
    ("std.gpu.zeros", "reml_std_gpu_zeros_v1", true),
];

const ERROR_KINDS: &[&str] = &[
    "Unsupported",
    "Unavailable",
    "Denied",
    "InvalidDescriptor",
    "InvalidLimits",
    "InvalidCommands",
    "Busy",
    "Timeout",
    "Closed",
    "ProviderFailure",
];

pub(super) fn values() -> impl Iterator<Item = &'static str> {
    OPERATIONS.iter().map(|(path, _, _)| *path)
}

/// 起動時の権限を引数の最後に受け取るシンボルか。
pub(super) fn takes_launch_id(symbol: &str) -> bool {
    OPERATIONS
        .iter()
        .any(|(_, name, launch)| *launch && *name == symbol)
}

pub fn catalog_contract() -> StdlibContractV3 {
    let integer = || TypeExpr::primitive(PrimitiveType::Int);
    let mut surfaces: Vec<_> = values()
        .map(|path| {
            surface(
                StdlibCategory::Value,
                path,
                MODULE.into(),
                SurfaceDeclaration::ValueIdentity,
            )
        })
        .collect();
    surfaces.extend([
        record(
            "GpuDeviceInfo",
            vec![
                ("id", named("Str")),
                ("name", named("Str")),
                ("backend", named("Str")),
                (
                    "command_codecs",
                    TypeExpr::named("List", vec![named("Str")]),
                ),
                ("max_command_bytes", integer()),
            ],
        ),
        record(
            "DeviceLimits",
            vec![
                ("max_command_bytes", integer()),
                ("max_in_flight_submissions", integer()),
            ],
        ),
        record(
            "CommandBuffer",
            vec![
                ("codec", named("Str")),
                ("bytes", TypeExpr::primitive(PrimitiveType::Bytes)),
            ],
        ),
        record(
            "GpuError",
            vec![
                ("kind", named("GpuErrorKind")),
                ("code", named("Str")),
                ("message", named("Str")),
                (
                    "context",
                    TypeExpr::named("Map", vec![named("Str"), named("Str")]),
                ),
            ],
        ),
        opaque("GpuDevice", &[]),
        opaque("GpuBuffer", &["T"]),
        opaque("Submission", &[]),
        type_surface(
            "GpuErrorKind",
            &[],
            TypeDeclarationKind::Sum {
                constructors: ERROR_KINDS
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("GpuErrorKind::{variant}"),
                        )
                    })
                    .collect(),
            },
        ),
    ]);
    surfaces.extend(ERROR_KINDS.iter().enumerate().map(|(tag, variant)| {
        surface(
            StdlibCategory::Constructor,
            &format!("GpuErrorKind::{variant}"),
            format!("{MODULE}.GpuErrorKind"),
            SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "GpuErrorKind"),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
        )
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let frontend = surfaces
        .iter()
        .map(|surface| {
            let value = surface.category == StdlibCategory::Value;
            FrontendSemantics {
                surface_key: surface.key.clone(),
                signature: value.then(|| signature(&surface.canonical_path)),
                binding: if value {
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
                source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_gpu".into(),
            }
        })
        .collect();

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: values().map(execution).collect(),
        artifact_abis: OPERATIONS
            .iter()
            .map(|(path, symbol, launch)| artifact_abi(path, symbol, *launch))
            .collect(),
    }
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

pub(super) fn signature(path: &str) -> Signature {
    let host_f32 = || TypeExpr::named("Buffer", vec![named("f32")]);
    let gpu_f32 = || TypeExpr::named("GpuBuffer", vec![named("f32")]);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let (parameters, output, effects, ownership) = match path {
        "std.gpu.affine_into" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("dst", gpu_f32()),
                parameter("src", gpu_f32()),
                parameter("scale", named("f32")),
                parameter("offset", named("f32")),
            ],
            result(named("Submission"), named("GpuError")),
            vec!["gpu"],
            vec![
                Ownership::BorrowedMut,
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Copy,
                Ownership::Copy,
            ],
        ),
        "std.gpu.close" => (
            vec![parameter("device", named("GpuDevice"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Owned],
        ),
        "std.gpu.devices" => (
            Vec::new(),
            result(
                TypeExpr::named("List", vec![named("GpuDeviceInfo")]),
                named("GpuError"),
            ),
            vec!["gpu"],
            Vec::new(),
        ),
        "std.gpu.download" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("buffer", gpu_f32()),
            ],
            result(host_f32(), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gpu.open" => (
            vec![
                parameter("device", named("GpuDeviceInfo")),
                parameter("limits", named("DeviceLimits")),
            ],
            result(named("GpuDevice"), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gpu.submit" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("commands", named("CommandBuffer")),
            ],
            result(named("Submission"), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.gpu.upload" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("values", host_f32()),
            ],
            result(gpu_f32(), named("GpuError")),
            vec!["gpu", "panic"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gpu.wait" => (
            vec![
                parameter("submission", named("Submission")),
                parameter("deadline", named("Deadline")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.gpu.with_device" => (
            vec![
                parameter("device", named("GpuDeviceInfo")),
                parameter("limits", named("DeviceLimits")),
                parameter(
                    "body",
                    TypeExpr::Function {
                        parameters: vec![TypeExpr::named("WriteRef", vec![named("GpuDevice")])],
                        result: Box::new(result(TypeExpr::variable("T"), named("GpuError"))),
                        effects: EffectSet {
                            effects: Vec::new(),
                            open_row: Some("e".into()),
                        },
                    },
                ),
            ],
            result(TypeExpr::variable("T"), named("GpuError")),
            vec!["gpu"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.gpu.zeros" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("count", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(gpu_f32(), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        _ => unreachable!("std.gpu の固定した操作"),
    };
    let scoped = path == "std.gpu.with_device";
    Signature {
        id: path.into(),
        type_parameters: scoped
            .then(|| TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            })
            .into_iter()
            .collect(),
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(String::from).collect(),
            open_row: scoped.then(|| "e".into()),
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "対応する GPU の API または対象環境が変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let fixture = match path {
        "std.gpu.close" | "std.gpu.devices" | "std.gpu.open" | "std.gpu.submit"
        | "std.gpu.wait" => METAL_FIXTURE,
        _ => AFFINE_EXAMPLE,
    };
    let unchecked = "GPU の操作は LLVM AOT だけで確かめている";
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
                    &["compiler/frontend/tests/typeck_std_gpu.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムが Metal を呼ぶ",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "macOS arm64 の実機で確かめた",
                    &[fixture],
                ),
                engine(Engine::Jit, Availability::NotAudited, unchecked, &[]),
                engine(
                    Engine::Interpreter,
                    Availability::NotAudited,
                    unchecked,
                    &[],
                ),
                engine(Engine::Wasm, Availability::NotAudited, unchecked, &[]),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64".into(),
                    availability: evidence(Availability::Supported, "Metal を使う", &[fixture]),
                },
                TargetAvailability {
                    target: "other".into(),
                    availability: evidence(
                        Availability::Unsupported,
                        "実行時に `GpuErrorKind.Unsupported` を返す",
                        &[RUNTIME],
                    ),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), fixture.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/gpu.rs".into(),
    }
}

fn abi_key(path: &str) -> AbiKey {
    AbiKey::new(format!("abi:std:gpu:value:{path}"))
}

fn artifact_abi(path: &str, symbol: &str, launch: bool) -> ArtifactAbiContractV3 {
    let value = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let Signature {
        parameters,
        ownership,
        ..
    } = signature(path);
    let parameters = parameters
        .into_iter()
        .zip(ownership.parameters)
        .map(|(parameter, ownership)| AbiParameter {
            name: parameter.name,
            ty: value(),
            ownership,
        })
        .chain(launch.then(|| AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        }))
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
            target: "all-supported-native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-gpu-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/native/generated/v3/gpu.mk".into(),
    }
}

fn surface(
    category: StdlibCategory,
    path: &str,
    namespace: String,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Experimental,
        namespace,
        catalog_family: FAMILY.into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}

fn type_surface(
    name: &str,
    type_parameters: &[&str],
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    surface(
        StdlibCategory::Type,
        name,
        MODULE.into(),
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: type_parameters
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

fn record(name: &str, fields: Vec<(&str, TypeExpr)>) -> SurfaceCatalogEntry {
    let fields = fields
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect();
    type_surface(name, &[], TypeDeclarationKind::Record { fields })
}

fn opaque(name: &str, type_parameters: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        type_parameters,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("{RUNTIME}:{name}"),
        },
    )
}
