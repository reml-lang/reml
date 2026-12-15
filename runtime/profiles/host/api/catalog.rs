//! `reml-profile-host` runtime-profile interface contract.
//!
//! The core `authored_contract()` excludes this catalog. The frontend enables
//! `profile.host` only after identifying the resolved provider artifact.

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

pub const PROFILE_ID: &str = "reml-profile-host";
pub const PROFILE_NAMESPACE: &str = "profile.host";
pub const ABI_VARIANT: &str = "reml-profile-host-source-v2";

const SPEC_OWNER: &str = "runtime/profiles/host/reference.md";
pub(super) const VALUE_PATHS: &[&str] = &[
    "profile.host.capability.instantiate",
    "profile.host.capability.manifest",
    "profile.host.capability.query",
    "profile.host.capability.query_detail",
    "profile.host.capability.request",
    "profile.host.capability.require",
    "profile.host.capability.revoke",
    "profile.host.capability.shutdown",
    "profile.host.event.create_loop",
    "profile.host.event.post",
    "profile.host.event.receive",
    "profile.host.event.resume",
    "profile.host.event.suspend",
    "profile.host.event.terminate",
];
const OPAQUE_TYPES: &[&str] = &[
    "CapabilityManifest",
    "Host",
    "CapabilityGrant",
    "EventLoop",
    "SuspendToken",
];
const HOST_ERROR_KIND_VARIANTS: &[&str] = &[
    "Denied",
    "Unsupported",
    "Unavailable",
    "QuotaExceeded",
    "Timeout",
    "HostFailure",
    "CleanupFailed",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = OPAQUE_TYPES
        .iter()
        .map(|name| opaque_type_surface(name))
        .chain([
            trait_type_surface("HostMessage"),
            sum_type_surface("HostErrorKind", HOST_ERROR_KIND_VARIANTS),
            record_type_surface(
                "HostError",
                vec![
                    field("kind", named("HostErrorKind"), 0),
                    field("message", named("Str"), 1),
                ],
            ),
            opaque_type_surface("EventLoopOptions"),
        ])
        .chain(
            HOST_ERROR_KIND_VARIANTS
                .iter()
                .enumerate()
                .map(|(tag, variant)| constructor_surface("HostErrorKind", variant, tag as u32)),
        )
        .chain(VALUE_PATHS.iter().map(|path| value_surface(path)))
        .collect::<Vec<_>>();
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .filter(|surface| surface.category != StdlibCategory::Value)
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: None,
            binding: FrontendBinding::None,
            registration_phase: if surface.category == StdlibCategory::Constructor {
                RegistrationPhase::Constructor
            } else {
                RegistrationPhase::StdlibType
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_host_types"
                    .into(),
        })
        .chain(VALUE_PATHS.iter().map(|path| FrontendSemantics {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            signature: Some(signature(path)),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_host_contract".into(),
        }))
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = VALUE_PATHS
        .iter()
        .map(|path| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUE_PATHS
        .iter()
        .map(|path| value_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "profile.host.capability.instantiate" => {
            Some("reml_profile_host_capability_instantiate_v2")
        }
        "profile.host.capability.manifest" => Some("reml_profile_host_capability_manifest_v2"),
        "profile.host.capability.query" => Some("reml_profile_host_capability_query_v3"),
        "profile.host.capability.query_detail" => {
            Some("reml_profile_host_capability_query_detail_v2")
        }
        "profile.host.capability.request" => Some("reml_profile_host_capability_request_v2"),
        "profile.host.capability.require" => Some("reml_profile_host_capability_require_v2"),
        "profile.host.capability.revoke" => Some("reml_profile_host_capability_revoke_v2"),
        "profile.host.capability.shutdown" => Some("reml_profile_host_capability_shutdown_v2"),
        "profile.host.event.create_loop" => Some("reml_profile_host_event_loop_v1"),
        "profile.host.event.post" => Some("reml_profile_host_event_post_v2"),
        "profile.host.event.receive" => Some("reml_profile_host_event_receive_v2"),
        "profile.host.event.resume" => Some("reml_profile_host_event_resume_v2"),
        "profile.host.event.suspend" => Some("reml_profile_host_event_suspend_v2"),
        "profile.host.event.terminate" => Some("reml_profile_host_event_terminate_v2"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let unit = primitive(PrimitiveType::Unit);
    let (parameters, output, effects, ownership) = match path {
        "profile.host.capability.instantiate" => (
            vec![parameter("manifest", named("CapabilityManifest"))],
            result(named("Host"), named("HostError")),
            vec!["host"],
            vec![Ownership::Owned],
        ),
        "profile.host.capability.manifest" => (
            Vec::new(),
            named("CapabilityManifest"),
            Vec::new(),
            Vec::new(),
        ),
        "profile.host.capability.query" | "profile.host.capability.query_detail" => (
            vec![
                parameter("host", named("Host")),
                parameter("id", named("CapabilityId")),
            ],
            if path.ends_with(".query_detail") {
                named("CapabilityStatusDetail")
            } else {
                named("CapabilityStatus")
            },
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.host.capability.request" => (
            vec![
                parameter("host", named("Host")),
                parameter("id", named("CapabilityId")),
            ],
            result(named("CapabilityGrant"), named("HostError")),
            vec!["host"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.host.capability.require" => (
            vec![
                parameter("manifest", named("CapabilityManifest")),
                parameter("id", named("CapabilityId")),
                parameter("limits", named("ResourceLimitSet")),
            ],
            named("CapabilityManifest"),
            Vec::new(),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "profile.host.capability.revoke" => (
            vec![
                parameter("host", named("Host")),
                parameter("grant", named("CapabilityGrant")),
            ],
            result(unit.clone(), named("HostError")),
            vec!["host"],
            vec![Ownership::BorrowedMut, Ownership::Owned],
        ),
        "profile.host.capability.shutdown" => (
            vec![parameter("host", named("Host"))],
            result(unit, named("HostError")),
            vec!["host"],
            vec![Ownership::Owned],
        ),
        "profile.host.event.create_loop" => (
            vec![parameter("options", named("EventLoopOptions"))],
            named("EventLoop"),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "profile.host.event.post" => (
            vec![
                parameter("loop", named("EventLoop")),
                parameter("message", TypeExpr::variable("T")),
            ],
            result(unit.clone(), named("HostError")),
            vec!["host"],
            vec![Ownership::BorrowedMut, Ownership::Owned],
        ),
        "profile.host.event.receive" => (
            vec![
                parameter("loop", named("EventLoop")),
                parameter("cancellation", named("Cancellation")),
            ],
            result(TypeExpr::variable("T"), named("HostError")),
            vec!["host", "async"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.host.event.resume" => (
            vec![
                parameter("loop", named("EventLoop")),
                parameter("token", named("SuspendToken")),
            ],
            result(unit.clone(), named("HostError")),
            vec!["host"],
            vec![Ownership::BorrowedMut, Ownership::Owned],
        ),
        "profile.host.event.suspend" => (
            vec![parameter("loop", named("EventLoop"))],
            result(named("SuspendToken"), named("HostError")),
            vec!["host"],
            vec![Ownership::BorrowedMut],
        ),
        "profile.host.event.terminate" => (
            vec![
                parameter("loop", named("EventLoop")),
                parameter("deadline", named("Deadline")),
            ],
            result(unit, named("HostError")),
            vec!["host"],
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed profile host path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: if matches!(
            path,
            "profile.host.event.post" | "profile.host.event.receive"
        ) {
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["HostMessage".into()],
            }]
        } else {
            Vec::new()
        },
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-profile-host artifactのversioned ABIで提供".into(),
            owner: "PROFILE-HOST".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このruntime-profile sliceでは未監査".into(),
            owner: "P50-embedded-host-runtime-profile-multi-layer-gap-001".into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine/provider fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:profile:{PROFILE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, "compiler/analysis/src/typeck/driver.rs"),
                supported(Engine::DirectRuntime, "runtime/profiles/host/src/mod.rs"),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "profile provider staticlib ABI".into(),
                    owner: "PROFILE-HOST".into(),
                    evidence: vec!["runtime/profiles/host/src/mod.rs".into()],
                    reopen_condition: "native profile providerが変化する".into(),
                },
            }],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/host/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: "P50-embedded-host-runtime-profile-multi-layer-gap-001".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn value_abi(path: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership, pointee: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: pointee.into(),
        },
        ownership,
    };
    let value = |name, ownership| pointer(name, ownership, "reml_value");
    let legacy = |name, ownership| pointer(name, ownership, "reml_profile_host_value_v1");
    let id = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let parameters = match path {
        "profile.host.capability.instantiate" => vec![value("manifest", Ownership::Owned)],
        "profile.host.capability.manifest" => Vec::new(),
        "profile.host.capability.query" | "profile.host.capability.query_detail" => {
            vec![value("host", Ownership::Borrowed), id("id")]
        }
        "profile.host.capability.request" => vec![value("host", Ownership::BorrowedMut), id("id")],
        "profile.host.capability.require" => vec![
            value("manifest", Ownership::Borrowed),
            id("id"),
            value("limits", Ownership::Borrowed),
        ],
        "profile.host.capability.revoke" => vec![
            value("host", Ownership::BorrowedMut),
            value("grant", Ownership::Owned),
        ],
        "profile.host.capability.shutdown" => vec![value("host", Ownership::Owned)],
        "profile.host.event.create_loop" => vec![legacy("options", Ownership::Borrowed)],
        "profile.host.event.post" => vec![
            legacy("loop", Ownership::BorrowedMut),
            value("message", Ownership::Owned),
        ],
        "profile.host.event.receive" => vec![
            legacy("loop", Ownership::BorrowedMut),
            value("cancellation", Ownership::Borrowed),
        ],
        "profile.host.event.resume" => vec![
            legacy("loop", Ownership::BorrowedMut),
            value("token", Ownership::Owned),
        ],
        "profile.host.event.suspend" => vec![legacy("loop", Ownership::BorrowedMut)],
        "profile.host.event.terminate" => vec![
            legacy("loop", Ownership::Owned),
            value("deadline", Ownership::Borrowed),
        ],
        _ => unreachable!("fixed profile host path"),
    };
    let legacy_loop_constructor = path == "profile.host.event.create_loop";
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:profile:{PROFILE_ID}:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: if legacy_loop_constructor {
                    "reml_profile_host_value_v1"
                } else {
                    "reml_value"
                }
                .into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path).expect("fixed profile host path").into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if legacy_loop_constructor {
                "reml-profile-host-0.1-v1"
            } else {
                ABI_VARIANT
            }
            .into(),
            source_owner: if legacy_loop_constructor {
                "runtime/profiles/host/src/mod.rs"
            } else {
                "runtime/profiles/host/src/source_abi.rs"
            }
            .into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/host/src/mod.rs".into(),
        native_owner: "runtime-profile-artifact:reml-profile-host".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: if path.contains(".capability.") {
            "profile.host.capability".into()
        } else {
            "profile.host.event".into()
        },
        catalog_family: "profile-host".into(),
        subfamily: path
            .strip_prefix("profile.host.")
            .and_then(|suffix| suffix.split_once('.').map(|(head, _)| head.to_string())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn opaque_type_surface(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/reml-profile-host:{name}"),
        },
    )
}

fn sum_type_surface(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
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

fn trait_type_surface(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Trait {
            associated_types: Vec::<TraitAssociatedType>::new(),
            methods: Vec::new(),
        },
    )
}

fn record_type_surface(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-host".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-host".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

fn primitive(kind: PrimitiveType) -> TypeExpr {
    TypeExpr::primitive(kind)
}

fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_catalog_is_artifact_gated_and_complete() {
        let profile = catalog_contract();
        super::super::validate_contract_v3(&profile).expect("profile host contract valid");
        assert_eq!(profile.surfaces.len(), 30);
        assert_eq!(profile.frontend.len(), 30);
        assert_eq!(profile.execution.len(), 14);
        assert_eq!(profile.artifact_abis.len(), 14);
        assert!(profile
            .surfaces
            .iter()
            .filter(|surface| surface.category == StdlibCategory::Value)
            .all(|surface| surface.canonical_path.starts_with("profile.host.")));
        for frontend in &profile.frontend {
            if let Some(signature) = &frontend.signature {
                signature.validate().expect("valid profile signature");
            }
        }
    }

    #[test]
    fn authority_and_lifecycle_ownership_are_explicit() {
        let profile = catalog_contract();
        let signature = |path: &str| {
            profile
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("profile signature")
        };
        assert_eq!(
            signature("profile.host.capability.instantiate")
                .ownership
                .parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("profile.host.capability.revoke")
                .ownership
                .parameters,
            vec![Ownership::BorrowedMut, Ownership::Owned]
        );
        assert_eq!(
            signature("profile.host.capability.shutdown")
                .ownership
                .parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("profile.host.event.post").type_parameters[0].constraints,
            vec!["HostMessage"]
        );
        assert_eq!(
            signature("profile.host.event.terminate")
                .ownership
                .parameters,
            vec![Ownership::Owned, Ownership::Borrowed]
        );
    }
}
