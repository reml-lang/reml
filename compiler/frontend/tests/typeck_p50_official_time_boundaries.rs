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

fn resolved_time_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Time\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-time".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-time".into(),
        checksum_sha256: "1".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Time",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-time:test".into(),
        },
    )
    .expect("official time package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialTime".into(),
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
            "official.time.civil.database_version",
            "official.time.civil.format_iso8601",
            "official.time.civil.format_localized",
            "official.time.civil.in_zone",
            "official.time.civil.load_zone",
            "official.time.civil.local_datetime",
            "official.time.civil.locale_data_version",
            "official.time.civil.parse_rfc3339",
            "official.time.civil.resolve_local",
            "official.time.civil.to_timestamp",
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

const CONSUMER: &str = r#"use package(OfficialTime).official.time.civil as Civil
fn version(database: TimeZoneDatabase) -> string { Civil.database_version(database) }
fn format(value: OffsetDateTime, precision: TimePrecision) -> string { Civil.format_iso8601(value, precision) }
fn localized(value: ZonedDateTime, locale: LocaleId) -> Result<string, LocalizedDateTimeError> { Civil.format_localized(value, locale) }
fn zone(timestamp: Timestamp, zone: TimeZone) -> ZonedDateTime { Civil.in_zone(timestamp, zone) }
fn load(name: string, database: TimeZoneDatabase) -> Result<TimeZone, TimeZoneError> { Civil.load_zone(name, database) }
fn date() -> Result<LocalDateTime, LocalTimeError> { Civil.local_datetime(year: 2024, month: 11, day: 3, hour: 1, minute: 30, second: 0, nanosecond: 0) }
fn locale_version() -> string { Civil.locale_data_version() }
fn parse_time(text: string) -> Result<OffsetDateTime, DateTimeParseError> { Civil.parse_rfc3339(text) }
fn local(value: LocalDateTime, zone: TimeZone, policy: LocalTimePolicy) -> Result<ZonedDateTime, LocalTimeError> { Civil.resolve_local(value, zone, policy) }
fn instant(value: ZonedDateTime) -> Timestamp { Civil.to_timestamp(value) }
"#;

#[test]
fn official_time_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_time_package_enables_the_civil_time_surface() {
    assert!(resolved_time_report(CONSUMER));
}

#[test]
fn zoned_date_time_does_not_expose_its_private_local_projection() {
    assert!(!resolved_time_report(
        "fn local(value: ZonedDateTime) -> LocalDateTime = value.local"
    ));
}

#[test]
fn time_signatures_require_explicit_arguments() {
    let missing_database = r#"use package(OfficialTime).official.time.civil as Civil
fn bad(name: string) -> Result<TimeZone, TimeZoneError> { Civil.load_zone(name) }
"#;
    assert!(!resolved_time_report(missing_database));
    let missing_precision = r#"use package(OfficialTime).official.time.civil as Civil
fn bad(value: OffsetDateTime) -> string { Civil.format_iso8601(value) }
"#;
    assert!(!resolved_time_report(missing_precision));
}
