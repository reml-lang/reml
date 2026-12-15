//! `reml-official-net` package contract through the third HTTP, TLS, and WebSocket group.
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

pub const PACKAGE_ID: &str = "reml-official-net";
pub const PACKAGE_NAMESPACE: &str = "official.net";
pub const ABI_VARIANT: &str = "reml-official-net-0.1-v1";

const SPEC_OWNER: &str = "libraries/plugins/net/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_net.rs";
const SCOPE: &str = "P50-network-official-package-multi-layer-gap-003";
const VALUES: &[&str] = &[
    "official.net.http.body",
    "official.net.http.body_stream",
    "official.net.http.client",
    "official.net.http.close",
    "official.net.http.get",
    "official.net.http.get_json",
    "official.net.http.header",
    "official.net.http.query",
    "official.net.http.read_body",
    "official.net.http.request",
    "official.net.http.send",
    "official.net.tls.client",
    "official.net.tls.close",
    "official.net.tls.connect",
    "official.net.tls.negotiated_protocol",
    "official.net.tls.peer_certificate",
    "official.net.websocket.close",
    "official.net.websocket.connect",
    "official.net.websocket.ping",
    "official.net.websocket.receive",
    "official.net.websocket.send",
    "official.net.websocket.upgrade",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        alias_type("Body", bytes()),
        opaque_type("BodyReader"),
        alias_type("ClientOptions", named("ClientConfig")),
        alias_type("HeaderName", string()),
        record_type(
            "RequestOptions",
            vec![
                field("max_body_bytes", named("UInt"), 0),
                field("max_json_depth", named("UInt"), 1),
                field("cancellation", named("Cancellation"), 2),
            ],
        ),
        record_type(
            "TlsClientOptions",
            vec![
                field("use_system_roots", boolean(), 0),
                field("alpn_protocols", TypeExpr::named("List", vec![string()]), 1),
                field("max_certificate_bytes", named("UInt"), 2),
            ],
        ),
        opaque_type("TlsClient"),
        opaque_type("TlsStream"),
        opaque_type("TlsError"),
        record_type(
            "CertificateInfo",
            vec![
                field("subject", string(), 0),
                field("issuer", string(), 1),
                field("dns_names", TypeExpr::named("List", vec![string()]), 2),
                field("valid_from_unix_seconds", named("Int"), 3),
                field("valid_to_unix_seconds", named("Int"), 4),
                field("der_sha256", string(), 5),
            ],
        ),
        record_type(
            "WebSocketOptions",
            vec![
                field("max_frame_bytes", named("UInt"), 0),
                field("max_message_bytes", named("UInt"), 1),
                field("receive_queue_capacity", named("UInt"), 2),
                field("subprotocols", TypeExpr::named("List", vec![string()]), 3),
                field("cancellation", named("Cancellation"), 4),
            ],
        ),
        opaque_type("WebSocket"),
        opaque_type("WebSocketError"),
        sum_type("Message", &["Text", "Binary"]),
        alias_type("CloseCode", named("UInt")),
    ]);
    surfaces.extend([
        payload_constructor("Message", "Text", string(), 0),
        payload_constructor("Message", "Binary", bytes(), 1),
    ]);
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend =
        surfaces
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
                    "compiler/analysis/src/typeck/driver.rs::apply_official_net_package_contract"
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
        "official.net.http.body" => Some("reml_official_net_http_body_v1"),
        "official.net.http.body_stream" => Some("reml_official_net_http_body_stream_v1"),
        "official.net.http.client" => Some("reml_official_net_http_client_v2"),
        "official.net.http.close" => Some("reml_official_net_http_close_v1"),
        "official.net.http.get" => Some("reml_official_net_http_get_v1"),
        "official.net.http.get_json" => Some("reml_official_net_http_get_json_v1"),
        "official.net.http.header" => Some("reml_official_net_http_header_v1"),
        "official.net.http.query" => Some("reml_official_net_http_query_v1"),
        "official.net.http.read_body" => Some("reml_official_net_http_read_body_v1"),
        "official.net.http.request" => Some("reml_official_net_http_request_v1"),
        "official.net.http.send" => Some("reml_official_net_http_send_v2"),
        "official.net.tls.client" => Some("reml_official_net_tls_client_v1"),
        "official.net.tls.close" => Some("reml_official_net_tls_close_v1"),
        "official.net.tls.connect" => Some("reml_official_net_tls_connect_v1"),
        "official.net.tls.negotiated_protocol" => {
            Some("reml_official_net_tls_negotiated_protocol_v1")
        }
        "official.net.tls.peer_certificate" => Some("reml_official_net_tls_peer_certificate_v1"),
        "official.net.websocket.close" => Some("reml_official_net_websocket_close_v1"),
        "official.net.websocket.connect" => Some("reml_official_net_websocket_connect_v1"),
        "official.net.websocket.ping" => Some("reml_official_net_websocket_ping_v1"),
        "official.net.websocket.receive" => Some("reml_official_net_websocket_receive_v1"),
        "official.net.websocket.send" => Some("reml_official_net_websocket_send_v1"),
        "official.net.websocket.upgrade" => Some("reml_official_net_websocket_upgrade_v1"),
        _ => None,
    }
}

fn named(path: &str) -> TypeExpr {
    TypeExpr::named(path, Vec::new())
}

fn string() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::String)
}

fn bytes() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::Bytes)
}

fn boolean() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::Bool)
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
        namespace: match category {
            StdlibCategory::Value => path
                .rsplit_once('.')
                .map(|(namespace, _)| namespace)
                .unwrap_or(PACKAGE_NAMESPACE)
                .into(),
            StdlibCategory::Constructor => format!(
                "{PACKAGE_NAMESPACE}.{}",
                path.split_once("::")
                    .map(|(owner, _)| owner)
                    .unwrap_or(path)
            ),
            _ => PACKAGE_NAMESPACE.into(),
        },
        catalog_family: "official-net".into(),
        subfamily: path
            .strip_prefix("official.net.")
            .and_then(|rest| rest.split_once('.').map(|(family, _)| family.to_string())),
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Value,
        SurfaceDeclaration::ValueIdentity,
    )
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    surface(
        name,
        StdlibCategory::Type,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
    )
}

fn alias_type(name: &str, target: TypeExpr) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Alias { target })
}

fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("{RUNTIME_OWNER}::{name}"),
        },
    )
}

fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn sum_type(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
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

fn payload_constructor(
    owner: &str,
    variant: &str,
    payload: TypeExpr,
    tag: u32,
) -> SurfaceCatalogEntry {
    surface(
        &format!("{owner}::{variant}"),
        StdlibCategory::Constructor,
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: vec![payload],
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}

fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn result_with(ok: TypeExpr, error: &str) -> TypeExpr {
    TypeExpr::named("Result", vec![ok, named(error)])
}

fn result(ok: TypeExpr) -> TypeExpr {
    result_with(ok, "HttpError")
}

fn signature(path: &str) -> Signature {
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "official.net.http.body" => (
            Vec::new(),
            vec![
                parameter("request", named("Request")),
                parameter("body", named("Body")),
            ],
            named("Request"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.net.http.body_stream" => (
            Vec::new(),
            vec![parameter("response", named("Response"))],
            named("BodyReader"),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "official.net.http.client" => (
            Vec::new(),
            vec![parameter("options", named("ClientOptions"))],
            result(named("Client")),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "official.net.http.close" => (
            Vec::new(),
            vec![parameter("response", named("Response"))],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec!["net".into()],
            vec![Ownership::Owned],
        ),
        "official.net.http.get" => (
            Vec::new(),
            vec![
                parameter("client", named("Client")),
                parameter("url", named("Url")),
                parameter("options", named("RequestOptions")),
            ],
            result(named("Response")),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 3],
        ),
        "official.net.http.get_json" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["JsonDecode".into()],
            }],
            vec![
                parameter("client", named("Client")),
                parameter("url", named("Url")),
                parameter("options", named("RequestOptions")),
            ],
            result(TypeExpr::variable("T")),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 3],
        ),
        "official.net.http.header" => (
            Vec::new(),
            vec![
                parameter("request", named("Request")),
                parameter("name", named("HeaderName")),
                parameter("value", string()),
            ],
            named("Request"),
            Vec::new(),
            vec![Ownership::Borrowed; 3],
        ),
        "official.net.http.query" => (
            Vec::new(),
            vec![
                parameter("request", named("Request")),
                parameter("name", string()),
                parameter("value", string()),
            ],
            named("Request"),
            Vec::new(),
            vec![Ownership::Borrowed; 3],
        ),
        "official.net.http.read_body" => (
            Vec::new(),
            vec![
                parameter("response", named("Response")),
                parameter("limit", named("UInt")),
            ],
            result(bytes()),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.net.http.request" => (
            Vec::new(),
            vec![
                parameter("method", named("HttpMethod")),
                parameter("url", named("Url")),
            ],
            named("Request"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.net.http.send" => (
            Vec::new(),
            vec![
                parameter("client", named("Client")),
                parameter("request", named("Request")),
                parameter("options", named("RequestOptions")),
            ],
            result(named("Response")),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 3],
        ),
        "official.net.tls.client" => (
            Vec::new(),
            vec![parameter("options", named("TlsClientOptions"))],
            result_with(named("TlsClient"), "TlsError"),
            vec!["security".into()],
            vec![Ownership::Borrowed],
        ),
        "official.net.tls.close" => (
            Vec::new(),
            vec![parameter("stream", named("TlsStream"))],
            result_with(TypeExpr::primitive(PrimitiveType::Unit), "TlsError"),
            vec!["net".into()],
            vec![Ownership::Owned],
        ),
        "official.net.tls.connect" => (
            Vec::new(),
            vec![
                parameter("client", named("TlsClient")),
                parameter("stream", named("TcpStream")),
                parameter("server_name", string()),
                parameter(
                    "deadline",
                    TypeExpr::named("Option", vec![named("Deadline")]),
                ),
            ],
            result_with(named("TlsStream"), "TlsError"),
            vec!["net".into(), "security".into()],
            vec![
                Ownership::Borrowed,
                Ownership::Owned,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.net.tls.negotiated_protocol" => (
            Vec::new(),
            vec![parameter("stream", named("TlsStream"))],
            TypeExpr::named("Option", vec![string()]),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "official.net.tls.peer_certificate" => (
            Vec::new(),
            vec![parameter("stream", named("TlsStream"))],
            result_with(named("CertificateInfo"), "TlsError"),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "official.net.websocket.close" => (
            Vec::new(),
            vec![
                parameter("socket", named("WebSocket")),
                parameter("code", named("CloseCode")),
                parameter("reason", string()),
            ],
            result_with(TypeExpr::primitive(PrimitiveType::Unit), "WebSocketError"),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Owned, Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.net.websocket.connect" => (
            Vec::new(),
            vec![
                parameter("url", named("Url")),
                parameter("options", named("WebSocketOptions")),
            ],
            result_with(named("WebSocket"), "WebSocketError"),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 2],
        ),
        "official.net.websocket.ping" => (
            Vec::new(),
            vec![
                parameter("socket", named("WebSocket")),
                parameter("payload", bytes()),
            ],
            result_with(TypeExpr::primitive(PrimitiveType::Unit), "WebSocketError"),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 2],
        ),
        "official.net.websocket.receive" => (
            Vec::new(),
            vec![
                parameter("socket", named("WebSocket")),
                parameter("cancellation", named("Cancellation")),
            ],
            result_with(
                TypeExpr::named("Option", vec![named("Message")]),
                "WebSocketError",
            ),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 2],
        ),
        "official.net.websocket.send" => (
            Vec::new(),
            vec![
                parameter("socket", named("WebSocket")),
                parameter("message", named("Message")),
                parameter("cancellation", named("Cancellation")),
            ],
            result_with(TypeExpr::primitive(PrimitiveType::Unit), "WebSocketError"),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Borrowed; 3],
        ),
        "official.net.websocket.upgrade" => (
            Vec::new(),
            vec![
                parameter("request", named("Request")),
                parameter("options", named("WebSocketOptions")),
            ],
            result_with(
                TypeExpr::named("Tuple", vec![named("Response"), named("WebSocket")]),
                "WebSocketError",
            ),
            vec!["net".into(), "io.async".into()],
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed official.net path"),
    };
    Signature {
        id: path.into(),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects,
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn parameters_len(path: &str) -> usize {
    match path {
        "official.net.http.body" => 2,
        "official.net.http.body_stream"
        | "official.net.http.client"
        | "official.net.http.close"
        | "official.net.tls.client"
        | "official.net.tls.close"
        | "official.net.tls.negotiated_protocol"
        | "official.net.tls.peer_certificate" => 1,
        "official.net.http.read_body" | "official.net.http.request" => 2,
        "official.net.http.get"
        | "official.net.http.get_json"
        | "official.net.http.header"
        | "official.net.http.query"
        | "official.net.http.send" => 3,
        "official.net.tls.connect" => 4,
        "official.net.websocket.connect"
        | "official.net.websocket.ping"
        | "official.net.websocket.receive"
        | "official.net.websocket.upgrade" => 2,
        "official.net.websocket.close" | "official.net.websocket.send" => 3,
        _ => unreachable!("fixed official.net path"),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence =
        |status, engine, reason: &str, owner: &str, evidence: Vec<String>| EngineAvailability {
            engine,
            availability: AvailabilityEvidence {
                status,
                reason: reason.into(),
                owner: owner.into(),
                evidence,
                reopen_condition: "provider、package ABI、またはtarget claimが変化する".into(),
            },
        };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                evidence(Availability::Supported, Engine::Frontend, "resolved package artifactだけが公開surfaceを有効化", SCOPE, vec![SPEC_OWNER.into()]),
                evidence(Availability::Supported, Engine::DirectRuntime, "versioned Rust provider", "PKG-OFFICIAL-NET", vec![RUNTIME_OWNER.into()]),
                evidence(Availability::Supported, Engine::LlvmAot, "direct symbol route", "PKG-OFFICIAL-NET", vec!["compiler/backend/llvm/src/builtin_api_routes.rs".into()]),
                evidence(Availability::NotAudited, Engine::Jit, "このsliceでは未監査", SCOPE, Vec::new()),
                evidence(Availability::NotAudited, Engine::Interpreter, "このsliceでは未監査", SCOPE, Vec::new()),
                evidence(Availability::Unsupported, Engine::Wasm, "package ABI providerがない", SCOPE, Vec::new()),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "native conformance provider".into(),
                        owner: "PKG-OFFICIAL-NET".into(),
                        evidence: vec![RUNTIME_OWNER.into()],
                        reopen_condition: "native providerまたはABIが変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "wasm32-wasi".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "package ABI providerがない".into(),
                        owner: SCOPE.into(),
                        evidence: Vec::new(),
                        reopen_condition: "Wasm package providerとfixtureを追加する".into(),
                    },
                },
                TargetAvailability {
                    target: "other".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::NotAudited,
                        reason: "macOS arm64証拠を外挿しない".into(),
                        owner: SCOPE.into(),
                        evidence: Vec::new(),
                        reopen_condition: "target固有fixtureを追加する".into(),
                    },
                },
            ],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME_OWNER.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: SCOPE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol"
                .into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let ownership = signature(path).ownership.parameters;
    let parameters = ownership
        .into_iter()
        .enumerate()
        .map(|(index, ownership)| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            ownership,
        })
        .collect::<Vec<_>>();
    assert_eq!(parameters.len(), parameters_len(path));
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
            symbol: direct_symbol(path).expect("fixed official.net path").into(),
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
    fn official_net_defines_22_values_15_types_and_two_constructors_outside_core() {
        let contract = catalog_contract();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Value)
                .count(),
            22
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Type)
                .count(),
            15
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Constructor)
                .count(),
            2
        );
        assert_eq!(contract.execution.len(), 22);
        assert_eq!(contract.artifact_abis.len(), 22);
    }

    #[test]
    fn signatures_consume_responses_and_borrow_builders() {
        assert_eq!(
            signature("official.net.http.body_stream")
                .ownership
                .parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("official.net.http.close").ownership.parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("official.net.http.header").ownership.parameters,
            vec![Ownership::Borrowed; 3]
        );
        assert_eq!(
            signature("official.net.http.send").ownership.parameters,
            vec![Ownership::Borrowed; 3]
        );
        assert_eq!(
            signature("official.net.tls.connect").ownership.parameters,
            vec![
                Ownership::Borrowed,
                Ownership::Owned,
                Ownership::Borrowed,
                Ownership::Borrowed
            ]
        );
        assert_eq!(
            signature("official.net.websocket.close")
                .ownership
                .parameters,
            vec![Ownership::Owned, Ownership::Borrowed, Ownership::Borrowed]
        );
        assert_eq!(
            signature("official.net.websocket.upgrade")
                .ownership
                .parameters,
            vec![Ownership::Owned, Ownership::Borrowed]
        );
    }

    #[test]
    fn checked_in_package_artifact_preserves_identity() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-net.json"
        ))
        .expect("official net artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        assert_eq!(value["values"].as_array().map(Vec::len), Some(22));
        assert_eq!(value["types"].as_array().map(Vec::len), Some(15));
        assert_eq!(value["constructorCount"], 2);
        let routes = value["abi"]["routes"]
            .as_array()
            .expect("official net routes");
        for route in routes {
            let path = route["path"].as_str().expect("official net route path");
            assert_eq!(route["symbol"].as_str(), direct_symbol(path), "{path}");
        }
    }
}
