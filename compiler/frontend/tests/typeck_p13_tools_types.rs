use reml_api_ids::StdApiId;
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn nine_tools_types_enforce_generic_arity() {
    for source in [
        "fn bad(value: DslExportSignature) -> int { 0 }",
        "fn bad(value: DslExportSignature<int, string>) -> int { 0 }",
        "fn bad(value: ContextBridge<int>) -> int { 0 }",
        "fn bad(value: DslStageBounds<int>) -> int { 0 }",
        "fn bad(value: OutputFormat<int>) -> int { 0 }",
        "fn bad(value: LspDiagnostic<int>) -> int { 0 }",
        "fn bad(value: LspDiagnosticSeverity<int>) -> int { 0 }",
        "fn bad(value: LspPosition<int>) -> int { 0 }",
        "fn bad(value: LspRange<int>) -> int { 0 }",
        "fn bad(value: LspServer<int>) -> int { 0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn dsl_export_signature_and_stage_bounds_are_user_constructible_read_only_records() {
    let report = check(
        r#"
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set

fn bounds() -> DslStageBounds {
  DslStageBounds { minimum: None, maximum: None, current: None }
}

fn signature() -> DslExportSignature<Json> {
  DslExportSignature {
    name: "tool",
    category: Some("syntax"),
    allows_effects: Set.from_list(List.singleton("config")),
    requires_capabilities: List.empty(),
    stage_bounds: Some(bounds()),
    extra: Map.empty_map(),
  }
}

fn name(value: DslExportSignature<Json>) -> string { value.name }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(value: DslStageBounds) !{write} { value.current =  None }",
        "fn bad(value: DslExportSignature<Json>) !{write} { value.name =  \"x\" }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn dsl_export_signature_requires_six_canonical_fields() {
    for source in [
        "fn bad() -> DslStageBounds { DslStageBounds { minimum: None, maximum: None } }",
        "fn bad() -> DslExportSignature<Json> { DslExportSignature { name: \"x\" } }",
        "fn bad() -> DslStageBounds { DslStageBounds { minimum: None, maximum: None, current: None, wire_version: None } }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn context_bridge_inherit_is_the_only_public_constructor() {
    let id = StdApiId::from_canonical_path("std.tools.ContextBridge::inherit");
    let report = check(
        r#"
use std.tools as Tools
use std.tools.ContextBridge.{inherit as make_bridge}

fn qualified(keys: List<string>) -> ContextBridge { Tools.ContextBridge.inherit(keys) }
fn imported(keys: List<string>) -> ContextBridge { make_bridge(keys) }
fn as_value(keys: List<string>) -> ContextBridge {
  let make = Tools.ContextBridge.inherit
  make(keys)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for name in ["qualified", "imported", "as_value"] {
        let function = report
            .mir
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        assert!(
            function
                .exprs
                .iter()
                .any(|expr| expr.std_api_id == Some(id)),
            "{name}"
        );
    }

    let legacy =
        check("fn bridge(keys: List<string>) -> ContextBridge { ContextBridge.inherit(keys) }");
    assert_eq!(codes(&legacy), ["api.deprecated_alias"]);
    assert!(legacy.violations[0]
        .message
        .contains("`std.tools.ContextBridge.inherit`"));
    assert!(legacy
        .mir
        .functions
        .iter()
        .flat_map(|function| &function.exprs)
        .any(|expr| expr.std_api_id == Some(id)));

    for source in [
        "fn bad() -> ContextBridge { {} }",
        "fn bad() -> ContextBridge { std.tools.ContextBridge.custom(0) }",
        "use std.tools as tools\nfn bad(tools: int, keys: List<string>) -> ContextBridge { tools.ContextBridge.inherit(keys) }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn output_format_dot_names_cover_all_three_variants() {
    let report = check(
        r#"
fn inspect(value: OutputFormat) -> int {
  match value with
  | OutputFormat.Json -> 0
  | OutputFormat.Markdown -> 1
  | OutputFormat.Human -> 2
}
fn json() -> OutputFormat { OutputFormat.Json }
fn markdown() -> OutputFormat { OutputFormat.Markdown }
fn human() -> OutputFormat { OutputFormat.Human }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let incomplete =
        check("fn bad(value: OutputFormat) -> int { match value with | OutputFormat.Json -> 0 }");
    assert!(
        codes(&incomplete).contains(&"pattern.exhaustiveness.missing"),
        "{:?}",
        incomplete.violations
    );
    for source in [
        "fn bad() -> OutputFormat { OutputFormat.Yaml }",
        "fn bad() -> OutputFormat { Markdown }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn lsp_types_require_provider_construction_and_severity_has_four_variants() {
    let report = check(
        r#"
use std.tools.lsp as Lsp
use std.collections.list as List
fn publish() -> string {
  let range = Lsp.range(0, 0, 0, 1)
  let values = [
    Lsp.DiagnosticSeverity.Error,
    Lsp.DiagnosticSeverity.Warning,
    Lsp.DiagnosticSeverity.Information,
    Lsp.DiagnosticSeverity.Hint,
  ]
  let _ = values
  let diagnostic = Lsp.diagnostic(range, Lsp.DiagnosticSeverity.Error, "message")
  Lsp.encode_publish("file:///tool.reml", List.singleton(diagnostic))
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for variant in ["Error", "Warning", "Information", "Hint"] {
        let id =
            StdApiId::from_canonical_path(&format!("std.tools.lsp.DiagnosticSeverity::{variant}"));
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{variant}"
        );
    }

    for source in [
        "fn bad() -> LspServer { {} }",
        "fn bad() -> LspPosition { {} }",
        "fn bad() -> LspRange { {} }",
        "fn bad() -> LspDiagnostic { {} }",
        "fn bad() -> LspDiagnosticSeverity { {} }",
        "use std.tools.lsp as Lsp\nfn bad() -> LspDiagnosticSeverity { Lsp.DiagnosticSeverity.Debug }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}
