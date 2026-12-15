//! Representative cases for difficult families before the G2 model freeze.
//!
//! These cases show that one model represents parsing, concurrency, interop,
//! platform, types, layouts, and providers. They remain separate from production consumers.

use crate::stdlib::{
    AbiAdapterId, Availability, AvailabilityContract, AvailabilityEvidence, BuiltinLoweringId,
    CallingConvention, CustomSchemeId, EffectSet, Engine, EngineAvailability, EvidencePolicy,
    FrontendBinding, NativeFallbackPolicyV2, Ownership, OwnershipContract, Parameter,
    PrimitiveType, Signature, Stability, StdlibCategory, TargetAvailability, TypeExpr,
};

use super::*;

pub fn hard_family_representative_contract() -> StdlibContractV3 {
    let parser_type = SurfaceKey::from_category_path(StdlibCategory::Type, "Parser");
    let platform_info = SurfaceKey::from_category_path(StdlibCategory::Type, "PlatformInfo");
    let async_error = SurfaceKey::from_category_path(StdlibCategory::Type, "AsyncErrorKind");
    let actor_stopped =
        SurfaceKey::from_category_path(StdlibCategory::Constructor, "AsyncErrorKind.ActorStopped");
    let parse = SurfaceKey::from_category_path(StdlibCategory::Value, "std.parse.and_then");
    let concurrency =
        SurfaceKey::from_category_path(StdlibCategory::Value, "std.concurrency.actor.spawn_actor");
    let interop = SurfaceKey::from_category_path(StdlibCategory::Value, "std.interop.c.call_ffi");
    let platform = SurfaceKey::from_category_path(
        StdlibCategory::Value,
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
    );

    let surfaces = vec![
        value_surface(&parse, "std.parse.and_then", "parse", "composition"),
        value_surface(
            &concurrency,
            "std.concurrency.actor.spawn_actor",
            "concurrency",
            "actor",
        ),
        value_surface(&interop, "std.interop.c.call_ffi", "interop", "c"),
        value_surface(
            &platform,
            "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
            "platform",
            "mac",
        ),
        type_surface(
            &parser_type,
            "Parser",
            "parse",
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/native/include/reml_parse.h".into(),
            },
        ),
        type_surface(
            &platform_info,
            "PlatformInfo",
            "platform",
            TypeDeclarationKind::Record {
                fields: vec![
                    RecordField {
                        name: "os".into(),
                        ty: TypeExpr::primitive(PrimitiveType::String),
                        layout_index: 0,
                    },
                    RecordField {
                        name: "arch".into(),
                        ty: TypeExpr::primitive(PrimitiveType::String),
                        layout_index: 1,
                    },
                ],
            },
        ),
        type_surface(
            &async_error,
            "AsyncErrorKind",
            "concurrency",
            TypeDeclarationKind::Sum {
                constructors: vec![actor_stopped.clone()],
            },
        ),
        SurfaceCatalogEntry {
            key: actor_stopped.clone(),
            canonical_path: "AsyncErrorKind.ActorStopped".into(),
            category: StdlibCategory::Constructor,
            stability: Stability::Stable,
            namespace: "AsyncErrorKind".into(),
            catalog_family: "concurrency".into(),
            subfamily: Some("errors".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: async_error.clone(),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::DeclarationOrder,
                explicit_tag: None,
            }),
            specification_owner: "libraries/std/concurrency/reference.md".into(),
        },
    ];

    let frontend = vec![
        FrontendSemantics {
            surface_key: parse.clone(),
            signature: Some(parse_signature()),
            binding: FrontendBinding::Custom {
                id: CustomSchemeId::new("std.parse.and_then.scheme-v1"),
            },
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: vec![RegistrationDependency::Surface {
                key: parser_type.clone(),
            }],
            produces: vec![HookOutputKey::new("std.parse.parser-scheme")],
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::CustomScheme,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/parse.rs"
                .into(),
        },
        value_frontend(&concurrency, actor_signature("spawn-actor-model-v1")),
        value_frontend(&interop, interop_signature()),
        value_frontend(
            &platform,
            unary_int_signature("nsstring-utf16-len-model-v1"),
        ),
        declaration_frontend(&parser_type, RegistrationPhase::StdlibType, Vec::new()),
        declaration_frontend(&platform_info, RegistrationPhase::StdlibType, Vec::new()),
        declaration_frontend(&async_error, RegistrationPhase::StdlibType, Vec::new()),
        declaration_frontend(
            &actor_stopped,
            RegistrationPhase::Constructor,
            vec![RegistrationDependency::Surface {
                key: async_error.clone(),
            }],
        ),
    ];

    let concurrency_abi = AbiKey::new("abi:value:std.concurrency.actor.spawn_actor");
    let interop_abi = AbiKey::new("abi:value:std.interop.c.call_ffi");
    let platform_abi =
        AbiKey::new("abi:value:std.platform.mac.cocoa.foundation.nsstring_utf16_len");
    let execution = vec![
        ExecutionContractV3 {
            surface_key: parse,
            route: ExecutionRouteV3::CustomLlvm {
                id: BuiltinLoweringId::new("std.parse.and_then.lowering-v1"),
                abi_keys: Vec::new(),
            },
            availability: supported_availability("parse"),
            evidence_policy: evidence("SIC2-G2 parse representative"),
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: "compiler/backend/llvm/src/codegen.rs::ParseAndThen".into(),
        },
        ExecutionContractV3 {
            surface_key: concurrency.clone(),
            route: ExecutionRouteV3::RuntimeOperation {
                key: RuntimeOperationKey::new("runtime.concurrency.actor.spawn"),
                abi_key: concurrency_abi.clone(),
            },
            availability: supported_availability("concurrency"),
            evidence_policy: evidence("SIC2-G2 concurrency representative"),
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: "compiler/backend/llvm/src/codegen.rs::AsyncSpawnActor".into(),
        },
        ExecutionContractV3 {
            surface_key: interop.clone(),
            route: ExecutionRouteV3::DirectNative {
                abi_key: interop_abi.clone(),
            },
            availability: native_only_availability("interop"),
            evidence_policy: evidence("SIC2-G2 interop representative"),
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: "compiler/backend/llvm/src/codegen.rs::InteropCallFfi".into(),
        },
        ExecutionContractV3 {
            surface_key: platform.clone(),
            route: ExecutionRouteV3::DirectNative {
                abi_key: platform_abi.clone(),
            },
            availability: native_only_availability("platform"),
            evidence_policy: evidence("SIC2-G2 platform representative"),
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: "compiler/backend/llvm/src/codegen.rs::PlatformMacFoundation".into(),
        },
    ];

    let artifact_abis = vec![
        ArtifactAbiContractV3 {
            abi_key: concurrency_abi,
            owner: AbiOwnerKey::Surface { key: concurrency },
            logical_operation: "std.concurrency.actor.spawn_actor".into(),
            calling_convention: CallingConvention::C,
            shape: AbiShape::SignatureDerived {
                signature_id: "spawn-actor-model-v1".into(),
                adapter: Some(AbiAdapterId::new("spawn-actor-runtime-operation-v1")),
            },
            providers: vec![provider(
                ArtifactKind::RustStaticlib,
                "native",
                "reml_std_concurrency_actor_spawn_actor",
                ProviderRole::Internal,
                ArtifactProviderStrength::StrongRust,
                "runtime/src/lib.rs",
            )],
            runtime_owner: "runtime/src/lib.rs".into(),
            native_owner: "not-applicable".into(),
        },
        ArtifactAbiContractV3 {
            abi_key: AbiKey::new("abi:internal:runtime.concurrency.scheduler.enqueue"),
            owner: AbiOwnerKey::InternalOperation {
                key: InternalOperationKey::new("runtime.concurrency.scheduler.enqueue"),
            },
            logical_operation: "runtime.concurrency.scheduler.enqueue".into(),
            calling_convention: CallingConvention::C,
            shape: pointer_call_shape("resume_ptr"),
            providers: vec![provider(
                ArtifactKind::RustStaticlib,
                "native",
                "reml_async_scheduler_enqueue",
                ProviderRole::Internal,
                ArtifactProviderStrength::StrongRust,
                "runtime/src/lib.rs",
            )],
            runtime_owner: "runtime/src/lib.rs".into(),
            native_owner: "runtime/native/src/intrinsics.c".into(),
        },
        ArtifactAbiContractV3 {
            abi_key: interop_abi,
            owner: AbiOwnerKey::Surface { key: interop },
            logical_operation: "std.interop.c.call_ffi".into(),
            calling_convention: CallingConvention::C,
            shape: pointer_call_shape("function_ptr"),
            providers: vec![provider(
                ArtifactKind::HostImport,
                "native",
                "reml_std_interop_c_call_ffi",
                ProviderRole::HostImport,
                ArtifactProviderStrength::Imported,
                "runtime/src/interop.rs",
            )],
            runtime_owner: "runtime/src/interop.rs".into(),
            native_owner: "host dynamic library".into(),
        },
        ArtifactAbiContractV3 {
            abi_key: platform_abi,
            owner: AbiOwnerKey::Surface { key: platform },
            logical_operation: "std.platform.mac.cocoa.foundation.nsstring_utf16_len".into(),
            calling_convention: CallingConvention::C,
            shape: pointer_call_shape("ns_string"),
            providers: vec![
                provider(
                    ArtifactKind::RustStaticlib,
                    "aarch64-apple-darwin",
                    "reml_std_platform_mac_cocoa_foundation_nsstring_utf16_len",
                    ProviderRole::Canonical,
                    ArtifactProviderStrength::PlatformSpecific,
                    "runtime/src/lib.rs",
                ),
                provider(
                    ArtifactKind::NativeArchive,
                    "aarch64-apple-darwin",
                    "reml_std_platform_mac_cocoa_foundation_nsstring_utf16_len",
                    ProviderRole::Canonical,
                    ArtifactProviderStrength::WeakC,
                    "runtime/native/src/std_platform_exports.c",
                ),
            ],
            runtime_owner: "runtime/src/lib.rs".into(),
            native_owner: "runtime/native/src/std_platform_exports.c".into(),
        },
    ];
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn value_surface(
    key: &SurfaceKey,
    path: &str,
    family: &str,
    subfamily: &str,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: key.clone(),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path
            .rsplit_once('.')
            .map_or("std", |(namespace, _)| namespace)
            .into(),
        catalog_family: family.into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: spec_owner(family).into(),
    }
}

fn type_surface(
    key: &SurfaceKey,
    path: &str,
    family: &str,
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: key.clone(),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: family.into(),
        catalog_family: family.into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: spec_owner(family).into(),
    }
}

fn declaration_frontend(
    key: &SurfaceKey,
    phase: RegistrationPhase,
    depends_on: Vec<RegistrationDependency>,
) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: phase,
        depends_on,
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn value_frontend(key: &SurfaceKey, signature: Signature) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: key.clone(),
        signature: Some(signature),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::BaseValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values.rs".into(),
    }
}

fn parse_signature() -> Signature {
    Signature {
        id: "parse-and-then-higher-order-model-v1".into(),
        type_parameters: Vec::new(),
        parameters: vec![Parameter {
            name: "callback".into(),
            ty: TypeExpr::Function {
                parameters: vec![TypeExpr::primitive(PrimitiveType::Any)],
                result: Box::new(TypeExpr::named("Parser", Vec::new())),
                effects: EffectSet {
                    effects: vec!["Parse".into()],
                    open_row: Some("e".into()),
                },
            },
        }],
        result: TypeExpr::named("Parser", Vec::new()),
        effects: EffectSet {
            effects: vec!["Parse".into()],
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed],
            result: Ownership::OpaqueHandle,
        },
    }
}

fn actor_signature(id: &str) -> Signature {
    unary_signature(id, TypeExpr::named("ActorRef", Vec::new()))
}

fn interop_signature() -> Signature {
    unary_signature(
        "interop-call-ffi-pointer-model-v1",
        TypeExpr::primitive(PrimitiveType::Any),
    )
}

fn unary_int_signature(id: &str) -> Signature {
    unary_signature(id, TypeExpr::primitive(PrimitiveType::Int))
}

fn unary_signature(id: &str, result: TypeExpr) -> Signature {
    Signature {
        id: id.into(),
        type_parameters: Vec::new(),
        parameters: vec![Parameter {
            name: "arg0".into(),
            ty: TypeExpr::primitive(PrimitiveType::Any),
        }],
        result,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed],
            result: Ownership::Owned,
        },
    }
}

fn pointer_call_shape(name: &str) -> AbiShape {
    AbiShape::Explicit {
        parameters: vec![AbiParameter {
            name: name.into(),
            ty: AbiType::Pointer {
                mutable: false,
                pointee: "opaque".into(),
            },
            ownership: Ownership::Borrowed,
        }],
        result: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        result_ownership: Ownership::Copy,
        failure: FailureEnvelope::None,
    }
}

fn provider(
    artifact: ArtifactKind,
    target: &str,
    symbol: &str,
    role: ProviderRole,
    strength: ArtifactProviderStrength,
    source_owner: &str,
) -> ArtifactProvider {
    ArtifactProvider {
        artifact,
        target: target.into(),
        feature_condition: Vec::new(),
        symbol: symbol.into(),
        role,
        strength,
        abi_variant: "model-v1".into(),
        source_owner: source_owner.into(),
        implementation_hook: None,
    }
}

fn supported_availability(owner: &str) -> AvailabilityContract {
    AvailabilityContract {
        engines: vec![EngineAvailability {
            engine: Engine::Frontend,
            availability: availability(Availability::Supported, owner),
        }],
        targets: vec![TargetAvailability {
            target: "native".into(),
            availability: availability(Availability::Supported, owner),
        }],
        required_features: Vec::new(),
    }
}

fn native_only_availability(owner: &str) -> AvailabilityContract {
    AvailabilityContract {
        engines: vec![EngineAvailability {
            engine: Engine::DirectRuntime,
            availability: availability(Availability::Supported, owner),
        }],
        targets: vec![
            TargetAvailability {
                target: "native".into(),
                availability: availability(Availability::Supported, owner),
            },
            TargetAvailability {
                target: "wasm".into(),
                availability: availability(Availability::Unsupported, owner),
            },
        ],
        required_features: Vec::new(),
    }
}

fn availability(status: Availability, owner: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: "SIC2-G2 current source characterization".into(),
        owner: format!("SIC2-G2 {owner}"),
        evidence: (status == Availability::Supported)
            .then(|| "compiler/contracts/src/stdlib/v3/representatives.rs".into())
            .into_iter()
            .collect(),
        reopen_condition: "family preflight evidenceで置換する".into(),
    }
}

fn evidence(owner: &str) -> EvidencePolicy {
    EvidencePolicy {
        fixtures: vec!["compiler/contracts/src/stdlib/v3/representatives.rs".into()],
        required_engines: Vec::new(),
        owner: owner.into(),
    }
}

fn spec_owner(family: &str) -> &'static str {
    match family {
        "parse" => "libraries/std/parse/reference.md",
        "concurrency" => "libraries/std/concurrency/reference.md",
        "interop" => "libraries/std/interop/reference.md",
        "platform" => "libraries/std/platform/reference.md",
        _ => "libraries/std/stdlib-overview.md",
    }
}
