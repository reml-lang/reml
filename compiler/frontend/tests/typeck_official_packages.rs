//! Every official package resolves only through its own dependency edge.
use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};

fn fingerprints(source: &str) -> TraitArtifactFingerprints {
    TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: source.into(),
    }
}

fn identity(name: &str, checksum: &str) -> PackageIdentity {
    PackageIdentity {
        name: name.into(),
        resolved_version: "0.1.0".into(),
        source_identity: format!("fixture:packages/{name}"),
        checksum_sha256: checksum.repeat(64),
    }
}

/// Checks `consumer` with `package` as its only dependency.
fn check(package: &str, alias: &str, consumer: &str) -> TypecheckReport {
    let namespace = match package
        .strip_prefix("reml-official-")
        .expect("official package")
    {
        "archive" => "Official.Archive",
        "locale" => "Official.Locale",
        "math" => "Official.Math",
        "parse" => "Official.Parse",
        "testing" => "Official.Testing",
        "text" => "Official.Text",
        "time" => "Official.Time",
        other => panic!("unknown package: {other}"),
    };
    let source = ParserDriver::parse(&format!("module {namespace}\n"));
    let source = source.value.expect("package AST");
    let report = TypecheckDriver::infer_module(Some(&source), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let package = identity(package, "e");
    let artifact = export_trait_environment(
        &source,
        &report.typed_module,
        package.clone(),
        namespace,
        fingerprints("package:test"),
    )
    .expect("package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: identity("consumer", "c"),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: alias.into(),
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
    TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        fingerprints("consumer:test"),
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved package typecheck")
    .report
}

fn codes(report: &TypecheckReport) -> Vec<&str> {
    let mut codes: Vec<_> = report.violations.iter().map(|item| item.code).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

struct Surface {
    package: &'static str,
    alias: &'static str,
    consumer: &'static str,
    /// The operations whose identities must reach MIR.
    operations: &'static [&'static str],
}

const SURFACES: &[Surface] = &[
    Surface {
        package: "reml-official-locale",
        alias: "OfficialLocale",
        consumer: r#"use package(OfficialLocale).official.locale as Locale
use base.builtin.map as Map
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
"#,
        operations: &[
            "official.locale.collator",
            "official.locale.compare",
            "official.locale.data_version",
            "official.locale.format_message",
            "official.locale.format_message_with_resolution",
            "official.locale.parse",
            "official.locale.plural_category",
            "official.locale.system",
        ],
    },
    Surface {
        package: "reml-official-math",
        alias: "OfficialMath",
        consumer: r#"use package(OfficialMath).official.math as Math
use package(OfficialMath).official.math.array as ArrayMath
fn broadcast(left: ArrayView<float>, right: ArrayView<float>) -> Result<(ArrayView<float>, ArrayView<float>), ShapeError> { ArrayMath.broadcast(left, right) }
fn correlation(left: ArrayView<float>, right: ArrayView<float>, options: StatsOptions) -> Result<float, StatsError> { Math.correlation(left, right, options) }
fn map(values: ArrayView<float>, f: (float) -> float) -> Result<Array<float>, StatsError> { Math.map(values, f) }
fn mean(values: ArrayView<float>, options: StatsOptions) -> Result<float, StatsError> { Math.mean(values, options) }
fn quantile(values: ArrayView<float>, probability: float, method: QuantileMethod) -> Result<float, StatsError> { Math.quantile(values, probability, method) }
fn reduce(values: ArrayView<float>, reducer: Reducer<float, float>) -> Result<float, StatsError> { Math.reduce(values, reducer) }
fn variance(values: ArrayView<float>, options: VarianceOptions) -> Result<float, StatsError> { Math.variance(values, options) }
"#,
        operations: &[
            "official.math.correlation",
            "official.math.map",
            "official.math.mean",
            "official.math.quantile",
            "official.math.reduce",
            "official.math.variance",
            "official.math.array.broadcast",
        ],
    },
    Surface {
        package: "reml-official-parse",
        alias: "OfficialParse",
        consumer: r#"use package(OfficialParse).official.parse.tooling as Tooling
fn parse<T>(parser: Parser<T>, document: SourceDocument, options: ToolingParseOptions) -> Result<ToolingParse<T>, ToolingError> { Tooling.parse_document(parser, document, options) }
fn tree<T>(snapshot: ToolingParse<T>) -> ConcreteSyntaxTree { Tooling.concrete_tree(snapshot) }
fn diagnostics<T>(snapshot: ToolingParse<T>) -> List<Diagnostic> { Tooling.diagnostics(snapshot) }
fn publish<T>(snapshot: ToolingParse<T>, related: List<SourceDocument>) -> Result<string, ToolingError> { Tooling.encode_publish_diagnostics(snapshot, related) }
fn source_map<T>(snapshot: ToolingParse<T>) -> SourceMap { Tooling.source_map(snapshot) }
fn update<T>(snapshot: ToolingParse<T>, changes: List<TextChange>) -> Result<ToolingParse<T>, ToolingError> { Tooling.update(snapshot, changes) }
fn literal_inputs() -> (SourceDocument, ToolingParseOptions, TextChange) {
  let document: SourceDocument = {source_id: "memo.reml", version: 7, text: "α"}
  let options: ToolingParseOptions = {max_bytes: 128, max_nodes: 128, max_diagnostics: 8, preserve_trivia: true}
  let change: TextChange = {expected_version: 7, start_byte: 0, end_byte: 2, replacement: "雪"}
  (document, options, change)
}
"#,
        operations: &[
            "official.parse.tooling.concrete_tree",
            "official.parse.tooling.diagnostics",
            "official.parse.tooling.encode_publish_diagnostics",
            "official.parse.tooling.parse_document",
            "official.parse.tooling.source_map",
            "official.parse.tooling.update",
        ],
    },
    Surface {
        package: "reml-official-testing",
        alias: "OfficialTesting",
        consumer: TESTING,
        operations: &[
            "official.testing.benchmark.benchmark",
            "official.testing.doctest.discover",
            "official.testing.doctest.run",
            "official.testing.doctest.run_cases",
            "official.testing.property.property",
            "official.testing.property.property_with_shrink",
            "official.testing.property.run",
            "official.testing.property.run_cases",
            "official.testing.snapshot.assert_snapshot",
        ],
    },
    Surface {
        package: "reml-official-text",
        alias: "OfficialText",
        consumer: r#"use package(OfficialText).official.text.template as TemplateApi
fn compile_template(source: string, limits: TemplateLimits) -> Result<Template, TemplateError> { TemplateApi.compile(source, limits) }
fn render_template(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> { TemplateApi.render(template, values, options) }
fn compile_with_filters(source: string, limits: TemplateLimits, filters: TemplateFilters) -> Result<Template, TemplateError> { TemplateApi.compile_with_filters(source, limits, filters) }
fn identity(value: TemplateValue, _args: List<TemplateValue>) -> Result<TemplateValue, TemplateError> { Ok(value) }
fn register_identity() -> Result<TemplateFilters, TemplateError> {
    let callback = identity
    TemplateApi.filters.register_pure(TemplateApi.filters.empty(), "identity", callback)
}
fn discard(_chunk: string) -> Result<Unit, TemplateError> { Ok(()) }
fn stream(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<Unit, TemplateError> !{} {
    TemplateApi.render_to_sink(template, values, options, discard)
}
fn template_diagnostic(error: TemplateError) -> Diagnostic { TemplateApi.to_diagnostic(error) }
"#,
        operations: &[
            "official.text.template.compile",
            "official.text.template.compile_with_filters",
            "official.text.template.filters.empty",
            "official.text.template.filters.register_pure",
            "official.text.template.render",
            "official.text.template.render_to_sink",
            "std.text.template.to_diagnostic",
        ],
    },
    Surface {
        package: "reml-official-time",
        alias: "OfficialTime",
        consumer: r#"use package(OfficialTime).official.time.civil as Civil
fn version(database: TimeZoneDatabase) -> string { Civil.database_version(database) }
fn format(value: OffsetDateTime, precision: TimePrecision) -> string { Civil.format_iso8601(value, precision) }
fn localized(value: ZonedDateTime, locale: LocaleId) -> Result<string, LocalizedDateTimeError> { Civil.format_localized(value, locale) }
fn zone(timestamp: Timestamp, zone: TimeZone) -> ZonedDateTime { Civil.in_zone(timestamp, zone) }
fn load(name: string, database: TimeZoneDatabase) -> Result<TimeZone, TimeZoneError> { Civil.load_zone(name, database) }
fn date() -> Result<LocalDateTime, LocalTimeError> { Civil.local_datetime(2024, 11, 3, 1, 30, 0, 0) }
fn locale_version() -> string { Civil.locale_data_version() }
fn parse_time(text: string) -> Result<OffsetDateTime, DateTimeParseError> { Civil.parse_rfc3339(text) }
fn local(value: LocalDateTime, zone: TimeZone, policy: LocalTimePolicy) -> Result<ZonedDateTime, LocalTimeError> { Civil.resolve_local(value, zone, policy) }
fn instant(value: ZonedDateTime) -> Timestamp { Civil.to_timestamp(value) }
"#,
        operations: &[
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
        ],
    },
    Surface {
        package: "reml-official-archive",
        alias: "OfficialPackage",
        consumer: "use package(OfficialPackage).official.archive as Archive\nfn stop(reader: ArchiveReader) -> Result<(), ArchiveError> { Archive.close(reader) }\n",
        operations: &[
            "official.archive.close",
        ],
    },
];

const TESTING: &str = r#"use package(OfficialTesting).official.testing.benchmark as Benchmarking
use package(OfficialTesting).official.testing.doctest as DocTestApi
use package(OfficialTesting).official.testing.property as Property
use package(OfficialTesting).official.testing.snapshot as SnapshotApi
fn make_benchmark(name: string, context: BenchmarkContext, run: (BenchmarkContext) -> Unit) -> Result<Benchmark, official.testing.TestFailure> { Benchmarking.benchmark(name, context, run) }
fn discover_docs(paths: List<Path>, options: official.testing.TestOptions) -> Result<List<DocTest>, official.testing.TestFailure> { DocTestApi.discover(paths, options) }
fn core_count(report: std.test.TestReport) -> uint { report.not_run }
fn official_count(report: official.testing.TestReport) -> uint { report.discovered }
fn run_docs(tests: List<DocTest>, options: official.testing.TestOptions) -> official.testing.TestReport { DocTestApi.run(tests, options) }
fn run_doc_cases(tests: List<DocTest>, options: official.testing.TestOptions, policy: official.testing.CasePolicy, evaluate: (DocTest) -> Result<string, official.testing.TestFailure>) -> official.testing.CaseReport { DocTestApi.run_cases(tests, options, policy, evaluate) }
fn make_property<T>(name: string, generator: Generator<T>, check: (T) -> Result<Unit, official.testing.TestFailure>) -> PropertyTest { Property.property(name, generator, check) }
fn make_shrinking_property<T>(name: string, generator: Generator<T>, check: (T) -> Result<Unit, official.testing.TestFailure>, shrink: (T) -> List<T>) -> PropertyTest { Property.property_with_shrink(name, generator, check, shrink) }
fn run_property(property_test: PropertyTest, options: PropertyOptions) -> PropertyReport { Property.run(property_test, options) }
fn run_cases(property_test: PropertyTest, options: PropertyOptions, policy: official.testing.CasePolicy) -> official.testing.CaseReport { Property.run_cases(property_test, options, policy) }
fn check_snapshot<T: Snapshot>(name: string, value: T, policy: SnapshotPolicy) -> Result<Unit, official.testing.TestFailure> { SnapshotApi.assert_snapshot(name, value, policy) }
"#;

#[test]
fn a_surface_resolves_only_through_its_own_package() {
    for surface in SURFACES {
        let (package, alias) = (surface.package, surface.alias);
        let parsed = ParserDriver::parse(surface.consumer);
        let builtin =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(!builtin.is_success(), "{package} without a package");

        let other = match package {
            "reml-official-math" => "reml-official-time",
            _ => "reml-official-math",
        };
        let unrelated = check(other, alias, surface.consumer);
        assert!(!unrelated.is_success(), "{package} through {other}");

        let report = check(package, alias, surface.consumer);
        assert!(report.is_success(), "{package}: {:?}", report.violations);
        for operation in surface.operations {
            let id = StdApiId::from_canonical_path(operation);
            let mut expressions = report.mir.functions.iter().flat_map(|item| &item.exprs);
            assert!(
                expressions.any(|expr| expr.std_api_id == Some(id)),
                "{operation} has no identity in MIR"
            );
        }
    }
}

#[test]
fn calls_that_do_not_match_a_signature_are_rejected() {
    let mut mismatches = Vec::new();
    for (package, alias, source, code) in [
        (
            "reml-official-locale",
            "OfficialLocale",
            r#"use package(OfficialLocale).official.locale as Locale
fn bad(locale: LocaleId) -> Result<Collator, LocaleError> { Locale.collator(locale) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-locale",
            "OfficialLocale",
            r#"use package(OfficialLocale).official.locale as Locale
fn bad(locale: Locale, options: CollationOptions) -> Result<Collator, LocaleError> { Locale.collator(locale, options) }
"#,
            "type.unresolved_ident",
        ),
        (
            "reml-official-parse",
            "OfficialParse",
            r#"use package(OfficialParse).official.parse.tooling as Tooling
fn bad<T>(parser: Parser<T>, document: SourceDocument, options: ToolingParseOptions) -> ToolingParse<T> { Tooling.parse_document(parser, document, options) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-time",
            "OfficialTime",
            r#"use package(OfficialTime).official.time.civil as Civil
fn bad(name: string) -> Result<TimeZone, TimeZoneError> { Civil.load_zone(name) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-time",
            "OfficialTime",
            r#"use package(OfficialTime).official.time.civil as Civil
fn bad(value: OffsetDateTime) -> string { Civil.format_iso8601(value) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-math",
            "OfficialMath",
            r#"use package(OfficialMath).official.math as Math
fn bad(values: ArrayView<float>) -> Result<float, StatsError> { Math.mean(values) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-math",
            "OfficialMath",
            r#"use package(OfficialMath).official.math.array as ArrayMath
fn bad(values: ArrayView<float>, options: StatsOptions) -> Result<float, StatsError> { ArrayMath.mean(values, options) }
"#,
            "language.module.item_unresolved",
        ),
        (
            "reml-official-math",
            "OfficialMath",
            r#"use package(OfficialMath).official.math as Math
fn bad(values: ArrayView<float>) -> Result<float, StatsError> { Math.variance(values) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-math",
            "OfficialMath",
            r#"use package(OfficialMath).official.math.array as ArrayMath
fn bad(values: ArrayView<float>, options: VarianceOptions) -> Result<float, StatsError> { ArrayMath.variance(values, options) }
"#,
            "language.module.item_unresolved",
        ),
        (
            "reml-official-time",
            "OfficialTime",
            r#"fn local(value: ZonedDateTime) -> LocalDateTime = value.local
"#,
            "language.scope.unresolved_ident",
        ),
        (
            "reml-official-testing",
            "OfficialTesting",
            r#"use package(OfficialTesting).official.testing.doctest as DocTestApi
fn bad_discover(paths: List<Path>) -> Result<List<DocTest>, official.testing.TestFailure> { DocTestApi.discover(paths) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-testing",
            "OfficialTesting",
            r#"use package(OfficialTesting).official.testing.snapshot as SnapshotApi
fn bad_snapshot<T: Snapshot>(name: string, value: T) -> Result<Unit, official.testing.TestFailure> { SnapshotApi.assert_snapshot(name, value) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-text",
            "OfficialText",
            r#"use package(OfficialText).official.text.template as TemplateApi
fn bad(source: string) -> Result<Template, TemplateError> { TemplateApi.compile(source) }
"#,
            "type.mismatch",
        ),
        (
            "reml-official-text",
            "OfficialText",
            r#"use package(OfficialText).official.text.template as TemplateApi
fn bad(template: Template, values: Map<string, TemplateValue>) -> Result<string, TemplateError> { TemplateApi.render(template, values) }
"#,
            "type.mismatch",
        ),
    ] {
        let report = check(package, alias, source);
        if !codes(&report).contains(&code) {
            mismatches.push(format!("{:?}\n{source}", report.violations));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn property_shrinking_uses_the_generator_item_type() {
    let invalid = TESTING.replace("shrink: (T) -> List<T>", "shrink: (string) -> List<string>");
    assert_ne!(invalid, TESTING);
    let report = check("reml-official-testing", "OfficialTesting", &invalid);
    assert_eq!(codes(&report), ["type.mismatch"]);
}

#[test]
fn doctest_runner_checks_the_evaluators_effects() {
    let source = TESTING.to_owned()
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
    assert!(check("reml-official-testing", "OfficialTesting", &source).is_success());
    assert!(!check(
        "reml-official-testing",
        "OfficialTesting",
        &source.replace("!{test, io}", "!{test}")
    )
    .is_success());
}

#[test]
fn streaming_render_accounts_for_sink_effects() {
    for call in [
        "TemplateApi.render_to_sink(template, values, options, write)",
        "let render = TemplateApi.render_to_sink\n    render(template, values, options, write)",
    ] {
        let consumer = format!(
            r#"use package(OfficialText).official.text.template as TemplateApi
fn write(chunk: string) -> Result<Unit, TemplateError> {{
    println(chunk)
    Ok(())
}}
fn wrongly_pure(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<Unit, TemplateError> !{{}} {{
    {call}
}}
"#,
        );
        let report = check("reml-official-text", "OfficialText", &consumer);
        assert!(!report.is_success(), "{call}");
        assert!(
            report
                .violations
                .iter()
                .any(|violation| { violation.code == "effects.contract.mismatch" }),
            "{:?}",
            report.violations
        );
    }
}

#[test]
fn pure_filter_registration_checks_the_callback_before_it_escapes() {
    for (consumer, code) in [
        (
            r#"use package(OfficialText).official.text.template.filters as Filters
fn noisy(value: TemplateValue, _args: List<TemplateValue>) -> Result<TemplateValue, TemplateError> {
    println("side effect")
    Ok(value)
}

fn register() -> Result<TemplateFilters, TemplateError> {
    Filters.register_pure(Filters.empty(), "noisy", noisy)
}
"#,
            "effects.purity.violated",
        ),
        (
            r#"use package(OfficialText).official.text.template.filters as Filters
fn register_dynamic(callback: (TemplateValue, List<TemplateValue>) -> Result<TemplateValue, TemplateError>) -> Result<TemplateFilters, TemplateError> {
    Filters.register_pure(Filters.empty(), "dynamic", callback)
}
"#,
            "effects.purity.violated",
        ),
        (
            r#"use package(OfficialText).official.text.template.filters as Filters
fn hold_registration() -> int {
    let register = Filters.register_pure
    0
}
"#,
            "template.filter.registration_requires_call",
        ),
        (
            r#"use package(OfficialText).official.text.template.filters as Filters
fn identity(value: TemplateValue, _args: List<TemplateValue>) -> Result<TemplateValue, TemplateError> {
    Ok(value)
}
let ill_effect = {
    let identity = (value, _args) => { println("side effect"); Ok(value) }
    Filters.register_pure(Filters.empty(), "side_effect", identity)
}
"#,
            "effects.purity.violated",
        ),
        (
            r#"use package(OfficialText).official.text.template.filters as Filters
fn identity(value: TemplateValue, _args: List<TemplateValue>) -> Result<TemplateValue, TemplateError> {
    Ok(value)
}
test filter_shadowing {
    let identity = (value, _args) => { println("side effect"); Ok(value) }
    expect match Filters.register_pure(Filters.empty(), "side_effect", identity) {
    | Ok(_) -> true
    | Err(_) -> false
    }
}
"#,
            "effects.purity.violated",
        ),
    ] {
        let report = check("reml-official-text", "OfficialText", consumer);
        assert!(!report.can_publish_mir(), "{consumer}");
        assert!(
            report.violations.iter().any(|issue| issue.code == code),
            "{:?}",
            report.violations
        );
    }
}
