//! `std.net.http.server` の宣言。HTTP の要求の受付、ルート、入力の復号、応答の生成。

use crate::stdlib::*;

use super::*;

const MODULE: &str = "std.net.http.server";
const SPEC: &str = "libraries/std/net/http-server.md";
const RUNTIME: &str = "libraries/std/net/src/http_server/mod.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/std_net_http_server.reml";

pub const RESPONSE_STATUS_FROM_INT: &str = "std.net.http.server.ResponseStatus.from_int";
pub const HTTP_SERVER_SERVE_AT: &str = "std.net.http.server.serve_at";
pub const HTTP_SERVER_ROUTE: &str = "std.net.http.server.route";
pub const HTTP_SERVER_GET: &str = "std.net.http.server.get";
pub const HTTP_SERVER_POST: &str = "std.net.http.server.post";
pub const RESPONSE_STATUS_OTHER_TAG: u32 = 0;
pub const NAMED_RESPONSE_STATUSES: &[(&str, u32)] = &[
    ("Ok", 200),
    ("Created", 201),
    ("NoContent", 204),
    ("SeeOther", 303),
    ("BadRequest", 400),
    ("NotFound", 404),
    ("InternalServerError", 500),
];

/// 公開操作、ランタイムのシンボル、起動時の権限を受け取るか。
const OPERATIONS: &[(&str, &str, bool)] = &[
    (
        RESPONSE_STATUS_FROM_INT,
        "reml_std_net_http_server_response_status_from_int_v1",
        false,
    ),
    (
        "std.net.http.server.close",
        "reml_std_net_http_server_close_v1",
        false,
    ),
    (
        "std.net.http.server.form",
        "reml_std_net_http_server_form_v1",
        false,
    ),
    (HTTP_SERVER_GET, "reml_std_net_http_server_get_v1", false),
    (
        "std.net.http.server.header",
        "reml_std_net_http_server_header_v1",
        false,
    ),
    (
        "std.net.http.server.html",
        "reml_std_net_http_server_html_v1",
        false,
    ),
    (
        "std.net.http.server.input_error",
        "reml_std_net_http_server_input_error_v1",
        false,
    ),
    (
        "std.net.http.server.json",
        "reml_std_net_http_server_json_v1",
        false,
    ),
    (
        "std.net.http.server.json_body",
        "reml_std_net_http_server_json_body_v1",
        false,
    ),
    (
        "std.net.http.server.listen",
        "reml_std_net_http_server_listen_v1",
        true,
    ),
    (HTTP_SERVER_POST, "reml_std_net_http_server_post_v1", false),
    (
        "std.net.http.server.query",
        "reml_std_net_http_server_query_v1",
        false,
    ),
    (
        "std.net.http.server.read_body",
        "reml_std_net_http_server_read_body_v1",
        false,
    ),
    (
        "std.net.http.server.redirect",
        "reml_std_net_http_server_redirect_v1",
        false,
    ),
    (
        "std.net.http.server.require_one",
        "reml_std_net_http_server_require_one_v1",
        false,
    ),
    (
        HTTP_SERVER_ROUTE,
        "reml_std_net_http_server_route_v1",
        false,
    ),
    (
        "std.net.http.server.router",
        "reml_std_net_http_server_router_v1",
        false,
    ),
    (
        "std.net.http.server.routes",
        "reml_std_net_http_server_routes_v1",
        false,
    ),
    (
        "std.net.http.server.safe_options",
        "reml_std_net_http_server_safe_options_v1",
        false,
    ),
    (
        "std.net.http.server.serve",
        "reml_std_net_http_server_serve_v1",
        false,
    ),
    (
        HTTP_SERVER_SERVE_AT,
        "reml_std_net_http_server_serve_at_v1",
        true,
    ),
    (
        "std.net.http.server.text",
        "reml_std_net_http_server_text_v1",
        false,
    ),
];
const ERROR_KINDS: &[&str] = &[
    "InvalidAddress",
    "InvalidOptions",
    "InvalidRoute",
    "BodyTooLarge",
    "Closed",
    "LimitExceeded",
    "ProviderFailure",
    "InvalidStatus",
    "JsonEncodeFailed",
    "PermissionDenied",
];
const SERVE_REASONS: &[&str] = &["RequestLimitReached", "ShutdownRequested"];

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
    let status_variants = std::iter::once("Other")
        .chain(NAMED_RESPONSE_STATUSES.iter().map(|(name, _)| *name))
        .collect::<Vec<_>>();
    let mut surfaces = vec![
        opaque_type("Server"),
        opaque_type("Router"),
        opaque_type("Route"),
        opaque_type("ResponseStatusCode"),
        sum_type("ResponseStatus", &status_variants),
        record_type(
            "ServerOptions",
            fields(vec![
                ("max_connections", named("USize")),
                ("max_header_bytes", named("USize")),
                ("max_body_bytes", named("USize")),
                ("read_timeout_ms", named("USize")),
            ]),
        ),
        record_type(
            "Shutdown",
            fields(vec![
                (
                    "max_requests",
                    TypeExpr::named("Option", vec![named("USize")]),
                ),
                ("cancellation", named("Cancellation")),
                ("drain_timeout_ms", named("USize")),
            ]),
        ),
        record_type(
            "ServeReport",
            fields(vec![
                ("accepted", named("USize")),
                ("served", named("USize")),
                ("rejected", named("USize")),
                ("reason", named("ServeReason")),
                ("forced", primitive(PrimitiveType::Bool)),
            ]),
        ),
        sum_type("ServeReason", SERVE_REASONS),
        sum_type("ServiceErrorKind", ERROR_KINDS),
        record_type(
            "ServiceError",
            fields(vec![
                ("kind", named("ServiceErrorKind")),
                ("code", named("Text")),
                ("message", named("Text")),
            ]),
        ),
        record_type(
            "InputError",
            fields(vec![
                ("status", primitive(PrimitiveType::Int)),
                ("code", named("Text")),
                ("message", named("Text")),
            ]),
        ),
    ];
    let mut other = constructor("ResponseStatus", "Other", RESPONSE_STATUS_OTHER_TAG);
    if let SurfaceDeclaration::Constructor(declaration) = &mut other.declaration {
        declaration.parameters.push(named("ResponseStatusCode"));
    }
    surfaces.push(other);
    surfaces.extend(
        NAMED_RESPONSE_STATUSES
            .iter()
            .map(|(name, code)| constructor("ResponseStatus", name, *code)),
    );
    surfaces.extend(
        ERROR_KINDS
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor("ServiceErrorKind", variant, tag as u32)),
    );
    surfaces.extend(
        SERVE_REASONS
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor("ServeReason", variant, tag as u32)),
    );
    surfaces.extend(values().map(value_surface));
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
            registration_phase: match surface.category {
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
                StdlibCategory::Value => RegistrationPhase::DependentValue,
                _ => RegistrationPhase::StdlibType,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_http_server".into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = values().map(execution).collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = OPERATIONS
        .iter()
        .map(|(path, symbol, launch)| abi(path, symbol, *launch))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

pub(super) fn signature(path: &str) -> Signature {
    let service_result = |ok| TypeExpr::named("Result", vec![ok, named("ServiceError")]);
    let input_result = |ok| TypeExpr::named("Result", vec![ok, named("InputError")]);
    let form_fields = || {
        TypeExpr::named(
            "Map",
            vec![named("Text"), TypeExpr::named("List", vec![named("Text")])],
        )
    };
    let handler = || TypeExpr::Function {
        parameters: vec![named("Request")],
        result: Box::new(service_result(named("Response"))),
        effects: EffectSet::default(),
    };
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "std.net.http.server.require_one" => (
            vec![],
            vec![p("fields", form_fields()), p("name", named("Text"))],
            input_result(named("Text")),
            vec![],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        RESPONSE_STATUS_FROM_INT => (
            vec![],
            vec![p("status", primitive(PrimitiveType::Int))],
            service_result(named("ResponseStatus")),
            vec![],
            vec![Ownership::Copy],
        ),
        "std.net.http.server.close" => (
            vec![],
            vec![p("server", named("Server"))],
            service_result(unit()),
            vec!["net"],
            vec![Ownership::Owned],
        ),
        "std.net.http.server.form" | "std.net.http.server.query" => (
            vec![],
            vec![p("request", named("Request"))],
            input_result(form_fields()),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "std.net.http.server.get" | "std.net.http.server.post" => (
            vec![],
            vec![p("path", named("Text")), p("handler", handler())],
            named("Route"),
            vec![],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "std.net.http.server.header" => (
            vec![],
            vec![p("request", named("Request")), p("name", named("Text"))],
            TypeExpr::named("Option", vec![named("Text")]),
            vec![],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.net.http.server.input_error" => (
            vec![],
            vec![p("error", named("InputError"))],
            named("Response"),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "std.net.http.server.json" => (
            vec![],
            vec![
                p("status", named("ResponseStatus")),
                p("value", named("Json")),
            ],
            service_result(named("Response")),
            vec![],
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.net.http.server.json_body" => (
            vec![],
            vec![p("request", named("Request"))],
            input_result(named("Json")),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "std.net.http.server.listen" => (
            vec![],
            vec![
                p("address", named("SocketAddress")),
                p("options", named("ServerOptions")),
            ],
            service_result(named("Server")),
            vec!["net"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.net.http.server.read_body" => (
            vec![],
            vec![p("request", named("Request")), p("limit", named("USize"))],
            service_result(primitive(PrimitiveType::Bytes)),
            vec!["io.async"],
            vec![Ownership::BorrowedMut, Ownership::Copy],
        ),
        "std.net.http.server.redirect" => (
            vec![],
            vec![
                p("status", named("ResponseStatus")),
                p("location", named("Text")),
            ],
            service_result(named("Response")),
            vec![],
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.net.http.server.route" => (
            vec![],
            vec![
                p("router", named("Router")),
                p("method", named("HttpMethod")),
                p("pattern", named("Text")),
                p("handler", handler()),
            ],
            service_result(named("Router")),
            vec![],
            vec![
                Ownership::Owned,
                Ownership::Copy,
                Ownership::Borrowed,
                Ownership::Owned,
            ],
        ),
        "std.net.http.server.router" => (vec![], vec![], named("Router"), vec![], vec![]),
        "std.net.http.server.routes" => (
            vec![],
            vec![p("entries", TypeExpr::named("List", vec![named("Route")]))],
            service_result(named("Router")),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "std.net.http.server.safe_options" => {
            (vec![], vec![], named("ServerOptions"), vec![], vec![])
        }
        "std.net.http.server.serve" => (
            vec![],
            vec![
                p("server", named("Server")),
                p("router", named("Router")),
                p("shutdown", named("Shutdown")),
            ],
            service_result(named("ServeReport")),
            vec!["net", "io.async"],
            vec![Ownership::Owned, Ownership::Owned, Ownership::Borrowed],
        ),
        "std.net.http.server.serve_at" => (
            vec![],
            vec![
                p("address", primitive(PrimitiveType::String)),
                p("router", named("Router")),
                p("max_requests", named("USize")),
                p("drain_timeout_ms", named("USize")),
            ],
            service_result(named("ServeReport")),
            vec!["net", "io.async"],
            vec![
                Ownership::Borrowed,
                Ownership::Owned,
                Ownership::Copy,
                Ownership::Copy,
            ],
        ),
        "std.net.http.server.text" | "std.net.http.server.html" => (
            vec![],
            vec![
                p("status", named("ResponseStatus")),
                p("value", named("Text")),
            ],
            named("Response"),
            vec![],
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        _ => unreachable!("std.net.http.server の固定した操作"),
    };
    Signature {
        id: path.into(),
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

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "ランタイムの実装または対象環境が変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let unchecked = "サーバーの操作は LLVM AOT だけで確かめている";
    let wasm = "Wasm にはソケットで待ち受ける手段がない";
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
                    &["compiler/frontend/tests/typeck_std_net_http_server.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムが TCP で待ち受ける",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "実行ファイルとの通信で確かめた",
                    &[FIXTURE],
                ),
                engine(Engine::Jit, Availability::NotAudited, unchecked, &[]),
                engine(
                    Engine::Interpreter,
                    Availability::NotAudited,
                    unchecked,
                    &[],
                ),
                engine(Engine::Wasm, Availability::Unsupported, wasm, &[]),
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: evidence(
                        Availability::Supported,
                        "macOS arm64 で確かめた",
                        &[FIXTURE],
                    ),
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: evidence(Availability::Unsupported, wasm, &[]),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), FIXTURE.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/net.rs".into(),
    }
}

fn abi_key(path: &str) -> AbiKey {
    AbiKey::new(format!("abi:std:net:value:{path}"))
}

fn abi(path: &str, symbol: &str, launch: bool) -> ArtifactAbiContractV3 {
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
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-net-http-server-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Value,
        SurfaceDeclaration::ValueIdentity,
    )
}
fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: RUNTIME.into(),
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
fn constructor(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    surface(
        &format!("{owner}::{variant}"),
        StdlibCategory::Constructor,
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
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
        namespace: MODULE.into(),
        catalog_family: "net".into(),
        subfamily: Some("http-server".into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}
fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}
fn primitive(kind: PrimitiveType) -> TypeExpr {
    TypeExpr::primitive(kind)
}
fn unit() -> TypeExpr {
    primitive(PrimitiveType::Unit)
}
fn p(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}
fn fields(values: Vec<(&str, TypeExpr)>) -> Vec<RecordField> {
    values
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_signature_and_an_abi() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 54);
        assert_eq!(contract.execution.len(), OPERATIONS.len());
        for abi in &contract.artifact_abis {
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("{} の形が明示されていない", abi.logical_operation)
            };
            let launch = takes_launch_id(&abi.providers[0].symbol);
            assert_eq!(
                parameters.len(),
                signature(&abi.logical_operation).parameters.len() + usize::from(launch),
                "{}",
                abi.logical_operation
            );
        }
    }

    #[test]
    fn only_operations_that_start_listening_check_the_launch() {
        let guarded: Vec<_> = OPERATIONS
            .iter()
            .filter(|(_, _, launch)| *launch)
            .map(|(path, _, _)| *path)
            .collect();
        assert_eq!(
            guarded,
            ["std.net.http.server.listen", HTTP_SERVER_SERVE_AT]
        );
    }
}
