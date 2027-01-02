//! `std.text.template` の型検査。引数の型と、フィルターと出力先の関数の効果を確かめる。
use reml_api_ids::StdApiId;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn every_operation_checks_with_its_types() {
    let report = check(
        r#"use std.text.template as TemplateApi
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
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for path in [
        "std.text.template.compile",
        "std.text.template.compile_with_filters",
        "std.text.template.filters.empty",
        "std.text.template.filters.register_pure",
        "std.text.template.render",
        "std.text.template.render_to_sink",
        "std.text.template.to_diagnostic",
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
fn limits_and_options_cannot_be_omitted() {
    for source in [
        r#"use std.text.template as TemplateApi
fn bad(source: string) -> Result<Template, TemplateError> { TemplateApi.compile(source) }
"#,
        r#"use std.text.template as TemplateApi
fn bad(template: Template, values: Map<string, TemplateValue>) -> Result<string, TemplateError> { TemplateApi.render(template, values) }
"#,
    ] {
        let report = check(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "{:?}",
            report.violations
        );
    }
}

#[test]
fn old_names_point_to_their_replacements() {
    for (old, new) in [
        (
            "std.text.template.render_to_string",
            "std.text.template.render",
        ),
        (
            "std.text.template.filter_registry.empty",
            "std.text.template.filters.empty",
        ),
        (
            "official.text.template.compile",
            "std.text.template.compile",
        ),
    ] {
        assert_eq!(
            reml_contracts::stdlib_api::moved_library_path(old).as_deref(),
            Some(new)
        );
    }
}

#[test]
fn streaming_render_accounts_for_sink_effects() {
    for call in [
        "TemplateApi.render_to_sink(template, values, options, write)",
        "let render = TemplateApi.render_to_sink\n    render(template, values, options, write)",
    ] {
        let consumer = format!(
            r#"use std.text.template as TemplateApi
fn write(chunk: string) -> Result<Unit, TemplateError> {{
    println(chunk)
    Ok(())
}}
fn wrongly_pure(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<Unit, TemplateError> !{{}} {{
    {call}
}}
"#,
        );
        let report = check(&consumer);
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
            r#"use std.text.template.filters as Filters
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
            r#"use std.text.template.filters as Filters
fn register_dynamic(callback: (TemplateValue, List<TemplateValue>) -> Result<TemplateValue, TemplateError>) -> Result<TemplateFilters, TemplateError> {
    Filters.register_pure(Filters.empty(), "dynamic", callback)
}
"#,
            "effects.purity.violated",
        ),
        (
            r#"use std.text.template.filters as Filters
fn hold_registration() -> int {
    let register = Filters.register_pure
    0
}
"#,
            "template.filter.registration_requires_call",
        ),
        (
            r#"use std.text.template.filters as Filters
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
            r#"use std.text.template.filters as Filters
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
        let report = check(consumer);
        assert!(!report.can_publish_mir(), "{consumer}");
        assert!(
            report.violations.iter().any(|issue| issue.code == code),
            "{:?}",
            report.violations
        );
    }
}
