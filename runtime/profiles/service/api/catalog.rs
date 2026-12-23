//! Bounded HTTP service runtime profile contract for `reml-profile-service`.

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

pub const PROFILE_ID: &str = "reml-profile-service";
pub const PROFILE_NAMESPACE: &str = "profile.service";
pub const ABI_VARIANT: &str = "reml-profile-service-0.1-v1";
pub const RESPONSE_STATUS_FROM_INT: &str = "profile.service.http.ResponseStatus.from_int";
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

const SPEC_OWNER: &str = "runtime/profiles/service/reference.md";
const VALUE_PATHS: &[&str] = &[
    "profile.service.form.require_one",
    RESPONSE_STATUS_FROM_INT,
    "profile.service.http.close",
    "profile.service.http.form",
    "profile.service.http.get",
    "profile.service.http.header",
    "profile.service.http.html",
    "profile.service.http.input_error",
    "profile.service.http.json",
    "profile.service.http.json_body",
    "profile.service.http.listen",
    "profile.service.http.post",
    "profile.service.http.query",
    "profile.service.http.read_body",
    "profile.service.http.redirect",
    "profile.service.http.route",
    "profile.service.http.routes",
    "profile.service.http.router",
    "profile.service.http.safe_options",
    "profile.service.http.serve",
    "profile.service.http.serve_at",
    "profile.service.http.text",
    "profile.service.lifecycle.await_stopped",
    "profile.service.lifecycle.begin_drain",
    "profile.service.lifecycle.controller",
    "profile.service.lifecycle.mark_ready",
    "profile.service.lifecycle.readiness",
    "profile.service.lifecycle.request_shutdown",
    "profile.service.supervisor.child",
    "profile.service.supervisor.events",
    "profile.service.supervisor.restart",
    "profile.service.supervisor.shutdown",
    "profile.service.supervisor.start_child",
    "profile.service.supervisor.status",
    "profile.service.supervisor.stop_child",
    "profile.service.supervisor.supervisor",
];
const ERROR_KINDS: &[&str] = &[
    "ProviderMissing",
    "Unsupported",
    "InvalidAddress",
    "InvalidOptions",
    "InvalidRoute",
    "BodyTooLarge",
    "Closed",
    "LimitExceeded",
    "ProviderFailure",
    "InvalidStatus",
    "JsonEncodeFailed",
];
const READINESS_KINDS: &[&str] = &["Starting", "Ready", "Draining", "Stopped"];
const SERVE_REASONS: &[&str] = &["RequestLimitReached", "ShutdownRequested"];
const SHUTDOWN_REASONS: &[&str] = &["Requested", "Signal", "Failure", "ProviderStop"];
const LIFECYCLE_ERROR_KINDS: &[&str] = &[
    "InvalidOptions",
    "InvalidTransition",
    "DeadlineExceeded",
    "Closed",
    "ProviderFailure",
];
const WORKER_ERROR_KINDS: &[&str] = &[
    "StartFailed",
    "Stopped",
    "DeadlineExceeded",
    "ProviderFailure",
];
const SUPERVISOR_EVENT_KINDS: &[&str] = &[
    "ChildCreated",
    "ChildStarted",
    "ChildStopped",
    "ChildFailed",
    "QueueOverflow",
    "SupervisorStopped",
];
const CHILD_STATUS_KINDS: &[&str] = &["Starting", "Running", "Stopping", "Stopped", "Failed"];
const SUPERVISOR_ERROR_KINDS: &[&str] = &[
    "InvalidOptions",
    "InvalidChild",
    "CapacityExceeded",
    "DeadlineExceeded",
    "Closed",
    "ProviderFailure",
];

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
        opaque_type("ShutdownController"),
        opaque_type("ChildSpec"),
        opaque_type("Worker"),
        opaque_type("Supervisor"),
        record_type(
            "ShutdownOptions",
            fields(vec![
                ("drain_timeout_ms", named("USize")),
                ("event_capacity", named("USize")),
            ]),
        ),
        record_type(
            "ShutdownReport",
            fields(vec![
                ("reason", named("ShutdownReason")),
                ("forced", primitive(PrimitiveType::Bool)),
            ]),
        ),
        sum_type("Readiness", READINESS_KINDS),
        sum_type("ShutdownReason", SHUTDOWN_REASONS),
        sum_type("LifecycleErrorKind", LIFECYCLE_ERROR_KINDS),
        record_type(
            "LifecycleError",
            fields(vec![
                ("kind", named("LifecycleErrorKind")),
                ("code", named("Text")),
                ("message", named("Text")),
            ]),
        ),
        sum_type("WorkerErrorKind", WORKER_ERROR_KINDS),
        record_type(
            "WorkerError",
            fields(vec![
                ("kind", named("WorkerErrorKind")),
                ("code", named("Text")),
                ("message", named("Text")),
            ]),
        ),
        sum_type("SupervisorEventKind", SUPERVISOR_EVENT_KINDS),
        record_type(
            "SupervisorEvent",
            fields(vec![
                ("kind", named("SupervisorEventKind")),
                ("child", named("Text")),
                ("message", named("Text")),
            ]),
        ),
        opaque_type("ChildId"),
        record_type(
            "SupervisorOptions",
            fields(vec![
                ("max_children", named("USize")),
                ("event_capacity", named("USize")),
                ("restart_limit", named("USize")),
                ("max_backoff_ms", named("USize")),
            ]),
        ),
        sum_type("ChildStatus", CHILD_STATUS_KINDS),
        record_type(
            "SupervisorReport",
            fields(vec![
                ("started", named("USize")),
                ("stopped", named("USize")),
                ("failed", named("USize")),
                ("forced", named("USize")),
            ]),
        ),
        sum_type("SupervisorErrorKind", SUPERVISOR_ERROR_KINDS),
        record_type(
            "SupervisorError",
            fields(vec![
                ("kind", named("SupervisorErrorKind")),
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
    for (owner, variants) in [
        ("Readiness", READINESS_KINDS),
        ("ServeReason", SERVE_REASONS),
        ("ShutdownReason", SHUTDOWN_REASONS),
        ("LifecycleErrorKind", LIFECYCLE_ERROR_KINDS),
        ("WorkerErrorKind", WORKER_ERROR_KINDS),
        ("SupervisorEventKind", SUPERVISOR_EVENT_KINDS),
        ("ChildStatus", CHILD_STATUS_KINDS),
        ("SupervisorErrorKind", SUPERVISOR_ERROR_KINDS),
    ] {
        surfaces.extend(
            variants
                .iter()
                .enumerate()
                .map(|(tag, variant)| constructor(owner, variant, tag as u32)),
        );
    }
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
            registration_phase: match surface.category {
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
                StdlibCategory::Value => RegistrationPhase::DependentValue,
                _ => RegistrationPhase::StdlibType,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: if surface.category == StdlibCategory::Value {
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_service_contract".into()
            } else {
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_service_types".into()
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
        "profile.service.form.require_one" => Some("reml_profile_service_http_form_require_one_v1"),
        RESPONSE_STATUS_FROM_INT => Some("reml_profile_service_http_response_status_from_int_v1"),
        "profile.service.http.close" => Some("reml_profile_service_http_close_v1"),
        "profile.service.http.form" => Some("reml_profile_service_http_form_v1"),
        "profile.service.http.get" => Some("reml_profile_service_http_get_v1"),
        "profile.service.http.header" => Some("reml_profile_service_http_header_v1"),
        "profile.service.http.html" => Some("reml_profile_service_http_html_v1"),
        "profile.service.http.input_error" => Some("reml_profile_service_http_input_error_v1"),
        "profile.service.http.json" => Some("reml_profile_service_http_json_v2"),
        "profile.service.http.json_body" => Some("reml_profile_service_http_json_body_v1"),
        "profile.service.http.listen" => Some("reml_profile_service_http_listen_v1"),
        "profile.service.http.post" => Some("reml_profile_service_http_post_v1"),
        "profile.service.http.query" => Some("reml_profile_service_http_query_v1"),
        "profile.service.http.read_body" => Some("reml_profile_service_http_read_body_v1"),
        "profile.service.http.redirect" => Some("reml_profile_service_http_redirect_v1"),
        "profile.service.http.route" => Some("reml_profile_service_http_route_v1"),
        "profile.service.http.routes" => Some("reml_profile_service_http_routes_v1"),
        "profile.service.http.router" => Some("reml_profile_service_http_router_v1"),
        "profile.service.http.safe_options" => Some("reml_profile_service_http_safe_options_v1"),
        "profile.service.http.serve" => Some("reml_profile_service_http_serve_v2"),
        "profile.service.http.serve_at" => Some("reml_profile_service_http_serve_at_v1"),
        "profile.service.http.text" => Some("reml_profile_service_http_text_v2"),
        "profile.service.lifecycle.await_stopped" => {
            Some("reml_profile_service_lifecycle_await_stopped_v1")
        }
        "profile.service.lifecycle.begin_drain" => {
            Some("reml_profile_service_lifecycle_begin_drain_v1")
        }
        "profile.service.lifecycle.controller" => {
            Some("reml_profile_service_lifecycle_controller_v1")
        }
        "profile.service.lifecycle.mark_ready" => {
            Some("reml_profile_service_lifecycle_mark_ready_v1")
        }
        "profile.service.lifecycle.readiness" => {
            Some("reml_profile_service_lifecycle_readiness_v1")
        }
        "profile.service.lifecycle.request_shutdown" => {
            Some("reml_profile_service_lifecycle_request_shutdown_v1")
        }
        "profile.service.supervisor.child" => Some("reml_profile_service_supervisor_child_v1"),
        "profile.service.supervisor.events" => Some("reml_profile_service_supervisor_events_v1"),
        "profile.service.supervisor.restart" => Some("reml_profile_service_supervisor_restart_v1"),
        "profile.service.supervisor.shutdown" => {
            Some("reml_profile_service_supervisor_shutdown_v1")
        }
        "profile.service.supervisor.start_child" => {
            Some("reml_profile_service_supervisor_start_child_v1")
        }
        "profile.service.supervisor.status" => Some("reml_profile_service_supervisor_status_v1"),
        "profile.service.supervisor.stop_child" => {
            Some("reml_profile_service_supervisor_stop_child_v1")
        }
        "profile.service.supervisor.supervisor" => {
            Some("reml_profile_service_supervisor_supervisor_v1")
        }
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let service_result = |ok| TypeExpr::named("Result", vec![ok, named("ServiceError")]);
    let input_result = |ok| TypeExpr::named("Result", vec![ok, named("InputError")]);
    let form_fields = || {
        TypeExpr::named(
            "Map",
            vec![named("Text"), TypeExpr::named("List", vec![named("Text")])],
        )
    };
    let lifecycle_result = |ok| TypeExpr::named("Result", vec![ok, named("LifecycleError")]);
    let supervisor_result = |ok| TypeExpr::named("Result", vec![ok, named("SupervisorError")]);
    let handler = || TypeExpr::Function {
        parameters: vec![named("Request")],
        result: Box::new(service_result(named("Response"))),
        effects: EffectSet::default(),
    };
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "profile.service.form.require_one" => (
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
        "profile.service.http.close" => (
            vec![],
            vec![p("server", named("Server"))],
            service_result(unit()),
            vec!["net"],
            vec![Ownership::Owned],
        ),
        "profile.service.http.form" | "profile.service.http.query" => (
            vec![],
            vec![p("request", named("Request"))],
            input_result(form_fields()),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.http.get" | "profile.service.http.post" => (
            vec![],
            vec![p("path", named("Text")), p("handler", handler())],
            named("Route"),
            vec![],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.service.http.header" => (
            vec![],
            vec![p("request", named("Request")), p("name", named("Text"))],
            TypeExpr::named("Option", vec![named("Text")]),
            vec![],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.service.http.input_error" => (
            vec![],
            vec![p("error", named("InputError"))],
            named("Response"),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.http.json" => (
            vec![tp("T", &["JsonEncode"])],
            vec![
                p("status", named("ResponseStatus")),
                p("value", TypeExpr::variable("T")),
            ],
            service_result(named("Response")),
            vec![],
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "profile.service.http.json_body" => (
            vec![],
            vec![p("request", named("Request"))],
            input_result(named("Json")),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.http.listen" => (
            vec![],
            vec![
                p("address", named("SocketAddress")),
                p("options", named("ServerOptions")),
            ],
            service_result(named("Server")),
            vec!["net"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.service.http.read_body" => (
            vec![],
            vec![p("request", named("Request")), p("limit", named("USize"))],
            service_result(primitive(PrimitiveType::Bytes)),
            vec!["io.async"],
            vec![Ownership::BorrowedMut, Ownership::Copy],
        ),
        "profile.service.http.redirect" => (
            vec![],
            vec![
                p("status", named("ResponseStatus")),
                p("location", named("Text")),
            ],
            service_result(named("Response")),
            vec![],
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "profile.service.http.route" => (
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
        "profile.service.http.router" => (vec![], vec![], named("Router"), vec![], vec![]),
        "profile.service.http.routes" => (
            vec![],
            vec![p("entries", TypeExpr::named("List", vec![named("Route")]))],
            service_result(named("Router")),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.http.safe_options" => {
            (vec![], vec![], named("ServerOptions"), vec![], vec![])
        }
        "profile.service.http.serve" => (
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
        "profile.service.http.serve_at" => (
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
        "profile.service.http.text" | "profile.service.http.html" => (
            vec![],
            vec![
                p("status", named("ResponseStatus")),
                p("value", named("Text")),
            ],
            named("Response"),
            vec![],
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "profile.service.lifecycle.await_stopped" => (
            vec![],
            vec![p("controller", named("ShutdownController"))],
            lifecycle_result(named("ShutdownReport")),
            vec!["io.async"],
            vec![Ownership::Borrowed],
        ),
        "profile.service.lifecycle.begin_drain" => (
            vec![],
            vec![
                p("controller", named("ShutdownController")),
                p("deadline", named("Deadline")),
            ],
            lifecycle_result(unit()),
            vec!["io.async"],
            vec![Ownership::BorrowedMut, Ownership::Copy],
        ),
        "profile.service.lifecycle.controller" => (
            vec![],
            vec![p("options", named("ShutdownOptions"))],
            lifecycle_result(named("ShutdownController")),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.lifecycle.mark_ready" => (
            vec![],
            vec![p("controller", named("ShutdownController"))],
            lifecycle_result(unit()),
            vec!["write"],
            vec![Ownership::BorrowedMut],
        ),
        "profile.service.lifecycle.readiness" => (
            vec![],
            vec![p("controller", named("ShutdownController"))],
            named("Readiness"),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.lifecycle.request_shutdown" => (
            vec![],
            vec![
                p("controller", named("ShutdownController")),
                p("reason", named("ShutdownReason")),
            ],
            lifecycle_result(unit()),
            vec!["io.async"],
            vec![Ownership::BorrowedMut, Ownership::Copy],
        ),
        "profile.service.supervisor.child" => (
            vec![],
            vec![
                p("name", named("Text")),
                p(
                    "start",
                    TypeExpr::Function {
                        parameters: vec![],
                        result: Box::new(TypeExpr::named(
                            "Result",
                            vec![named("Worker"), named("WorkerError")],
                        )),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            lifecycle_result(named("ChildSpec")),
            vec![],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.service.supervisor.events" => (
            vec![],
            vec![p("supervisor", named("Supervisor"))],
            TypeExpr::named("AsyncStream", vec![named("SupervisorEvent")]),
            vec![],
            vec![Ownership::Borrowed],
        ),
        "profile.service.supervisor.restart" => (
            vec![],
            vec![
                p("child", named("ChildSpec")),
                p("strategy", named("RestartStrategy")),
            ],
            named("ChildSpec"),
            vec![],
            vec![Ownership::Owned, Ownership::Owned],
        ),
        "profile.service.supervisor.shutdown" => (
            vec![],
            vec![
                p("supervisor", named("Supervisor")),
                p("deadline", named("Deadline")),
            ],
            supervisor_result(named("SupervisorReport")),
            vec!["io.async"],
            vec![Ownership::Owned, Ownership::Copy],
        ),
        "profile.service.supervisor.start_child" => (
            vec![],
            vec![
                p("supervisor", named("Supervisor")),
                p("child", named("ChildSpec")),
            ],
            supervisor_result(named("ChildId")),
            vec!["io.async"],
            vec![Ownership::BorrowedMut, Ownership::Owned],
        ),
        "profile.service.supervisor.status" => (
            vec![],
            vec![
                p("supervisor", named("Supervisor")),
                p("child", named("ChildId")),
            ],
            supervisor_result(named("ChildStatus")),
            vec![],
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "profile.service.supervisor.stop_child" => (
            vec![],
            vec![
                p("supervisor", named("Supervisor")),
                p("child", named("ChildId")),
                p("deadline", named("Deadline")),
            ],
            supervisor_result(unit()),
            vec!["io.async"],
            vec![Ownership::BorrowedMut, Ownership::Copy, Ownership::Copy],
        ),
        "profile.service.supervisor.supervisor" => (
            vec![],
            vec![p("options", named("SupervisorOptions"))],
            supervisor_result(named("Supervisor")),
            vec![],
            vec![Ownership::Borrowed],
        ),
        _ => unreachable!("fixed profile service path"),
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

fn execution(path: &str) -> ExecutionContractV3 {
    let slice_owner = if path.starts_with("profile.service.http.") {
        "P50-service-lifecycle-runtime-profile-multi-layer-gap-001"
    } else if matches!(
        path,
        "profile.service.supervisor.restart"
            | "profile.service.supervisor.shutdown"
            | "profile.service.supervisor.start_child"
            | "profile.service.supervisor.status"
            | "profile.service.supervisor.stop_child"
            | "profile.service.supervisor.supervisor"
    ) {
        "P50-service-lifecycle-runtime-profile-multi-layer-gap-003"
    } else {
        "P50-service-lifecycle-runtime-profile-multi-layer-gap-002"
    };
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-profile-service artifact の versioned ABI で提供".into(),
            owner: "PROFILE-SERVICE".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI major または provider identity が変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このruntime-profile sliceでは未監査".into(),
            owner: slice_owner.into(),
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
                supported(Engine::DirectRuntime, "runtime/profiles/service/src/mod.rs"),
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
                        reason: "profile.service.unsupported_target".into(),
                        owner: "PROFILE-SERVICE".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible Wasm/WASI service hostを追加する".into(),
                    },
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "Darwin arm64 bounded HTTP provider".into(),
                        owner: "PROFILE-SERVICE".into(),
                        evidence: vec!["runtime/profiles/service/src/mod.rs".into()],
                        reopen_condition: "providerまたはABIが変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "profile.service.unsupported_target".into(),
                        owner: "PROFILE-SERVICE".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible service hostを追加する".into(),
                    },
                },
            ],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/service/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: slice_owner.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn abi(path: &str) -> ArtifactAbiContractV3 {
    let ownership = signature(path).ownership.parameters;
    let parameters = signature(path)
        .parameters
        .into_iter()
        .zip(ownership)
        .map(|(parameter, ownership)| AbiParameter {
            name: parameter.name,
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_profile_service_value_v1".into(),
            },
            ownership,
        })
        .collect();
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
                pointee: "reml_profile_service_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "aarch64-apple-darwin".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path).expect("fixed service path").into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: "runtime/profiles/service/src/mod.rs".into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/service/src/mod.rs".into(),
        native_owner: format!("runtime-profile-artifact:{PROFILE_ID}"),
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
            layout_owner: format!("runtime-profiles/{PROFILE_ID}:{name}"),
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
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-service".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC_OWNER.into(),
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
fn tp(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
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
    fn service_profile_is_a_complete_independent_versioned_contract() {
        let contract = catalog_contract();
        super::super::validate_contract_v3(&contract).expect("profile service contract valid");
        assert_eq!(contract.surfaces.len(), 123);
        assert_eq!(contract.frontend.len(), 123);
        assert_eq!(contract.execution.len(), 36);
        assert_eq!(contract.artifact_abis.len(), 36);

        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-profile-service.json"
        ))
        .expect("profile service artifact manifest");
        assert_eq!(manifest["types"].as_array().map(Vec::len), Some(32));
        assert_eq!(manifest["values"].as_array().map(Vec::len), Some(36));
        assert_eq!(manifest["abi"]["routes"].as_array().map(Vec::len), Some(36));
        for (name, code) in NAMED_RESPONSE_STATUSES {
            assert_eq!(
                manifest["provider"]["finalResponseStatus"]["named"][name],
                *code
            );
        }
        assert_eq!(
            manifest["provider"]["finalResponseStatus"]["otherTag"],
            RESPONSE_STATUS_OTHER_TAG
        );
    }
}
