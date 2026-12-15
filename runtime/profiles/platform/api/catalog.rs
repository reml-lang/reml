//! `reml-profile-platform` runtime-profile interface contract.
//!
//! `std.platform` root operations are available only when the independently
//! resolved platform profile artifact is present. This catalog is deliberately
//! excluded from the core `authored_contract()` aggregate.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ExecutionContractV3,
    ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole,
    RecordField, RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration,
    SurfaceKey, TraitAssociatedType, TypeDeclaration, TypeDeclarationKind,
};

pub const PROFILE_ID: &str = "reml-profile-platform";
pub const PROFILE_NAMESPACE: &str = "std.platform";
pub const ABI_VARIANT: &str = "reml-profile-platform-0.1-v1";

const SPEC_OWNER: &str = "libraries/std/platform/reference.md";
const VALUE_PATHS: &[&str] = &[
    "std.platform.adapter",
    "std.platform.capability",
    "std.platform.capability_detail",
    "std.platform.close",
    "std.platform.invoke",
    "std.platform.open",
    "std.platform.require",
];
pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = vec![
        trait_type_surface("PlatformHandle", Vec::new()),
        trait_type_surface("PortableAdapter", vec![tp("T", &[])]),
        record_type_surface(
            "PlatformError",
            vec![
                field("code", named("Str"), 0),
                field("message", named("Str"), 1),
            ],
        ),
        opaque_type_surface("PlatformOperation", vec![tp("U", &[])]),
        opaque_type_surface("PlatformRequest", vec![tp("T", &[])]),
    ];
    surfaces.extend(VALUE_PATHS.iter().map(|path| value_surface(path)));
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
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_platform_types"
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
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_platform_contract".into(),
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
        "std.platform.adapter" => Some("reml_profile_platform_adapter_v1"),
        "std.platform.capability" => Some("reml_profile_platform_capability_v2"),
        "std.platform.capability_detail" => Some("reml_profile_platform_capability_detail_v1"),
        "std.platform.close" => Some("reml_profile_platform_close_v1"),
        "std.platform.invoke" => Some("reml_profile_platform_invoke_v1"),
        "std.platform.open" => Some("reml_profile_platform_open_v1"),
        "std.platform.require" => Some("reml_profile_platform_require_v2"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "std.platform.adapter" => (
            vec![
                tp("T", &["PlatformHandle"]),
                tp("U", &["PortableAdapter<T>"]),
            ],
            vec![parameter("handle", var("T"))],
            result(
                var("U"),
                TypeExpr::Tuple {
                    elements: vec![var("T"), named("PlatformError")],
                },
            ),
            vec!["platform"],
            vec![Ownership::Owned],
        ),
        "std.platform.capability" | "std.platform.capability_detail" => (
            Vec::new(),
            vec![parameter("id", named("CapabilityId"))],
            if path.ends_with(".capability_detail") {
                named("CapabilityStatusDetail")
            } else {
                named("CapabilityStatus")
            },
            vec!["runtime"],
            vec![Ownership::Borrowed],
        ),
        "std.platform.close" => (
            vec![tp("T", &["PlatformHandle"])],
            vec![parameter("handle", var("T"))],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("PlatformError"),
            ),
            vec!["platform"],
            vec![Ownership::Owned],
        ),
        "std.platform.invoke" => (
            vec![tp("T", &["PlatformHandle"]), tp("U", &[])],
            vec![
                parameter("handle", var("T")),
                parameter(
                    "operation",
                    TypeExpr::named("PlatformOperation", vec![var("U")]),
                ),
            ],
            result(var("U"), named("PlatformError")),
            vec!["platform"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.platform.open" => (
            vec![tp("T", &["PlatformHandle"])],
            vec![parameter(
                "request",
                TypeExpr::named("PlatformRequest", vec![var("T")]),
            )],
            result(var("T"), named("PlatformError")),
            vec!["platform"],
            vec![Ownership::Borrowed],
        ),
        "std.platform.require" => (
            Vec::new(),
            vec![parameter("id", named("CapabilityId"))],
            result(named("CapabilityInfo"), named("AvailabilityError")),
            vec!["runtime"],
            vec![Ownership::Borrowed],
        ),
        _ => unreachable!("fixed platform profile path"),
    };
    Signature {
        id: format!("p50-profile-platform-v1:{path}"),
        type_parameters,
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
            reason: "resolved reml-profile-platform artifactのversioned ABIで提供".into(),
            owner: "PROFILE-PLATFORM".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このruntime-profile sliceでは未監査".into(),
            owner: "P50-interop-platform-runtime-profile-multi-layer-gap-002".into(),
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
                supported(Engine::DirectRuntime, "runtime/profiles/platform/src/mod.rs"),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "Darwin arm64 profile provider staticlib ABI".into(),
                        owner: "PROFILE-PLATFORM".into(),
                        evidence: vec!["runtime/profiles/platform/src/mod.rs".into()],
                        reopen_condition: "Darwin providerまたはABIが変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.platform.unsupported_target".into(),
                        owner: "PROFILE-PLATFORM".into(),
                        evidence: Vec::new(),
                        reopen_condition: "Wasm/WASI providerとexecution証拠を追加する".into(),
                    },
                },
            ],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/platform/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: "P50-interop-platform-runtime-profile-multi-layer-gap-002".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn value_abi(path: &str) -> ArtifactAbiContractV3 {
    let value = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_profile_platform_value_v1".into(),
        },
        ownership,
    };
    let descriptor = || AbiParameter {
        name: "descriptor_bundle".into(),
        ty: AbiType::Pointer {
            mutable: false,
            pointee: "reml_profile_platform_descriptor_bundle_v1".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let capability_id = || AbiParameter {
        name: "id".into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let availability = matches!(
        path,
        "std.platform.capability" | "std.platform.capability_detail" | "std.platform.require"
    );
    let parameters = match path {
        "std.platform.adapter" => vec![value("handle", Ownership::Owned), descriptor()],
        "std.platform.capability" | "std.platform.capability_detail" | "std.platform.require" => {
            vec![
                capability_id(),
                AbiParameter {
                    name: "launch_id".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    },
                    ownership: Ownership::Borrowed,
                },
            ]
        }
        "std.platform.close" => vec![value("handle", Ownership::Owned), descriptor()],
        "std.platform.invoke" => vec![
            value("handle", Ownership::BorrowedMut),
            value("operation", Ownership::Borrowed),
            descriptor(),
        ],
        "std.platform.open" => vec![value("request", Ownership::Borrowed), descriptor()],
        _ => unreachable!("fixed platform profile path"),
    };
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
                pointee: if availability {
                    "reml_value"
                } else {
                    "reml_profile_platform_value_v1"
                }
                .into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "aarch64-apple-darwin".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed platform profile path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if availability {
                "reml-profile-platform-capability-status-v2"
            } else {
                ABI_VARIANT
            }
            .into(),
            source_owner: "runtime/profiles/platform/src/mod.rs".into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/platform/src/mod.rs".into(),
        native_owner: "runtime-profile-artifact:reml-profile-platform".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn opaque_type_surface(name: &str, type_parameters: Vec<TypeParameter>) -> SurfaceCatalogEntry {
    type_surface(
        name,
        type_parameters,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/reml-profile-platform:{name}"),
        },
    )
}

fn trait_type_surface(name: &str, type_parameters: Vec<TypeParameter>) -> SurfaceCatalogEntry {
    type_surface(
        name,
        type_parameters,
        TypeDeclarationKind::Trait {
            associated_types: Vec::<TraitAssociatedType>::new(),
            methods: Vec::new(),
        },
    )
}

fn record_type_surface(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, Vec::new(), TypeDeclarationKind::Record { fields })
}

fn type_surface(
    name: &str,
    type_parameters: Vec<TypeParameter>,
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters,
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn tp(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
    }
}
fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}
fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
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
    fn platform_profile_catalog_is_independent_complete_and_versioned() {
        let profile = catalog_contract();
        super::super::validate_contract_v3(&profile).expect("platform profile contract valid");
        assert_eq!(profile.surfaces.len(), 12);
        assert_eq!(profile.frontend.len(), 12);
        assert_eq!(profile.execution.len(), 7);
        assert_eq!(profile.artifact_abis.len(), 7);
        assert!(profile
            .surfaces
            .iter()
            .filter(|surface| surface.category == StdlibCategory::Value)
            .all(|surface| surface.canonical_path.starts_with("std.platform.")));
        assert!(profile
            .artifact_abis
            .iter()
            .flat_map(|abi| &abi.providers)
            .all(|provider| matches!(
                provider.abi_variant.as_str(),
                ABI_VARIANT | "reml-profile-platform-capability-status-v2"
            )));
    }

    #[test]
    fn generic_operations_require_separate_descriptor_bundle() {
        let profile = catalog_contract();
        for path in [
            "std.platform.adapter",
            "std.platform.close",
            "std.platform.invoke",
            "std.platform.open",
        ] {
            let abi = profile
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .expect("generic operation ABI");
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("explicit ABI")
            };
            assert_eq!(
                parameters.last().expect("descriptor").name,
                "descriptor_bundle"
            );
        }
        let adapter = profile
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.platform.adapter")
            .and_then(|entry| entry.signature.as_ref())
            .expect("adapter signature");
        assert_eq!(adapter.ownership.parameters, vec![Ownership::Owned]);
        assert!(
            matches!(adapter.result, TypeExpr::Named { ref arguments, .. }
            if matches!(arguments.get(1), Some(TypeExpr::Tuple { elements }) if elements.len() == 2))
        );
    }
}
