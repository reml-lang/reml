//! `std.net` values, routes, and ABI for URL, HTTP, TCP, and UDP.
use super::*;
use crate::stdlib::*;

const VALUES: &[(&str, &str, &str)] = &[
    (
        "std.net.addr.format_socket",
        "reml_std_net_addr_format_socket_v1",
        "addr",
    ),
    (
        "std.net.addr.parse_ip",
        "reml_std_net_addr_parse_ip_v1",
        "addr",
    ),
    (
        "std.net.addr.parse_socket",
        "reml_std_net_addr_parse_socket_v1",
        "addr",
    ),
    (
        "std.net.naming.resolve",
        "reml_std_net_naming_resolve_v1",
        "naming",
    ),
    (
        "std.net.naming.resolve_async",
        "reml_std_net_naming_resolve_async_v1",
        "naming",
    ),
    (
        "std.net.naming.error_kind",
        "reml_std_net_naming_error_kind_v1",
        "naming",
    ),
    (
        "std.net.naming.reverse",
        "reml_std_net_naming_reverse_v1",
        "naming",
    ),
    ("std.net.url.parse", "reml_std_net_url_parse_v2", "url"),
    ("std.net.url.build", "reml_std_net_url_build_v2", "url"),
    ("std.net.url.to_text", "Url_u002Eto_text", "url"),
    ("std.net.url.resolve", "reml_std_net_url_resolve_v1", "url"),
    ("std.net.http.client", "reml_std_net_http_client_v1", "http"),
    ("std.net.http.request", "Http_u002Erequest", "http"),
    ("std.net.socket.tcp.connect", "Tcp_u002Econnect", "tcp"),
    ("std.net.socket.tcp.listen", "Tcp_u002Elisten", "tcp"),
    ("std.net.socket.tcp.accept", "Tcp_u002Eaccept", "tcp"),
    ("std.net.socket.tcp.read", "Tcp_u002Eread", "tcp"),
    ("std.net.socket.tcp.write", "Tcp_u002Ewrite", "tcp"),
    ("std.net.socket.tcp.shutdown", "Tcp_u002Eshutdown", "tcp"),
    ("std.net.socket.tcp.close", "Tcp_u002Eclose", "tcp"),
    (
        "std.net.socket.tcp.listener.close",
        "TcpListener_u002Eclose",
        "tcp",
    ),
    ("std.net.socket.udp.bind", "Udp_u002Ebind", "udp"),
    ("std.net.socket.udp.send_to", "Udp_u002Esend_to", "udp"),
    ("std.net.socket.udp.recv_from", "Udp_u002Erecv_from", "udp"),
    ("std.net.socket.udp.close", "Udp_u002Eclose", "udp"),
];
pub fn catalog_contract() -> StdlibContractV3 {
    let surfaces = VALUES
        .iter()
        .map(|(path, _, lane)| SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            canonical_path: (*path).into(),
            category: StdlibCategory::Value,
            stability: Stability::Stable,
            namespace: path.rsplit_once('.').expect("net path").0.into(),
            catalog_family: "net".into(),
            subfamily: Some((*lane).into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::ValueIdentity,
            specification_owner: "libraries/std/net/reference.md".into(),
        })
        .collect::<Vec<_>>();
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: Some(signature(&surface.canonical_path)),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_net".into(),
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|(path, _, _)| execution(path)).collect(),
        artifact_abis: VALUES
            .iter()
            .map(|(path, symbol, _)| abi(path, symbol))
            .collect(),
    }
}

fn signature(path: &str) -> Signature {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let bytes = || TypeExpr::primitive(PrimitiveType::Bytes);
    let net = || vec!["net".to_string()];
    let (parameters, output, effects) = match path {
        "std.net.http.client" => (
            vec![parameter("config", named("ClientConfig"))],
            result(named("Client"), named("HttpError")),
            Vec::new(),
        ),
        "std.net.http.request" => (
            vec![
                parameter("client", named("Client")),
                parameter("request", named("Request")),
            ],
            result(named("Response"), named("HttpError")),
            net(),
        ),
        "std.net.socket.tcp.connect" => (
            vec![parameter("url", named("Url"))],
            result(named("TcpStream"), named("NetError")),
            net(),
        ),
        "std.net.socket.tcp.listen" => (
            vec![parameter("url", named("Url"))],
            result(named("TcpListener"), named("NetError")),
            net(),
        ),
        "std.net.socket.tcp.accept" => (
            vec![parameter("listener", named("TcpListener"))],
            result(
                TypeExpr::Tuple {
                    elements: vec![named("TcpStream"), named("SocketAddr")],
                },
                named("NetError"),
            ),
            net(),
        ),
        "std.net.socket.tcp.read" => (
            vec![
                parameter("stream", named("TcpStream")),
                parameter("max_bytes", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(bytes(), named("NetError")),
            net(),
        ),
        "std.net.socket.tcp.write" => (
            vec![
                parameter("stream", named("TcpStream")),
                parameter("bytes", bytes()),
            ],
            result(TypeExpr::primitive(PrimitiveType::Int), named("NetError")),
            net(),
        ),
        "std.net.socket.tcp.shutdown" => (
            vec![
                parameter("stream", named("TcpStream")),
                parameter("mode", named("ShutdownMode")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("NetError")),
            net(),
        ),
        "std.net.socket.tcp.close" => (
            vec![parameter("stream", named("TcpStream"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("NetError")),
            net(),
        ),
        "std.net.socket.tcp.listener.close" => (
            vec![parameter("listener", named("TcpListener"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("NetError")),
            net(),
        ),
        "std.net.socket.udp.bind" => (
            vec![parameter("url", named("Url"))],
            result(named("UdpSocket"), named("NetError")),
            net(),
        ),
        "std.net.socket.udp.send_to" => (
            vec![
                parameter("socket", named("UdpSocket")),
                parameter("bytes", bytes()),
                parameter("peer", named("SocketAddr")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Int), named("NetError")),
            net(),
        ),
        "std.net.socket.udp.recv_from" => (
            vec![parameter("socket", named("UdpSocket"))],
            result(named("Datagram"), named("NetError")),
            net(),
        ),
        "std.net.addr.format_socket" => (
            vec![parameter("address", named("SocketAddress"))],
            TypeExpr::primitive(PrimitiveType::String),
            Vec::new(),
        ),
        "std.net.addr.parse_ip" => (
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            result(named("IpAddress"), named("AddressError")),
            Vec::new(),
        ),
        "std.net.addr.parse_socket" => (
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            result(named("SocketAddress"), named("AddressError")),
            Vec::new(),
        ),
        "std.net.naming.resolve" | "std.net.naming.resolve_async" => (
            vec![
                parameter("host", TypeExpr::primitive(PrimitiveType::String)),
                parameter(
                    "service",
                    TypeExpr::named("Option", vec![TypeExpr::primitive(PrimitiveType::String)]),
                ),
                parameter("options", named("ResolveOptions")),
            ],
            result(
                TypeExpr::named("List", vec![named("SocketAddress")]),
                named("ResolveError"),
            ),
            if path == "std.net.naming.resolve_async" {
                vec!["net".into(), "io.async".into()]
            } else {
                vec!["net".into()]
            },
        ),
        "std.net.naming.error_kind" => (
            vec![parameter("error", named("ResolveError"))],
            TypeExpr::primitive(PrimitiveType::String),
            Vec::new(),
        ),
        "std.net.naming.reverse" => (
            vec![
                parameter("address", named("IpAddress")),
                parameter(
                    "deadline",
                    TypeExpr::named("Option", vec![named("Deadline")]),
                ),
            ],
            result(
                TypeExpr::primitive(PrimitiveType::String),
                named("ResolveError"),
            ),
            vec!["net".into()],
        ),
        "std.net.url.resolve" => (
            vec![
                parameter("base", named("Url")),
                parameter("reference", TypeExpr::primitive(PrimitiveType::String)),
            ],
            result(named("Url"), named("UrlError")),
            Vec::new(),
        ),
        "std.net.url.parse" => (
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            result(named("Url"), named("UrlError")),
            Vec::new(),
        ),
        "std.net.url.build" => (
            vec![parameter("parts", named("UrlParts"))],
            result(named("Url"), named("UrlError")),
            Vec::new(),
        ),
        "std.net.socket.udp.close" => (
            vec![parameter("socket", named("UdpSocket"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("NetError")),
            vec!["net".into()],
        ),
        "std.net.url.to_text" => (
            vec![parameter("url", named("Url"))],
            TypeExpr::primitive(PrimitiveType::String),
            Vec::new(),
        ),
        _ => unreachable!("unknown std.net value: {path}"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result: output,
        effects: EffectSet {
            effects,
            open_row: None,
        },
    }
}

fn is_p50_test_first(path: &str) -> bool {
    matches!(path, "std.net.socket.udp.close" | "std.net.url.to_text")
}
fn is_p50_url_test(path: &str) -> bool {
    matches!(path, "std.net.url.build" | "std.net.url.parse")
}
fn is_p50_portable_first(path: &str) -> bool {
    matches!(
        path,
        "std.net.addr.format_socket"
            | "std.net.addr.parse_ip"
            | "std.net.addr.parse_socket"
            | "std.net.naming.resolve"
            | "std.net.naming.reverse"
            | "std.net.url.resolve"
    )
}
fn is_n87_addition(path: &str) -> bool {
    matches!(
        path,
        "std.net.naming.resolve_async" | "std.net.naming.error_kind"
    )
}
fn evidence() -> AvailabilityEvidence {
    AvailabilityEvidence {
        status: Availability::Supported,
        reason: "current exact Rust providerを確認".into(),
        owner: "SIC2-W11-net-FG5".into(),
        evidence: vec!["runtime/src/lib.rs".into()],
        reopen_condition: "provider/target capability変更".into(),
    }
}
fn execution(path: &str) -> ExecutionContractV3 {
    let slice_owner = if is_n87_addition(path) {
        "N87"
    } else if is_p50_url_test(path) {
        "P50-network-portable-std-test-only-001-C2"
    } else if is_p50_portable_first(path) {
        "P50-network-portable-std-multi-layer-gap-001-C2"
    } else if is_p50_test_first(path) {
        "P50-net-portable-std-test-only-001-C2"
    } else {
        "SIC2-W11-net-FG5"
    };
    let supported = |source: &str| AvailabilityEvidence {
        status: Availability::Supported,
        reason: if is_p50_url_test(path) {
            "P50 URL parse/build complete signature, native lifecycle, and target boundary verified"
                .into()
        } else if is_p50_test_first(path) {
            "P50 net test-first contractとnative lifecycleを実装・検証済み".into()
        } else {
            "current exact Rust providerを確認".into()
        },
        owner: slice_owner.into(),
        evidence: vec![source.into()],
        reopen_condition: "provider/target capability変更".into(),
    };
    let unsupported = |source: &str| AvailabilityEvidence {
        status: Availability::Unsupported,
        reason:
            "core wasm codegenは保持するが、net capabilityとforeign ownerを含むfull runtimeは未提供"
                .into(),
        owner: slice_owner.into(),
        evidence: vec![source.into()],
        reopen_condition: "wasm net capabilityとruntime archiveが提供された時".into(),
    };
    let (engines, targets, fixtures, required_engines) = if is_n87_addition(path) {
        let fixture = "tools/reml/tests/fixtures/reliability/io/naming_resolver.reml";
        (
            vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: supported(fixture),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: supported(fixture),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: supported("runtime/src/net_address_abi.rs"),
                },
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: unsupported("runtime/build.rs"),
                },
            ],
            vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: supported(fixture),
                },
                TargetAvailability {
                    target: "wasm32-wasip2".into(),
                    availability: unsupported("runtime/build.rs"),
                },
            ],
            vec![fixture.into(), "runtime/src/net_resolver.rs".into()],
            vec![Engine::Frontend, Engine::LlvmAot, Engine::DirectRuntime],
        )
    } else if is_p50_url_test(path) {
        (
            vec![
                EngineAvailability { engine: Engine::Frontend, availability: supported("compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs") },
                EngineAvailability { engine: Engine::PublicMir, availability: supported("tests/examples/runtime_smoke/p50-net-portable-url-aot-smoke.reml") },
                EngineAvailability { engine: Engine::LlvmAot, availability: supported("compiler/backend/llvm/src/builtin_api_routes.rs") },
                EngineAvailability { engine: Engine::DirectRuntime, availability: supported("runtime/src/lib.rs") },
                EngineAvailability { engine: Engine::Wasm, availability: unsupported("reports/build-artifacts/stdlib-rebuild-pipeline/p50-network-portable-url-test-001/portable-net-url-core.wasm") },
            ],
            vec![
                TargetAvailability { target: "aarch64-apple-darwin".into(), availability: supported("reports/build-artifacts/stdlib-rebuild-pipeline/p50-network-portable-url-test-001/portable-net-url") },
                TargetAvailability { target: "wasm32-wasip2".into(), availability: unsupported("runtime/build.rs") },
            ],
            vec![
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs".into(),
                "runtime/src/lib.rs".into(),
                "tests/examples/runtime_smoke/p50-net-portable-url-aot-smoke.reml".into(),
            ],
            vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot, Engine::DirectRuntime],
        )
    } else if is_p50_portable_first(path) {
        (
            vec![
                EngineAvailability { engine: Engine::Frontend, availability: supported("compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs") },
                EngineAvailability { engine: Engine::PublicMir, availability: supported("tests/examples/runtime_smoke/p50-net-portable-second-aot-smoke.reml") },
                EngineAvailability { engine: Engine::LlvmAot, availability: supported("compiler/backend/llvm/src/builtin_api_routes.rs") },
                EngineAvailability { engine: Engine::DirectRuntime, availability: supported("runtime/src/lib.rs") },
                EngineAvailability { engine: Engine::Wasm, availability: unsupported("runtime/build.rs") },
            ],
            vec![
                TargetAvailability { target: "aarch64-apple-darwin".into(), availability: supported("reports/build-artifacts/stdlib-rebuild-pipeline/p50-network-portable-std-multi-layer-gap-001/portable-net-second") },
                TargetAvailability { target: "wasm32-wasip2".into(), availability: unsupported("runtime/build.rs") },
            ],
            vec![
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs".into(),
                "runtime/src/lib.rs".into(),
                "tests/examples/runtime_smoke/p50-net-portable-second-aot-smoke.reml".into(),
            ],
            vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot, Engine::DirectRuntime],
        )
    } else if is_p50_test_first(path) {
        (
            vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: supported("compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"),
                },
                EngineAvailability {
                    engine: Engine::PublicMir,
                    availability: supported("tests/examples/runtime_smoke/p50-net-portable-test-first-aot-smoke.reml"),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: supported("compiler/backend/llvm/src/builtin_api_routes.rs"),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: supported("runtime/src/lib.rs"),
                },
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: unsupported("reports/build-artifacts/stdlib-rebuild-pipeline/p50-net-portable-test-first/portable-net-test-first-core.wasm"),
                },
            ],
            vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: supported("reports/build-artifacts/stdlib-rebuild-pipeline/p50-net-portable-test-first/portable-net-test-first"),
                },
                TargetAvailability {
                    target: "wasm32-wasip2".into(),
                    availability: unsupported("runtime/build.rs"),
                },
            ],
            vec![
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs".into(),
                "runtime/src/lib.rs".into(),
                "tests/examples/runtime_smoke/p50-net-portable-test-first-aot-smoke.reml".into(),
            ],
            vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot, Engine::DirectRuntime],
        )
    } else {
        (
            vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: evidence(),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: evidence(),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: evidence(),
                },
            ],
            vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(),
            }],
            vec!["runtime/src/stdlib/net".into(), "runtime/src/lib.rs".into()],
            Vec::new(),
        )
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: AvailabilityContract {
            engines,
            targets,
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures,
            required_engines,
            owner: slice_owner.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "runtime/src/lib.rs".into(),
    }
}
#[derive(Clone, Copy)]
enum P {
    Ptr,
    Str,
    I64,
}
fn params(path: &str) -> Vec<P> {
    match path {
        "std.net.url.parse" | "std.net.addr.parse_ip" | "std.net.addr.parse_socket" => vec![P::Str],
        "std.net.url.resolve" => vec![P::Ptr, P::Str],
        "std.net.naming.resolve" | "std.net.naming.resolve_async" => vec![P::Str, P::Ptr, P::Ptr],
        "std.net.naming.reverse" => vec![P::Ptr, P::Ptr],
        "std.net.url.build"
        | "std.net.url.to_text"
        | "std.net.naming.error_kind"
        | "std.net.addr.format_socket"
        | "std.net.http.client"
        | "std.net.socket.tcp.connect"
        | "std.net.socket.tcp.listen"
        | "std.net.socket.tcp.accept"
        | "std.net.socket.tcp.close"
        | "std.net.socket.tcp.listener.close"
        | "std.net.socket.udp.bind"
        | "std.net.socket.udp.recv_from"
        | "std.net.socket.udp.close" => vec![P::Ptr],
        "std.net.http.request" | "std.net.socket.tcp.write" | "std.net.socket.tcp.shutdown" => {
            vec![P::Ptr, P::Ptr]
        }
        "std.net.socket.tcp.read" => vec![P::Ptr, P::I64],
        "std.net.socket.udp.send_to" => vec![P::Ptr, P::Ptr, P::Ptr],
        _ => unreachable!(),
    }
}
fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let parameters = params(path)
        .into_iter()
        .enumerate()
        .map(|(index, p)| AbiParameter {
            name: format!("arg{index}"),
            ty: match p {
                P::Ptr => AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                },
                P::Str => AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                P::I64 => AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
            },
            ownership: if matches!(p, P::Ptr) {
                Ownership::Borrowed
            } else {
                Ownership::Copy
            },
        })
        .collect();
    let result = if matches!(
        path,
        "std.net.url.to_text" | "std.net.addr.format_socket" | "std.net.naming.error_kind"
    ) {
        AbiType::Struct {
            layout_id: "reml_string_t".into(),
        }
    } else {
        AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        }
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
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
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if is_p50_url_test(path) {
                "std-net-v2"
            } else {
                "std-net-v1"
            }
            .into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/stdlib/net".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn net_values_classify_25_entries_into_six_lanes() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 25);
        assert_eq!(c.artifact_abis.len(), 25);
        // 署名がないと、効果の検査と、関数の値を通した失敗の変換が抜ける。
        assert!(c.frontend.iter().all(|entry| entry.signature.is_some()));
        assert!(c
            .execution
            .iter()
            .all(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. })));
        let to_text = c
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.net.url.to_text")
            .expect("Url.to_text ABI");
        assert!(matches!(
            &to_text.shape,
            AbiShape::Explicit {
                result: AbiType::Struct { layout_id },
                ..
            } if layout_id == "reml_string_t"
        ));

        let lanes = c
            .surfaces
            .iter()
            .filter_map(|surface| surface.subfamily.as_deref())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            lanes,
            ["addr", "http", "naming", "tcp", "udp", "url"].into()
        );

        let resolve = c
            .frontend
            .iter()
            .find(|entry| {
                entry.surface_key
                    == SurfaceKey::from_category_path(
                        StdlibCategory::Value,
                        "std.net.naming.resolve",
                    )
            })
            .and_then(|entry| entry.signature.as_ref())
            .expect("naming.resolve signature");
        assert_eq!(resolve.parameters.len(), 3);
        assert_eq!(resolve.effects.effects, vec!["net"]);

        let format_socket = c
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.net.addr.format_socket")
            .expect("addr.format_socket ABI");
        assert!(matches!(
            &format_socket.shape,
            AbiShape::Explicit {
                parameters,
                result: AbiType::Struct { layout_id },
                ..
            } if parameters.len() == 1 && layout_id == "reml_string_t"
        ));
    }
}
