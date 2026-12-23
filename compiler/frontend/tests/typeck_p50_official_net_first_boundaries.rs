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

fn resolved_net_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Net\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-net".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-net".into(),
        checksum_sha256: "7".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Net",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-net:test".into(),
        },
    )
    .expect("official net package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialNet".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let consumer = ParserDriver::parse(consumer);
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let report = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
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
    .expect("resolved package typecheck")
    .report;
    if !report.is_success() {
        eprintln!("{:?}", report.violations);
    }
    if report.is_success() {
        for path in [
            "official.net.http.body",
            "official.net.http.body_stream",
            "official.net.http.client",
            "official.net.http.close",
            "official.net.http.get",
            "official.net.http.get_json",
            "official.net.http.header",
            "official.net.http.query",
        ] {
            let id = StdApiId::from_canonical_path(path);
            assert!(
                report
                    .mir
                    .functions
                    .iter()
                    .flat_map(|function| function.exprs.iter())
                    .any(|expr| expr.std_api_id == Some(id)),
                "{path}にStdApiIdが必要"
            );
        }
    }
    report.is_success()
}

const CONSUMER: &str = r#"use package(OfficialNet).official.net as Net
fn set_body(request: Request, bytes: bytes) -> Request { Net.http.body(request, bytes) }
fn take_stream(response: Response) -> BodyReader { Net.http.body_stream(response) }
fn make_client(options: ClientOptions) -> Result<Client, HttpError> { Net.http.client(options) }
fn close_response(response: Response) -> Result<(), HttpError> !{net} { Net.http.close(response) }
fn fetch(client: Client, url: Url, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async} { Net.http.get(client, url, options) }
fn fetch_json(client: Client, url: Url, options: RequestOptions) -> Result<Json, HttpError> !{net, io.async} { Net.http.get_json(client, url, options) }
fn set_header(request: Request, name: HeaderName, value: string) -> Request { Net.http.header(request, name, value) }
fn add_query(request: Request, name: string, value: string) -> Request { Net.http.query(request, name, value) }
"#;

#[test]
fn official_net_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_net_package_enables_eight_values_and_five_types() {
    assert!(resolved_net_report(CONSUMER));
}

#[test]
fn network_signatures_require_explicit_options() {
    let missing_options = r#"use package(OfficialNet).official.net as Net
fn bad(client: Client, url: Url) -> Result<Response, HttpError> !{net} { Net.http.get(client, url) }
"#;
    assert!(!resolved_net_report(missing_options));
}
