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

fn resolved_math_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Math\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-math".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-math".into(),
        checksum_sha256: "2".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Math",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-math:test".into(),
        },
    )
    .expect("official math package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialMath".into(),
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
            "official.math.correlation",
            "official.math.map",
            "official.math.mean",
            "official.math.quantile",
            "official.math.reduce",
            "official.math.variance",
            "official.math.array.broadcast",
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

const CONSUMER: &str = r#"use package(OfficialMath).official.math as Math
use package(OfficialMath).official.math.array as ArrayMath
fn broadcast(left: ArrayView<float>, right: ArrayView<float>) -> Result<(ArrayView<float>, ArrayView<float>), ShapeError> { ArrayMath.broadcast(left, right) }
fn correlation(left: ArrayView<float>, right: ArrayView<float>, options: StatsOptions) -> Result<float, StatsError> { Math.correlation(left, right, options) }
fn map(values: ArrayView<float>, f: (float) -> float) -> Result<Array<float>, StatsError> { Math.map(values, f) }
fn mean(values: ArrayView<float>, options: StatsOptions) -> Result<float, StatsError> { Math.mean(values, options) }
fn quantile(values: ArrayView<float>, probability: float, method: QuantileMethod) -> Result<float, StatsError> { Math.quantile(values, probability, method) }
fn reduce(values: ArrayView<float>, reducer: Reducer<float, float>) -> Result<float, StatsError> { Math.reduce(values, reducer) }
fn variance(values: ArrayView<float>, options: VarianceOptions) -> Result<float, StatsError> { Math.variance(values, options) }
"#;

#[test]
fn official_math_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_math_package_enables_seven_values_and_eight_types() {
    assert!(resolved_math_report(CONSUMER));
}

#[test]
fn statistics_signatures_require_explicit_options() {
    for method in ["mean", "variance"] {
        let missing_options = format!(
            "use package(OfficialMath).official.math as Math
fn bad(values: ArrayView<float>) -> Result<float, StatsError> {{ Math.{method}(values) }}
"
        );
        assert!(!resolved_math_report(&missing_options), "{method}");
    }
}

#[test]
fn historical_statistics_names_do_not_resolve_as_package_members() {
    for (method, options) in [("mean", "StatsOptions"), ("variance", "VarianceOptions")] {
        let historical = format!(
            "use package(OfficialMath).official.math.array as ArrayMath
fn bad(values: ArrayView<float>, options: {options}) -> Result<float, StatsError> {{ ArrayMath.{method}(values, options) }}
"
        );
        assert!(!resolved_math_report(&historical), "{method}");
    }
}
