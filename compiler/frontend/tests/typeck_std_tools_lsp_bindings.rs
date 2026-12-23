use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn std_tools_lsp_minimal_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.tools.lsp as Lsp
use std.collections.list as List

fn main() -> string {
  let diag = Lsp.diagnostic(
    range: Lsp.range(0, 0, 0, 1),
    severity: Lsp.DiagnosticSeverity.Warning,
    message: "demo"
  )
  Lsp.encode_publish("file:///demo.reml", List.singleton(diag))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.tools.lsp minimal binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_lsp_versioned_related_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.tools.lsp as Lsp
use std.collections.list as List

fn main() -> string {
  let start_character = Lsp.utf16_character("a😀é日本", 1)
  let end_character = Lsp.utf16_character("a😀é日本", 14)
  let diag = Lsp.diagnostic_related(
    Lsp.range(0, start_character, 0, end_character),
    Lsp.DiagnosticSeverity.Hint,
    "use site",
    "file:///definition.reml",
    Lsp.range(2, 0, 2, 4),
    "defined here",
  )
  Lsp.encode_publish_versioned("file:///use.reml", 7, List.singleton(diag))
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "versioned/related LSP binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
#[test]
fn std_tools_lsp_practical_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_tools_lsp/basic_diagnostics_ok.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.lsp practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_lsp_runtime_smoke_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/runtime_smoke/std-canonical-tools-lsp-smoke.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.lsp runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
