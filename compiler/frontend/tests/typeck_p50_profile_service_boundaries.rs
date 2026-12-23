use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_profile() -> (
    reml_contracts::trait_environment::TraitEnvironmentArtifact,
    PackageResolutionLock,
) {
    let provider = parse("module Profile.Service\npub trait ServiceProviderMarker {}");
    let report = TypecheckDriver::infer_module(Some(&provider), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let package = PackageIdentity {
        name: "reml-profile-service".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-service".into(),
        checksum_sha256: "7".repeat(64),
    };
    let artifact = export_trait_environment(
        &provider,
        &report.typed_module,
        package.clone(),
        "profile.service",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-service:test".into(),
        },
    )
    .expect("service profile artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "ServiceProfile".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    (artifact, lock)
}

#[test]
fn service_profile_does_not_resolve_as_a_core_surface_without_an_artifact() {
    let module = parse("use package(ServiceProfile).profile.service.http as Http\nfn make() -> Router { Http.router() }");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_service_artifact_enables_http_apis_and_their_referenced_types() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(ServiceProfile).profile.service.http as Http
use package(ServiceProfile).profile.service.form as Form
fn close(server: Server) -> Result<(), ServiceError> { Http.close(server) }
fn listen(address: SocketAddress, options: ServerOptions) -> Result<Server, ServiceError> { Http.listen(address, options) }
fn body(request: &write Request, limit: uint) -> Result<bytes, ServiceError> { Http.read_body(request, limit) }
fn add(router: Router, method: HttpMethod, pattern: string, callback: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> { Http.route(router, method, pattern, callback) }
fn get(callback: (Request) -> Result<Response, ServiceError>) -> Route { Http.get("/", callback) }
fn post(callback: (Request) -> Result<Response, ServiceError>) -> Route { Http.post("/", callback) }
fn header(request: Request) -> Option<string> { Http.header(request, "content-type") }
fn json_body(request: Request) -> Result<Json, InputError> { Http.json_body(request) }
fn form(request: Request) -> Result<Map<string, List<string>>, InputError> { Http.form(request) }
fn query(request: Request) -> Result<Map<string, List<string>>, InputError> { Http.query(request) }
fn required(fields: Map<string, List<string>>) -> Result<string, InputError> { Form.require_one(fields, "title") }
fn html(page: string) -> Response { Http.html(.Ok, page) }
fn redirect() -> Result<Response, ServiceError> { Http.redirect(.SeeOther, "/") }
fn input_error(error: InputError) -> Response { Http.input_error(error) }
fn routes(callback: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> { Http.routes([get(callback)]) }
fn router() -> Router { Http.router() }
fn serve(server: Server, router: Router, shutdown: Shutdown) -> Result<ServeReport, ServiceError> { Http.serve(server, router, shutdown) }
fn serve_at(router: Router) -> Result<ServeReport, ServiceError> { Http.serve_at("127.0.0.1:8080", router, max_requests: 3, drain_timeout_ms: 500) }
fn preset() -> ServerOptions { Http.safe_options() }
fn validate(status: int) -> Result<ResponseStatus, ServiceError> { ResponseStatus.from_int(status) }
fn created() -> ResponseStatus { ResponseStatus.Created }
fn text(status: ResponseStatus, value: string) -> Response { Http.text(status, value) }
fn json<T: JsonEncode>(status: ResponseStatus, value: T) -> Result<Response, ServiceError> { Http.json(status, value) }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "profile.service.form.require_one",
        "profile.service.http.ResponseStatus.from_int",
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
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}

#[test]
fn response_builders_require_validated_statuses() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(ServiceProfile).profile.service.http as Http
fn raw_text(status: int) -> Response { Http.text(status, "text") }
fn raw_json() -> Result<Response, ServiceError> { Http.json(700, std.encode.json.null()) }
fn forged() -> ResponseStatus { ResponseStatus.Other(199) }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    let violations = output.report.violations;
    assert_eq!(violations.len(), 3, "{violations:?}");
    for violation in &violations {
        assert_eq!(violation.code, "type.mismatch", "{violations:?}");
    }
}

#[test]
fn listen_requires_explicit_options() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse("use package(ServiceProfile).profile.service.http as Http\nfn bad(address: SocketAddress) -> Result<Server, ServiceError> { Http.listen(address) }");
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    assert!(!output.report.is_success());
}

#[test]
fn route_get_and_post_reject_handlers_with_known_effects() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(ServiceProfile).profile.service.http as Http
fn log() -> () { let _ = println("route") }
fn noisy(request: Request) -> Result<Response, ServiceError> { log(); Ok(Http.text(ResponseStatus.Ok, "ok")) }
fn quiet(request: Request) -> Result<Response, ServiceError> { Ok(Http.text(ResponseStatus.Ok, "ok")) }
fn named(router: Router, method: HttpMethod) -> Result<Router, ServiceError> { Http.route(router, method, "/", noisy) }
fn inline(router: Router, method: HttpMethod) -> Result<Router, ServiceError> {
    Http.route(router, method, "/", fn(request: Request) -> Result<Response, ServiceError> { log(); quiet(request) })
}
fn valid(router: Router, method: HttpMethod) -> Result<Router, ServiceError> { Http.route(router, method, "/", quiet) }
fn named_get() -> Route { Http.get("/", noisy) }
fn valid_get() -> Route { Http.get("/", quiet) }
fn named_post() -> Route { Http.post("/", noisy) }
fn valid_post() -> Route { Http.post("/", quiet) }
fn shadowing(router: Router, method: HttpMethod, noisy: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> {
    Http.route(router, method, "/", noisy)
}
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "profile-service:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    let violations = &output.report.violations;
    assert_eq!(violations.len(), 4, "{violations:?}");
    assert!(violations
        .iter()
        .all(|v| v.code == "effects.purity.violated"));
}

#[test]
fn route_checks_effects_through_returned_choices_captures_and_projections() {
    let (artifact, lock) = resolved_profile();
    let source = r#"
use package(ServiceProfile).profile.service.http as Http
fn quiet(_request: Request) -> Result<Response, ServiceError> { Ok(Http.text(ResponseStatus.Ok, "ok")) }
fn noisy(_request: Request) -> Result<Response, ServiceError> {
    let _ = println("route")
    Ok(Http.text(ResponseStatus.Ok, "ok"))
}
fn choose(flag: bool, callback: (Request) -> Result<Response, ServiceError>) -> (Request) -> Result<Response, ServiceError> {
    if flag { callback } else { quiet }
}
fn invoke(request: Request, callback: (Request) -> Result<Response, ServiceError>) -> Result<Response, ServiceError> {
    callback(request)
}
fn wrap(callback: (Request) -> Result<Response, ServiceError>) -> (Request) -> Result<Response, ServiceError> {
    fn(request: Request) { invoke(request, callback) }
}
fn register(router: Router, flag: bool) -> Result<Router, ServiceError> {
    let bundle = { callback: wrap(choose(flag, ROUTE_CALLBACK)) }
    Http.route(router, HttpMethod.Post, "/", bundle.callback)
}
"#;
    for callback in ["quiet", "noisy"] {
        let consumer = ParserDriver::parse(&source.replace("ROUTE_CALLBACK", callback));
        assert!(
            consumer.diagnostics.is_empty(),
            "{:?}",
            consumer.diagnostics
        );
        let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
            consumer.value.as_ref(),
            &TypecheckConfig::default(),
            &lock,
            "consumer.main",
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: "profile-service:test".into(),
            },
            std::slice::from_ref(&artifact),
            &consumer.path_syntax,
        )
        .expect("サービスprofileを解決できる");
        let codes = output
            .report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>();
        let expected = if callback == "quiet" {
            &[][..]
        } else {
            &["effects.purity.violated"][..]
        };
        assert_eq!(codes, expected, "{:?}", output.report.violations);
    }
}

#[test]
fn route_checks_the_callback_for_each_indirect_registration() {
    let (artifact, lock) = resolved_profile();
    let source = r#"
use package(ServiceProfile).profile.service.http as Http
fn quiet(_request: Request) -> Result<Response, ServiceError> { Ok(Http.text(ResponseStatus.Ok, "ok")) }
fn noisy(_request: Request) -> Result<Response, ServiceError> {
    let _ = println("route")
    quiet(_request)
}
fn register(callback: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> {
    Http.route(Http.router(), HttpMethod.Post, "/", callback)
}
fn discard(_callback: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> {
    Ok(Http.router())
}
fn relay(register_callback: ((Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError>, callback: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> {
    let bundle = { register_callback: register_callback }
    bundle.register_callback(callback)
}
fn main() -> Result<Router, ServiceError> {
    let ignored = relay(discard, noisy)
    relay(register, ROUTE_CALLBACK)
}
"#;
    for (callback, expected) in [
        ("quiet", &[][..]),
        ("noisy", &["effects.purity.violated"][..]),
    ] {
        let consumer = ParserDriver::parse(&source.replace("ROUTE_CALLBACK", callback));
        assert!(
            consumer.diagnostics.is_empty(),
            "{:?}",
            consumer.diagnostics
        );
        let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
            consumer.value.as_ref(),
            &TypecheckConfig::default(),
            &lock,
            "consumer.main",
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: "profile-service:test".into(),
            },
            std::slice::from_ref(&artifact),
            &consumer.path_syntax,
        )
        .expect("サービスprofileを解決できる");
        let codes = output
            .report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>();
        assert_eq!(codes, expected, "{:?}", output.report.violations);
    }
}

#[test]
fn resolved_artifact_registers_eight_lifecycle_and_supervisor_apis_with_complete_signatures() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(ServiceProfile).profile.service.lifecycle as Lifecycle
use package(ServiceProfile).profile.service.supervisor as SupervisorApi
fn controller(options: ShutdownOptions) -> Result<ShutdownController, LifecycleError> { Lifecycle.controller(options) }
fn ready(controller: &write ShutdownController) -> Result<(), LifecycleError> { Lifecycle.mark_ready(controller) }
fn state(controller: ShutdownController) -> Readiness { Lifecycle.readiness(controller) }
fn shutdown(controller: &write ShutdownController, reason: ShutdownReason) -> Result<(), LifecycleError> { Lifecycle.request_shutdown(controller, reason) }
fn drain(controller: &write ShutdownController, deadline: Deadline) -> Result<(), LifecycleError> { Lifecycle.begin_drain(controller, deadline) }
fn stopped(controller: ShutdownController) -> Result<ShutdownReport, LifecycleError> { Lifecycle.await_stopped(controller) }
fn child(name: string, start: () -> Result<Worker, WorkerError>) -> Result<ChildSpec, LifecycleError> { SupervisorApi.child(name, start) }
fn events(supervisor: Supervisor) -> AsyncStream<SupervisorEvent> { SupervisorApi.events(supervisor) }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "profile.service.lifecycle.await_stopped",
        "profile.service.lifecycle.begin_drain",
        "profile.service.lifecycle.controller",
        "profile.service.lifecycle.mark_ready",
        "profile.service.lifecycle.readiness",
        "profile.service.lifecycle.request_shutdown",
        "profile.service.supervisor.child",
        "profile.service.supervisor.events",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}

#[test]
fn lifecycle_controller_requires_explicit_options() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        "use package(ServiceProfile).profile.service.lifecycle as Lifecycle\nfn bad() -> Result<ShutdownController, LifecycleError> { Lifecycle.controller() }",
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    assert!(!output.report.is_success());
}

#[test]
fn resolved_artifact_registers_six_more_supervisor_apis_with_complete_signatures() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(ServiceProfile).profile.service.supervisor as SupervisorApi
fn restart(child: ChildSpec, strategy: RestartStrategy) -> ChildSpec { SupervisorApi.restart(child, strategy) }
fn make(options: SupervisorOptions) -> Result<Supervisor, SupervisorError> { SupervisorApi.supervisor(options) }
fn start(supervisor: &write Supervisor, child: ChildSpec) -> Result<ChildId, SupervisorError> { SupervisorApi.start_child(supervisor, child) }
fn state(supervisor: Supervisor, child: ChildId) -> Result<ChildStatus, SupervisorError> { SupervisorApi.status(supervisor, child) }
fn stop(supervisor: &write Supervisor, child: ChildId, deadline: Deadline) -> Result<(), SupervisorError> { SupervisorApi.stop_child(supervisor, child, deadline) }
fn shutdown(supervisor: Supervisor, deadline: Deadline) -> Result<SupervisorReport, SupervisorError> { SupervisorApi.shutdown(supervisor, deadline) }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "profile.service.supervisor.restart",
        "profile.service.supervisor.shutdown",
        "profile.service.supervisor.start_child",
        "profile.service.supervisor.status",
        "profile.service.supervisor.stop_child",
        "profile.service.supervisor.supervisor",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要"
        );
    }
}

#[test]
fn supervisor_requires_explicit_options_and_typed_status() {
    let (artifact, lock) = resolved_profile();
    let consumer = ParserDriver::parse(
        r#"
use package(ServiceProfile).profile.service.supervisor as SupervisorApi
fn missing_options() -> Result<Supervisor, SupervisorError> { SupervisorApi.supervisor() }
fn lossy_status(supervisor: Supervisor, child: ChildId) -> Option<ChildStatus> { SupervisorApi.status(supervisor, child) }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved service profile");
    assert!(!output.report.is_success());
}
