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

fn resolved_testing_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Testing\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-testing".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-testing".into(),
        checksum_sha256: "9".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Testing",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-testing:test".into(),
        },
    )
    .expect("official testing package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialTesting".into(),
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
        let observed = report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter_map(|expr| expr.std_api_id)
            .collect::<Vec<_>>();
        for path in [
            "official.testing.benchmark.benchmark",
            "official.testing.doctest.discover",
            "official.testing.doctest.run",
            "official.testing.doctest.run_cases",
            "official.testing.fuzz.target",
            "official.testing.property.property",
            "official.testing.property.property_with_shrink",
            "official.testing.property.run",
            "official.testing.property.run_cases",
            "official.testing.snapshot.assert_snapshot",
        ] {
            let id = StdApiId::from_canonical_path(path);
            assert!(
                report
                    .mir
                    .functions
                    .iter()
                    .flat_map(|function| function.exprs.iter())
                    .any(|expr| expr.std_api_id == Some(id)),
                "{path}にStdApiIdが必要; observed={observed:?}"
            );
        }
    }
    report.is_success()
}

const CONSUMER: &str = r#"use package(OfficialTesting).official.testing.benchmark as Benchmarking
use package(OfficialTesting).official.testing.doctest as DocTestApi
use package(OfficialTesting).official.testing.fuzz as Fuzz
use package(OfficialTesting).official.testing.property as Property
use package(OfficialTesting).official.testing.snapshot as SnapshotApi
fn make_benchmark(name: string, context: BenchmarkContext, run: (BenchmarkContext) -> Unit) -> Result<Benchmark, official.testing.TestFailure> { Benchmarking.benchmark(name, context, run) }
fn discover_docs(paths: List<Path>, options: official.testing.TestOptions) -> Result<List<DocTest>, official.testing.TestFailure> { DocTestApi.discover(paths, options) }
fn core_count(report: std.testing.TestReport) -> uint { report.not_run }
fn official_count(report: official.testing.TestReport) -> uint { report.discovered }
fn run_docs(tests: List<DocTest>, options: official.testing.TestOptions) -> official.testing.TestReport { DocTestApi.run(tests, options) }
fn run_doc_cases(tests: List<DocTest>, options: official.testing.TestOptions, policy: official.testing.CasePolicy, evaluate: (DocTest) -> Result<string, official.testing.TestFailure>) -> official.testing.CaseReport { DocTestApi.run_cases(tests, options, policy, evaluate) }
fn fuzz<Input: Arbitrary>(name: string, check: (Input) -> Result<Unit, official.testing.TestFailure>) -> FuzzTarget { Fuzz.target(name, check) }
fn make_property<T>(name: string, generator: Generator<T>, check: (T) -> Result<Unit, official.testing.TestFailure>) -> PropertyTest { Property.property(name, generator, check) }
fn make_shrinking_property<T>(name: string, generator: Generator<T>, check: (T) -> Result<Unit, official.testing.TestFailure>, shrink: (T) -> List<T>) -> PropertyTest { Property.property_with_shrink(name, generator, check, shrink) }
fn run_property(property_test: PropertyTest, options: PropertyOptions) -> PropertyReport { Property.run(property_test, options) }
fn run_cases(property_test: PropertyTest, options: PropertyOptions, policy: official.testing.CasePolicy) -> official.testing.CaseReport { Property.run_cases(property_test, options, policy) }
fn check_snapshot<T: Snapshot>(name: string, value: T, policy: SnapshotPolicy) -> Result<Unit, official.testing.TestFailure> { SnapshotApi.assert_snapshot(name, value, policy) }
"#;

#[test]
fn official_testing_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_testing_package_enables_its_values_and_report_types() {
    assert!(resolved_testing_report(CONSUMER));
}

#[test]
fn property_shrinking_uses_the_generator_item_type() {
    let invalid = CONSUMER.replace("shrink: (T) -> List<T>", "shrink: (Str) -> List<Str>");
    assert!(!resolved_testing_report(&invalid));
}

#[test]
fn doctest_runner_checks_the_evaluators_effects() {
    let source = CONSUMER.to_owned()
        + r#"
fn evaluate(_: DocTest) -> Result<string, official.testing.TestFailure> {
  let _ = println("opened")
  Ok("")
}
fn guarded(tests: List<DocTest>, options: official.testing.TestOptions, policy: official.testing.CasePolicy) -> official.testing.CaseReport !{test, io} {
  let run = DocTestApi.run_cases
  run(tests, options, policy, evaluate)
}
"#;
    assert!(resolved_testing_report(&source));
    assert!(!resolved_testing_report(
        &source.replace("!{test, io}", "!{test}")
    ));
}

#[test]
fn doctest_and_snapshot_require_explicit_arguments() {
    let missing = r#"use package(OfficialTesting).official.testing.doctest as DocTestApi
use package(OfficialTesting).official.testing.snapshot as SnapshotApi
fn bad_discover(paths: List<Path>) -> Result<List<DocTest>, official.testing.TestFailure> { DocTestApi.discover(paths) }
fn bad_snapshot<T: Snapshot>(name: string, value: T) -> Result<Unit, official.testing.TestFailure> { SnapshotApi.assert_snapshot(name, value) }
"#;
    assert!(!resolved_testing_report(missing));
}
