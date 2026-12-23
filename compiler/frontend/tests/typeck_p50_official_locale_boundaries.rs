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

fn resolved_locale_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Locale\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-locale".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-locale".into(),
        checksum_sha256: "1".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Locale",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-locale:test".into(),
        },
    )
    .expect("official locale package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialLocale".into(),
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
            "official.locale.collator",
            "official.locale.compare",
            "official.locale.data_version",
            "official.locale.format_message",
            "official.locale.format_message_with_resolution",
            "official.locale.parse",
            "official.locale.plural_category",
            "official.locale.system",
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

const CONSUMER: &str = r#"use package(OfficialLocale).official.locale as Locale
use std.collections.map as Map
fn parse_locale(tag: string) -> Result<LocaleId, LocaleError> { Locale.parse(tag) }
fn build_collator(locale: LocaleId, options: CollationOptions) -> Result<Collator, LocaleError> { Locale.collator(locale, options) }
fn compare(collator: Collator, left: string, right: string) -> Ordering { Locale.compare(collator, left, right) }
fn version() -> string { Locale.data_version() }
fn message(catalog: MessageCatalog, locale: LocaleId, key: string, arguments: Map<string, MessageValue>) -> Result<string, LocaleError> { Locale.format_message(catalog, locale, key, arguments) }
fn message_with_resolution(catalog: MessageCatalog, locale: LocaleId, key: string, arguments: Map<string, MessageValue>) -> Result<FormattedMessage, LocaleError> { Locale.format_message_with_resolution(catalog, locale, key, arguments) }
fn plural(locale: LocaleId, value: Decimal, kind: PluralKind) -> Result<PluralCategory, LocaleError> { Locale.plural_category(locale, value, kind) }
fn current() -> Result<LocaleId, LocaleError> !{runtime} { Locale.system() }
fn options() -> CollationOptions {
  { sensitivity: "tertiary", numeric: false, case_level: false, alternate_shifted: false, backward_second_level: false }
}
fn catalog(locale: LocaleId) -> MessageCatalog {
  let localized = Map.insert(Map.empty_map(), "items", "値")
  { default_locale: locale, messages: Map.insert(Map.empty_map(), "ja", localized) }
}
"#;

#[test]
fn official_locale_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_locale_package_enables_the_locale_surface() {
    assert!(resolved_locale_report(CONSUMER));
}

#[test]
fn locale_signatures_reject_missing_options_and_duplicate_locale_types() {
    let missing_options = r#"use package(OfficialLocale).official.locale as Locale
fn bad(locale: LocaleId) -> Result<Collator, LocaleError> { Locale.collator(locale) }
"#;
    assert!(!resolved_locale_report(missing_options));
    let duplicate_locale = r#"use package(OfficialLocale).official.locale as Locale
fn bad(locale: Locale, options: CollationOptions) -> Result<Collator, LocaleError> { Locale.collator(locale, options) }
"#;
    assert!(!resolved_locale_report(duplicate_locale));
}
