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

fn profile_artifact(
    package_name: &str,
    module_path: &str,
) -> (
    reml_contracts::trait_environment::TraitEnvironmentArtifact,
    PackageIdentity,
) {
    let provider_source = if package_name == "reml-profile-web" {
        parse(&format!(
            "module {module_path}\npub trait StructuredClone {{}}\nimpl StructuredClone for int {{}}\n"
        ))
    } else {
        parse(&format!(
            "module {module_path}\npub trait HostMessage {{}}\nimpl HostMessage for int {{}}\n"
        ))
    };
    let provider_report =
        TypecheckDriver::infer_module(Some(&provider_source), &TypecheckConfig::default());
    assert!(
        provider_report.is_success(),
        "{:?}",
        provider_report.violations
    );
    let package = PackageIdentity {
        name: package_name.into(),
        resolved_version: "0.1.0".into(),
        source_identity: format!("fixture:runtime-profiles/{package_name}"),
        checksum_sha256: "e".repeat(64),
    };
    let artifact = export_trait_environment(
        &provider_source,
        &provider_report.typed_module,
        package.clone(),
        module_path,
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: format!("{package_name}:test"),
        },
    )
    .expect("profile provider artifact");
    (artifact, package)
}

fn lock(package: PackageIdentity, alias: &str) -> PackageResolutionLock {
    PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: alias.into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: String::new(),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    }
}

#[test]
fn host_profile_artifact_does_not_expose_web_apis() {
    let (artifact, package) = profile_artifact("reml-profile-host", "Profile.Host");
    let mut lock = lock(package, "HostProfile");
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&artifact).expect("artifact hash");
    let consumer = ParserDriver::parse(
        r#"
use package(HostProfile).profile.web as Web

fn abort(controller: AbortController, reason: string) -> () {
  Web.abort(controller, reason)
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
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved host profile typecheck");
    assert!(
        !output.report.is_success(),
        "host artifact must not activate profile.web"
    );
    assert!(output.report.violations.iter().any(|violation| {
        violation.code == "profile.artifact.required"
            && violation.message.contains("reml-profile-web")
    }));
}

#[test]
fn only_the_resolved_web_profile_enables_eight_apis() {
    let (artifact, package) = profile_artifact("reml-profile-web", "Profile.Web");
    let mut lock = lock(package, "WebProfile");
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&artifact).expect("artifact hash");
    let consumer = ParserDriver::parse(
        r#"
use package(WebProfile).profile.web as Web

fn abort(controller: AbortController, reason: string) -> () {
  Web.abort(controller, reason)
}

fn body_stream(response: WebResponse) -> AsyncStream<bytes> {
  Web.body_stream(response)
}

fn clone_value(value: int, limits: CloneLimits) -> Result<int, WebError> {
  Web.clone(value, limits)
}

fn fetch(request: WebRequest, options: FetchOptions) -> Result<WebResponse, WebError> {
  Web.fetch(request, options)
}

fn load(storage: WebStorage, key: string) -> Result<Option<int>, WebError> {
  Web.load(storage, key)
}

fn parse_url(text: string, base: Option<Url>) -> Result<Url, UrlError> {
  Web.parse_url(text, base)
}

fn storage(namespace: string) -> Result<WebStorage, WebError> {
  Web.storage(namespace)
}

fn store(storage: WebStorage, key: string, value: int) -> Result<(), WebError> {
  Web.store(storage, key, value)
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
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved web profile typecheck");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "profile.web.abort",
        "profile.web.body_stream",
        "profile.web.clone",
        "profile.web.fetch",
        "profile.web.load",
        "profile.web.parse_url",
        "profile.web.storage",
        "profile.web.store",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}にStdApiIdが必要: {:?}",
            output
                .report
                .mir
                .functions
                .iter()
                .flat_map(|function| function.exprs.iter())
                .filter_map(|expr| expr.std_api_id)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn web_profile_artifact_does_not_expose_host_apis() {
    let (artifact, package) = profile_artifact("reml-profile-web", "Profile.Web");
    let mut lock = lock(package, "WebProfile");
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&artifact).expect("artifact hash");
    let consumer = ParserDriver::parse(
        r#"
use package(WebProfile).profile.host.event as HostEvent

fn create_loop(options: EventLoopOptions) -> EventLoop {
  HostEvent.create_loop(options)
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
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved web profile typecheck");
    assert!(
        !output.report.is_success(),
        "web artifact must not activate profile.host"
    );
    assert!(output.report.violations.iter().any(|violation| {
        violation.code == "profile.artifact.required"
            && violation.message.contains("reml-profile-host")
    }));
}
