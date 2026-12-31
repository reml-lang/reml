use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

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
fn std_diagnostics_builder_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.errors.diagnostic as Diag

fn build() -> Diagnostic {
  let base = Diag.builder("config mismatch")
  let coded = Diag.with_code(base, "config.compat.mismatch")
  let hinted = Diag.add_hint(coded, Diag.hint_text("check manifest compatibility"))
  Diag.finish(hinted)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std diagnostics canonical binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_diagnostic_from_error_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.errors.diagnostic as Diag

fn parse_diagnostic() {
  let _: Diagnostic = Diag.from_error("stream failed")
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Diag.from_error の型検査が通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
