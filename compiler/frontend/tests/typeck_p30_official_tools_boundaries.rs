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

#[test]
fn official_parse_tooling_does_not_resolve_as_a_compiler_builtin() {
    let report = check(
        r#"
fn relocated() -> int {
  let _ = official.parse.tooling.diagnostics(0)
  0
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "official package artifactなしにofficial.parse.toolingをbuiltin解決してはならない"
    );
}

#[test]
fn std_tools_preserves_lsp_diagnostic_compatibility() {
    let report = check(
        r#"
use std.tools.lsp as Lsp

fn retained() -> LspDiagnostic {
  Lsp.diagnostic(
    Lsp.range(0, 0, 0, 1),
    Lsp.DiagnosticSeverity.Warning,
    "demo",
  )
}
"#,
    );

    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
