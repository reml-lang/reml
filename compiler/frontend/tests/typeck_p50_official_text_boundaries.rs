use reml_api_ids::StdApiId;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_text_report(consumer: &str) -> TypecheckReport {
    let package_source = parse("module Official.Text\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-text".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-text".into(),
        checksum_sha256: "7".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Text",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-text:test".into(),
        },
    )
    .expect("official text package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialText".into(),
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
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved package typecheck")
    .report
}

fn check_package_ids(report: &TypecheckReport) {
    for path in [
        "official.text.regex.captures",
        "official.text.regex.compile",
        "official.text.regex.find",
        "official.text.regex.is_match",
        "official.text.regex.options.default",
        "official.text.regex.replace",
        "official.text.regex.run_mode.default",
        "official.text.regex.to_diagnostic",
        "official.text.template.compile",
        "official.text.template.compile_with_capabilities",
        "official.text.template.compile_with_filters",
        "official.text.template.filters.empty",
        "official.text.template.filters.register_pure",
        "official.text.template.filters.register_secure",
        "official.text.template.render",
        "official.text.template.render_to_sink",
        "official.text.template.render_to_sink_with_capabilities",
        "official.text.template.render_with_capabilities",
        "official.text.template.to_diagnostic",
    ] {
        let identity = match path {
            "official.text.regex.options.default" => "std.text.regex.options.default",
            "official.text.regex.run_mode.default" => "std.text.regex.run_mode.default",
            "official.text.regex.to_diagnostic" => "std.text.regex.to_diagnostic",
            "official.text.template.to_diagnostic" => "std.text.template.to_diagnostic",
            _ => path,
        };
        let id = StdApiId::from_canonical_path(identity);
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

const CONSUMER: &str = r#"use package(OfficialText).official.text.regex as RegexApi
use package(OfficialText).official.text.template as TemplateApi
fn compile_regex(pattern: string, options: RegexOptions) -> Result<Regex, RegexError> { RegexApi.compile(pattern, options) }
fn regex_matches(regex: Regex, text: string) -> Result<bool, RegexError> { RegexApi.is_match(regex, text) }
fn regex_find(regex: Regex, text: string) -> Result<Option<Match>, RegexError> { RegexApi.find(regex, text) }
fn regex_captures(regex: Regex, text: string) -> Result<Option<Captures>, RegexError> { RegexApi.captures(regex, text) }
fn regex_replace(regex: Regex, text: string, replacement: Replacement, limit: USize) -> Result<string, RegexError> { RegexApi.replace(regex, text, replacement, limit) }
fn compile_template(source: string, limits: TemplateLimits) -> Result<Template, TemplateError> { TemplateApi.compile(source, limits) }
fn render_template(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> { TemplateApi.render(template, values, options) }
fn compile_with_filters(source: string, limits: TemplateLimits, filters: TemplateFilters) -> Result<Template, TemplateError> { TemplateApi.compile_with_filters(source, limits, filters) }
fn identity(value: TemplateValue, _args: List<TemplateValue>) -> Result<TemplateValue, TemplateError> { Ok(value) }
fn register_identity() -> Result<TemplateFilters, TemplateError> {
    let callback = identity
    TemplateApi.filters.register_pure(TemplateApi.filters.empty(), "identity", callback)
}
fn print_value(value: TemplateValue, _args: List<TemplateValue>) -> Result<TemplateValue, TemplateError> {
    println("callback")
    Ok(value)
}
fn register_protected() -> Result<TemplateFilters, TemplateError> !{runtime} {
    TemplateApi.filters.register_secure(TemplateApi.filters.empty(), "protected", print_value, "runtime.io", Stage.Stable)
}
fn compile_protected(source: string, limits: TemplateLimits, filters: TemplateFilters) -> Result<SecureTemplate, TemplateError> {
    TemplateApi.compile_with_capabilities(source, limits, filters)
}
fn render_protected(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> {
    TemplateApi.render_with_capabilities(template, values, options)
}
fn discard(_chunk: string) -> Result<Unit, TemplateError> { Ok(()) }
fn stream(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<Unit, TemplateError> !{} {
    TemplateApi.render_to_sink(template, values, options, discard)
}
fn stream_protected(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<Unit, TemplateError> {
    TemplateApi.render_to_sink_with_capabilities(template, values, options, discard)
}
fn regex_options() -> RegexOptions { RegexApi.options.default() }
fn regex_run_mode() -> RegexRunMode { RegexApi.run_mode.default() }
fn regex_diagnostic(error: RegexError) -> Diagnostic { RegexApi.to_diagnostic(error) }
fn template_diagnostic(error: TemplateError) -> Diagnostic { TemplateApi.to_diagnostic(error) }
"#;

#[test]
fn official_text_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_text_package_enables_values_and_types() {
    let report = resolved_text_report(CONSUMER);
    assert!(report.is_success(), "{:?}", report.violations);
    check_package_ids(&report);
}

#[test]
fn compile_and_render_require_explicit_arguments() {
    let missing = r#"use package(OfficialText).official.text.regex as RegexApi
use package(OfficialText).official.text.template as TemplateApi
fn bad_regex(pattern: string) -> Result<Regex, RegexError> { RegexApi.compile(pattern) }
fn bad_template(source: string) -> Result<Template, TemplateError> { TemplateApi.compile(source) }
fn bad_render(template: Template, values: Map<string, TemplateValue>) -> Result<string, TemplateError> { TemplateApi.render(template, values) }
"#;
    assert!(!resolved_text_report(missing).is_success());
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
        let report = resolved_text_report(&consumer);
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
    let identity = |value, _args| { println("side effect"); Ok(value) }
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
    let identity = |value, _args| { println("side effect"); Ok(value) }
    expect match Filters.register_pure(Filters.empty(), "side_effect", identity) {
    | Ok(_) -> true
    | Err(_) -> false
    }
}
"#,
            "effects.purity.violated",
        ),
    ] {
        let report = resolved_text_report(consumer);
        assert!(!report.can_publish_mir(), "{consumer}");
        assert!(
            report.violations.iter().any(|issue| issue.code == code),
            "{:?}",
            report.violations
        );
    }
}

#[test]
fn protected_rendering_preserves_the_open_callback_effect() {
    for source in [
        r#"use package(OfficialText).official.text.template as TemplateApi
fn restricted(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> !{runtime} {
    TemplateApi.render_with_capabilities(template, values, options)
}
"#,
        r#"use package(OfficialText).official.text.template as TemplateApi
fn unrestricted(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> {
    let run = TemplateApi.render_with_capabilities
    run(template, values, options)
}
fn restricted(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> !{runtime} {
    unrestricted(template, values, options)
}
"#,
    ] {
        let report = resolved_text_report(source);
        assert!(!report.can_publish_mir());
        assert!(
            report
                .violations
                .iter()
                .any(|item| item.code == "effects.contract.unproven"),
            "{:?}",
            report.violations
        );
    }
    let report = resolved_text_report(
        r#"use package(OfficialText).official.text.template as TemplateApi
fn mismatched(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError> {
    TemplateApi.render(template, values, options)
}
"#,
    );
    assert!(!report.can_publish_mir());
    assert!(
        report
            .violations
            .iter()
            .any(|item| item.code == "type.mismatch"),
        "{:?}",
        report.violations
    );
}
