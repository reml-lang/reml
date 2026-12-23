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
fn std_tools_syntax_minimal_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse
use std.tools.syntax as Syntax
use std.tools.lsp as Lsp

fn main() -> string {
  let parser: Parser<int> = Parse.ok(1)
  let model = Syntax.collect_with_source(parser, "let x = 1", Parse.run_config.default())
  let _ = Syntax.standard_capabilities(model)
  let _ = Syntax.apply_standard_capabilities(model, Lsp.server)
  "syntax:ok"
}

"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.tools.syntax minimal binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn public_syntax_dtos_keep_nominal_identity_across_signatures() {
    let report = typecheck_source(
        r#"
use std.parse as Parse
use std.tools.syntax as Syntax

fn main() -> int {
  let parser: Parser<int> = Parse.ok(1)
  let model: DeriveModel = Syntax.collect_with_source(parser, "let x = 1", Parse.run_config.default())
  let capabilities: LspCapabilities = Syntax.standard_capabilities(model)
  let _ = capabilities
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "DeriveModel/LspCapabilitiesの公開nominal型で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn public_syntax_dtos_cannot_be_constructed_from_record_literals() {
    let model_report = typecheck_source(
        r#"
fn wrong() -> DeriveModel {
  { source = "forged" }
}
"#,
    );
    let capabilities_report = typecheck_source(
        r#"
fn wrong() -> LspCapabilities {
  { completion = true }
}
"#,
    );

    assert!(
        !model_report.violations.is_empty(),
        "opaque DeriveModelをrecord literalで構築できないこと"
    );
    assert!(
        !capabilities_report.violations.is_empty(),
        "opaque LspCapabilitiesをrecord literalで構築できないこと"
    );
}

#[test]
fn std_tools_syntax_practical_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_tools_syntax/auto_derive_basic.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.syntax practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_syntax_runtime_smoke_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/runtime_smoke/std-canonical-tools-syntax-smoke.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.syntax runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_tools_syntax_apply_runtime_smoke_sample_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-tools-syntax-apply-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.tools.syntax apply runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
