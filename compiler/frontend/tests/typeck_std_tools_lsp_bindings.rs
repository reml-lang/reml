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
