//! `std.net.http.server` の型検査。成果物の解決なしで使え、所有権と、ハンドラの効果を守ることを確かめる。
use reml_api_ids::StdApiId;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn every_operation_checks_without_a_resolved_artifact() {
    let report = check(
        r#"
use std.net.http.server as Http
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
fn required(fields: Map<string, List<string>>) -> Result<string, InputError> { Http.require_one(fields, "title") }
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
fn json(status: ResponseStatus, value: Json) -> Result<Response, ServiceError> { Http.json(status, value) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.net.http.server.require_one",
        "std.net.http.server.ResponseStatus.from_int",
        "std.net.http.server.close",
        "std.net.http.server.form",
        "std.net.http.server.get",
        "std.net.http.server.header",
        "std.net.http.server.html",
        "std.net.http.server.input_error",
        "std.net.http.server.json",
        "std.net.http.server.json_body",
        "std.net.http.server.listen",
        "std.net.http.server.post",
        "std.net.http.server.query",
        "std.net.http.server.read_body",
        "std.net.http.server.redirect",
        "std.net.http.server.route",
        "std.net.http.server.routes",
        "std.net.http.server.router",
        "std.net.http.server.safe_options",
        "std.net.http.server.serve",
        "std.net.http.server.serve_at",
        "std.net.http.server.text",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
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
    let report = check(
        r#"
use std.net.http.server as Http
fn raw_text(status: int) -> Response { Http.text(status, "text") }
fn raw_json() -> Result<Response, ServiceError> { Http.json(700, std.encode.json.null()) }
fn forged() -> ResponseStatus { ResponseStatus.Other(199) }
"#,
    );
    let violations = report.violations;
    assert_eq!(violations.len(), 3, "{violations:?}");
    for violation in &violations {
        assert_eq!(violation.code, "type.mismatch", "{violations:?}");
    }
}

#[test]
fn listen_requires_explicit_options() {
    let report = check("use std.net.http.server as Http\nfn bad(address: SocketAddress) -> Result<Server, ServiceError> { Http.listen(address) }");
    assert!(!report.is_success());
}

#[test]
fn route_get_and_post_reject_handlers_with_known_effects() {
    let report = check(
        r#"
use std.net.http.server as Http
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
    let violations = &report.violations;
    assert_eq!(violations.len(), 4, "{violations:?}");
    assert!(violations
        .iter()
        .all(|v| v.code == "effects.purity.violated"));
}

#[test]
fn route_checks_effects_through_returned_choices_captures_and_projections() {
    let source = r#"
use std.net.http.server as Http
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
        let report = check(&source.replace("ROUTE_CALLBACK", callback));
        let codes = report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>();
        let expected = if callback == "quiet" {
            &[][..]
        } else {
            &["effects.purity.violated"][..]
        };
        assert_eq!(codes, expected, "{:?}", report.violations);
    }
}

#[test]
fn route_checks_the_callback_for_each_indirect_registration() {
    let source = r#"
use std.net.http.server as Http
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
        let report = check(&source.replace("ROUTE_CALLBACK", callback));
        let codes = report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>();
        assert_eq!(codes, expected, "{:?}", report.violations);
    }
}
