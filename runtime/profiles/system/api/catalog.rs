//! Signal subscription runtime profile contract for `reml-profile-system`.
//!
//! The core `authored_contract()` excludes this surface. The frontend and backend
//! enable it only through an explicit import of a resolved profile artifact.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ExecutionContractV3, ExecutionRouteV3,
    FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};

pub const PROFILE_ID: &str = "reml-profile-system";
pub const PROFILE_NAMESPACE: &str = "profile.system";
pub const ABI_VARIANT: &str = "reml-profile-system-0.1-v1";

const SPEC_OWNER: &str = "runtime/profiles/system/reference.md";
const VALUE_PATHS: &[&str] = &[
    "profile.system.signal.cancellation",
    "profile.system.signal.close",
    "profile.system.signal.receive",
    "profile.system.signal.restore",
    "profile.system.signal.subscribe",
    "profile.system.signal.termination",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = vec![
        opaque_type("SignalSubscription"),
        record_type(
            "SignalOptions",
            vec![
                field("queue_capacity", named("USize"), 0),
                field("coalesce", primitive(PrimitiveType::Bool), 1),
            ],
        ),
        record_type(
            "SignalEvent",
            vec![
                field("signal", named("Signal"), 0),
                field("count", named("USize"), 1),
            ],
        ),
    ];
    surfaces.extend(VALUE_PATHS.iter().map(|path| value_surface(path)));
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
            registration_phase: if surface.category == StdlibCategory::Value {
                RegistrationPhase::DependentValue
            } else {
                RegistrationPhase::StdlibType
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: if surface.category == StdlibCategory::Value {
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_system_contract".into()
            } else {
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_system_types".into()
            },
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = VALUE_PATHS
        .iter()
        .map(|path| execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUE_PATHS.iter().map(|path| abi(path)).collect::<Vec<_>>();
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
        "profile.system.signal.cancellation" => Some("reml_profile_system_signal_cancellation_v1"),
        "profile.system.signal.close" => Some("reml_profile_system_signal_close_v1"),
        "profile.system.signal.receive" => Some("reml_profile_system_signal_receive_v1"),
        "profile.system.signal.restore" => Some("reml_profile_system_signal_restore_v1"),
        "profile.system.signal.subscribe" => Some("reml_profile_system_signal_subscribe_v1"),
        "profile.system.signal.termination" => Some("reml_profile_system_signal_termination_v1"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok| TypeExpr::named("Result", vec![ok, named("SignalError")]);
    let unit = || primitive(PrimitiveType::Unit);
    let (parameters, output, effects, ownership) = match path {
        "profile.system.signal.cancellation" => (
            vec![parameter("subscription", named("SignalSubscription"))],
            named("Cancellation"),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "profile.system.signal.close" => (
            vec![parameter("subscription", named("SignalSubscription"))],
            result(unit()),
            vec!["signal"],
            vec![Ownership::Owned],
        ),
        "profile.system.signal.receive" => (
            vec![
                parameter("subscription", named("SignalSubscription")),
                parameter("cancellation", named("Cancellation")),
            ],
            result(named("SignalEvent")),
            vec!["signal", "io.async"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.system.signal.restore" => (
            vec![
                parameter("subscription", named("SignalSubscription")),
                parameter("signal", named("Signal")),
            ],
            result(unit()),
            vec!["signal"],
            vec![Ownership::BorrowedMut, Ownership::Copy],
        ),
        "profile.system.signal.subscribe" => (
            vec![
                parameter("signals", TypeExpr::named("Set", vec![named("Signal")])),
                parameter("options", named("SignalOptions")),
            ],
            result(named("SignalSubscription")),
            vec!["signal"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.system.signal.termination" => (
            Vec::new(),
            result(named("SignalSubscription")),
            vec!["signal"],
            Vec::new(),
        ),
        _ => unreachable!("fixed profile system path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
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

fn execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-profile-system artifact の versioned ABI で提供".into(),
            owner: "PROFILE-SYSTEM".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI major または provider identity が変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "この runtime-profile slice では未監査".into(),
            owner: "P50-system-process-cli-runtime-profile-multi-layer-gap-001".into(),
            evidence: Vec::new(),
            reopen_condition: "対象 engine/provider fixture を追加する".into(),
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
                supported(Engine::DirectRuntime, "runtime/profiles/system/src/mod.rs"),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.system.signal.unsupported_target".into(),
                        owner: "PROFILE-SYSTEM".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible Wasm/WASI profile host を追加する".into(),
                    },
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "Darwin arm64 signal profile provider staticlib ABI".into(),
                        owner: "PROFILE-SYSTEM".into(),
                        evidence: vec!["runtime/profiles/system/src/mod.rs".into()],
                        reopen_condition: "Darwin provider または ABI が変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.system.signal.unsupported_target".into(),
                        owner: "PROFILE-SYSTEM".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible profile host を追加する".into(),
                    },
                },
            ],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/system/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: "P50-system-process-cli-runtime-profile-multi-layer-gap-001".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn abi(path: &str) -> ArtifactAbiContractV3 {
    let value = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_profile_system_value_v1".into(),
        },
        ownership,
    };
    let parameters = match path {
        "profile.system.signal.cancellation" => vec![value("subscription", Ownership::Borrowed)],
        "profile.system.signal.close" => vec![value("subscription", Ownership::Owned)],
        "profile.system.signal.receive" => vec![
            value("subscription", Ownership::BorrowedMut),
            value("cancellation", Ownership::Borrowed),
        ],
        "profile.system.signal.restore" => vec![
            value("subscription", Ownership::BorrowedMut),
            value("signal", Ownership::Copy),
        ],
        "profile.system.signal.subscribe" => vec![
            value("signals", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.system.signal.termination" => Vec::new(),
        _ => unreachable!("fixed profile system path"),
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
                pointee: "reml_profile_system_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "aarch64-apple-darwin".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed profile system path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: "runtime/profiles/system/src/mod.rs".into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/system/src/mod.rs".into(),
        native_owner: "runtime-profile-artifact:reml-profile-system".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: path
            .rsplit_once('.')
            .map(|(namespace, _)| namespace)
            .unwrap_or(PROFILE_NAMESPACE)
            .into(),
        catalog_family: "profile-system".into(),
        subfamily: Some("signal".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/{PROFILE_ID}:{name}"),
        },
    )
}

fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-system".into(),
        subfamily: Some("signal".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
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
    fn profile_system_catalog_is_independent_complete_and_versioned() {
        let profile = catalog_contract();
        super::super::validate_contract_v3(&profile).expect("profile system contract valid");
        assert_eq!(profile.surfaces.len(), 9);
        assert_eq!(profile.frontend.len(), 9);
        assert_eq!(profile.execution.len(), 6);
        assert_eq!(profile.artifact_abis.len(), 6);
        assert!(profile
            .artifact_abis
            .iter()
            .flat_map(|abi| &abi.providers)
            .all(|provider| provider.abi_variant == ABI_VARIANT));
    }

    #[test]
    fn subscription_ownership_and_explicit_controls_are_fixed() {
        let profile = catalog_contract();
        let signature = |path: &str| {
            profile
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("signature")
        };
        assert_eq!(
            signature("profile.system.signal.cancellation")
                .ownership
                .parameters,
            vec![Ownership::Borrowed]
        );
        assert_eq!(
            signature("profile.system.signal.close")
                .ownership
                .parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("profile.system.signal.receive").parameters.len(),
            2
        );
        assert_eq!(
            signature("profile.system.signal.subscribe")
                .parameters
                .len(),
            2
        );
    }
}
