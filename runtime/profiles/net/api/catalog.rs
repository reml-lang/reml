//! `reml-profile-net` runtime-profile interface contract.
//!
//! The core `authored_contract()` excludes this surface. The frontend and backend
//! enable it only through an explicit import of a resolved profile artifact.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationPhase,
    StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TraitAssociatedType,
    TypeDeclaration, TypeDeclarationKind,
};

pub const PROFILE_ID: &str = "reml-profile-net";
pub const PROFILE_NAMESPACE: &str = "profile.net";
pub const ABI_VARIANT: &str = "reml-profile-net-0.1-v1";
const ABI_VARIANT_V2: &str = "reml-profile-net-0.1-v2";

const SPEC_OWNER: &str = "libraries/std/net/reference.md";
const VALUE_PATHS: &[&str] = &[
    "profile.net.local.bind",
    "profile.net.local.connect",
    "profile.net.tcp.accept",
    "profile.net.tcp.bind",
    "profile.net.tcp.close",
    "profile.net.tcp.connect",
    "profile.net.tcp.local_address",
    "profile.net.tcp.read",
    "profile.net.tcp.shutdown",
    "profile.net.tcp.write",
    "profile.net.udp.bind",
    "profile.net.udp.close",
    "profile.net.udp.local_address",
    "profile.net.udp.receive_from",
    "profile.net.udp.send_to",
];
const SHUTDOWN_VARIANTS: &[&str] = &["Read", "Write", "Both"];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = [
        record_type_surface("LocalSocketName", vec![field("value", named("Str"), 0)]),
        opaque_type_surface("LocalListener"),
        opaque_type_surface("LocalStream"),
        record_type_surface(
            "ListenOptions",
            vec![
                field("backlog", primitive(PrimitiveType::Int), 0),
                field("reuse_address", primitive(PrimitiveType::Bool), 1),
            ],
        ),
        record_type_surface(
            "ConnectOptions",
            vec![
                field("deadline", option(named("Deadline")), 0),
                field("cancellation", named("Cancellation"), 1),
            ],
        ),
        trait_type_surface("SocketResource"),
        sum_type_surface("ShutdownDirection", SHUTDOWN_VARIANTS),
        record_type_surface(
            "UdpOptions",
            vec![
                field("reuse_address", primitive(PrimitiveType::Bool), 0),
                field("broadcast", primitive(PrimitiveType::Bool), 1),
            ],
        ),
        record_type_surface(
            "Datagram",
            vec![
                field("bytes", primitive(PrimitiveType::Bytes), 0),
                field("peer", named("SocketAddress"), 1),
            ],
        ),
    ]
    .into_iter()
    .chain(
        SHUTDOWN_VARIANTS
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor_surface("ShutdownDirection", variant, tag as u32)),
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
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_net_types"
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
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_net_contract".into(),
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
        "profile.net.local.bind" => Some("reml_profile_net_local_bind_v1"),
        "profile.net.local.connect" => Some("reml_profile_net_local_connect_v1"),
        "profile.net.tcp.accept" => Some("reml_profile_net_tcp_accept_v1"),
        "profile.net.tcp.bind" => Some("reml_profile_net_tcp_bind_v1"),
        "profile.net.tcp.close" => Some("reml_profile_net_tcp_close_v2"),
        "profile.net.tcp.connect" => Some("reml_profile_net_tcp_connect_v2"),
        "profile.net.tcp.local_address" => Some("reml_profile_net_tcp_local_address_v1"),
        "profile.net.tcp.read" => Some("reml_profile_net_tcp_read_v1"),
        "profile.net.tcp.shutdown" => Some("reml_profile_net_tcp_shutdown_v1"),
        "profile.net.tcp.write" => Some("reml_profile_net_tcp_write_v1"),
        "profile.net.udp.bind" => Some("reml_profile_net_udp_bind_v1"),
        "profile.net.udp.close" => Some("reml_profile_net_udp_close_v1"),
        "profile.net.udp.local_address" => Some("reml_profile_net_udp_local_address_v1"),
        "profile.net.udp.receive_from" => Some("reml_profile_net_udp_receive_from_v2"),
        "profile.net.udp.send_to" => Some("reml_profile_net_udp_send_to_v2"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok| TypeExpr::named("Result", vec![ok, named("NetError")]);
    let unit = || primitive(PrimitiveType::Unit);
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "profile.net.local.bind" => (
            Vec::new(),
            vec![parameter("name", named("LocalSocketName"))],
            result(named("LocalListener")),
            vec!["net"],
            vec![Ownership::Borrowed],
        ),
        "profile.net.local.connect" => (
            Vec::new(),
            vec![
                parameter("name", named("LocalSocketName")),
                parameter("deadline", option(named("Deadline"))),
            ],
            result(named("LocalStream")),
            vec!["net", "io.async"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.net.tcp.accept" => (
            Vec::new(),
            vec![
                parameter("listener", named("TcpListener")),
                parameter("cancellation", named("Cancellation")),
            ],
            result(TypeExpr::Tuple {
                elements: vec![named("TcpStream"), named("SocketAddress")],
            }),
            vec!["net", "io.async"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.net.tcp.bind" => (
            Vec::new(),
            vec![
                parameter("address", named("SocketAddress")),
                parameter("options", named("ListenOptions")),
            ],
            result(named("TcpListener")),
            vec!["net"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.net.tcp.close" => (
            vec![tp("T", &["SocketResource"])],
            vec![parameter("resource", TypeExpr::variable("T"))],
            result(unit()),
            vec!["net"],
            vec![Ownership::Borrowed],
        ),
        "profile.net.tcp.connect" => (
            Vec::new(),
            vec![
                parameter("address", named("SocketAddress")),
                parameter("options", named("ConnectOptions")),
            ],
            result(named("TcpStream")),
            vec!["net", "io.async"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.net.tcp.local_address" => (
            Vec::new(),
            vec![parameter("listener", named("TcpListener"))],
            result(named("SocketAddress")),
            vec!["net"],
            vec![Ownership::Borrowed],
        ),
        "profile.net.tcp.read" => (
            Vec::new(),
            vec![
                parameter("stream", named("TcpStream")),
                parameter("max_bytes", named("USize")),
                parameter("cancellation", named("Cancellation")),
            ],
            result(primitive(PrimitiveType::Bytes)),
            vec!["net", "io.async"],
            vec![Ownership::BorrowedMut, Ownership::Copy, Ownership::Borrowed],
        ),
        "profile.net.tcp.shutdown" => (
            Vec::new(),
            vec![
                parameter("stream", named("TcpStream")),
                parameter("direction", named("ShutdownDirection")),
            ],
            result(unit()),
            vec!["net"],
            vec![Ownership::BorrowedMut, Ownership::Copy],
        ),
        "profile.net.tcp.write" => (
            Vec::new(),
            vec![
                parameter("stream", named("TcpStream")),
                parameter("bytes", primitive(PrimitiveType::Bytes)),
                parameter("cancellation", named("Cancellation")),
            ],
            result(named("USize")),
            vec!["net", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "profile.net.udp.bind" => (
            Vec::new(),
            vec![
                parameter("address", named("SocketAddress")),
                parameter("options", named("UdpOptions")),
            ],
            result(named("UdpSocket")),
            vec!["net"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.net.udp.close" => (
            Vec::new(),
            vec![parameter("socket", named("UdpSocket"))],
            result(unit()),
            vec!["net"],
            vec![Ownership::Borrowed],
        ),
        "profile.net.udp.local_address" => (
            Vec::new(),
            vec![parameter("socket", named("UdpSocket"))],
            result(named("SocketAddress")),
            vec!["net"],
            vec![Ownership::Borrowed],
        ),
        "profile.net.udp.receive_from" => (
            Vec::new(),
            vec![
                parameter("socket", named("UdpSocket")),
                parameter("limit", named("USize")),
                parameter("deadline", option(named("Deadline"))),
                parameter("cancellation", named("Cancellation")),
            ],
            result(named("Datagram")),
            vec!["net", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Copy,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "profile.net.udp.send_to" => (
            Vec::new(),
            vec![
                parameter("socket", named("UdpSocket")),
                parameter("bytes", primitive(PrimitiveType::Bytes)),
                parameter("peer", named("SocketAddress")),
                parameter("deadline", option(named("Deadline"))),
                parameter("cancellation", named("Cancellation")),
            ],
            result(named("USize")),
            vec!["net", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        _ => unreachable!("fixed profile net path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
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
            reason: "resolved reml-profile-net artifact の versioned ABI で提供".into(),
            owner: "PROFILE-NET".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI major または provider identity が変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "この runtime-profile slice では未監査".into(),
            owner: "P50-network-runtime-profile-multi-layer-gap-001".into(),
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
                supported(Engine::DirectRuntime, "runtime/profiles/net/src/mod.rs"),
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
                        reason: "profile.net.unsupported_target".into(),
                        owner: "PROFILE-NET".into(),
                        evidence: Vec::new(),
                        reopen_condition:
                            "compatible Wasm/WASI profile host と execution 証拠を追加する".into(),
                    },
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "Darwin arm64 profile provider staticlib ABI".into(),
                        owner: "PROFILE-NET".into(),
                        evidence: vec!["runtime/profiles/net/src/mod.rs".into()],
                        reopen_condition: "Darwin provider または ABI が変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.net.unsupported_target".into(),
                        owner: "PROFILE-NET".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible profile host を追加する".into(),
                    },
                },
            ],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/net/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: "P50-network-runtime-profile-multi-layer-gap-001".into(),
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
            pointee: "reml_profile_net_value_v1".into(),
        },
        ownership,
    };
    let descriptor = || AbiParameter {
        name: "descriptor_bundle".into(),
        ty: AbiType::Pointer {
            mutable: false,
            pointee: "reml_profile_net_descriptor_bundle_v1".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let parameters = match path {
        "profile.net.local.bind" => vec![value("name", Ownership::Borrowed)],
        "profile.net.local.connect" => vec![
            value("name", Ownership::Borrowed),
            value("deadline", Ownership::Borrowed),
        ],
        "profile.net.tcp.accept" => vec![
            value("listener", Ownership::BorrowedMut),
            value("cancellation", Ownership::Borrowed),
        ],
        "profile.net.tcp.bind" => vec![
            value("address", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.net.tcp.close" => vec![value("resource", Ownership::Borrowed), descriptor()],
        "profile.net.tcp.connect" => vec![
            value("address", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
            AbiParameter {
                name: "launch_id".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::U64,
                },
                ownership: Ownership::Copy,
            },
        ],
        "profile.net.tcp.local_address" => vec![value("listener", Ownership::Borrowed)],
        "profile.net.tcp.read" => vec![
            value("stream", Ownership::BorrowedMut),
            AbiParameter {
                name: "max_bytes".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::Usize,
                },
                ownership: Ownership::Copy,
            },
            value("cancellation", Ownership::Borrowed),
        ],
        "profile.net.tcp.shutdown" => vec![
            value("stream", Ownership::BorrowedMut),
            value("direction", Ownership::Copy),
        ],
        "profile.net.tcp.write" => vec![
            value("stream", Ownership::BorrowedMut),
            value("bytes", Ownership::Borrowed),
            value("cancellation", Ownership::Borrowed),
        ],
        "profile.net.udp.bind" => vec![
            value("address", Ownership::Borrowed),
            value("options", Ownership::Borrowed),
        ],
        "profile.net.udp.close" => vec![value("socket", Ownership::Borrowed)],
        "profile.net.udp.local_address" => vec![value("socket", Ownership::Borrowed)],
        "profile.net.udp.receive_from" => vec![
            value("socket", Ownership::BorrowedMut),
            AbiParameter {
                name: "limit".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::Usize,
                },
                ownership: Ownership::Copy,
            },
            value("deadline", Ownership::Borrowed),
            value("cancellation", Ownership::Borrowed),
        ],
        "profile.net.udp.send_to" => vec![
            value("socket", Ownership::BorrowedMut),
            value("bytes", Ownership::Borrowed),
            value("peer", Ownership::Borrowed),
            value("deadline", Ownership::Borrowed),
            value("cancellation", Ownership::Borrowed),
        ],
        _ => unreachable!("fixed profile net path"),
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
                pointee: "reml_profile_net_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "aarch64-apple-darwin".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path).expect("fixed profile net path").into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if direct_symbol(path).is_some_and(|symbol| symbol.ends_with("_v2")) {
                ABI_VARIANT_V2
            } else {
                ABI_VARIANT
            }
            .into(),
            source_owner: "runtime/profiles/net/src/mod.rs".into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/net/src/mod.rs".into(),
        native_owner: "runtime-profile-artifact:reml-profile-net".into(),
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
        catalog_family: "profile-net".into(),
        subfamily: path
            .strip_prefix("profile.net.")
            .and_then(|suffix| suffix.split_once('.').map(|(head, _)| head.into())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn opaque_type_surface(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/reml-profile-net:{name}"),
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
        catalog_family: "profile-net".into(),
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
        catalog_family: "profile-net".into(),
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
fn option(inner: TypeExpr) -> TypeExpr {
    TypeExpr::named("Option", vec![inner])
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
fn tp(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_net_catalog_is_independent_complete_and_versioned() {
        let profile = catalog_contract();
        super::super::validate_contract_v3(&profile).expect("profile net contract valid");
        assert_eq!(profile.surfaces.len(), 27);
        assert_eq!(profile.frontend.len(), 27);
        assert_eq!(profile.execution.len(), 15);
        assert_eq!(profile.artifact_abis.len(), 15);
        assert!(profile
            .artifact_abis
            .iter()
            .flat_map(|abi| &abi.providers)
            .all(|provider| provider.abi_variant
                == if provider.symbol.ends_with("_v2") {
                    ABI_VARIANT_V2
                } else {
                    ABI_VARIANT
                }));
    }

    #[test]
    fn close_borrows_and_uses_descriptor_bundle() {
        let profile = catalog_contract();
        let close = profile
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:profile.net.tcp.close")
            .and_then(|entry| entry.signature.as_ref())
            .expect("close signature");
        assert_eq!(close.type_parameters[0].constraints, vec!["SocketResource"]);
        assert_eq!(close.ownership.parameters, vec![Ownership::Borrowed]);
        let abi = profile
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "profile.net.tcp.close")
            .expect("close ABI");
        let AbiShape::Explicit { parameters, .. } = &abi.shape else {
            panic!("explicit ABI")
        };
        assert_eq!(
            parameters.last().expect("descriptor").name,
            "descriptor_bundle"
        );
    }

    #[test]
    fn blocking_operations_carry_explicit_controls() {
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
            signature("profile.net.tcp.accept").parameters[1].name,
            "cancellation"
        );
        assert_eq!(
            signature("profile.net.tcp.read").parameters[1].name,
            "max_bytes"
        );
        assert_eq!(
            signature("profile.net.tcp.connect").parameters[1].name,
            "options"
        );
    }
}
