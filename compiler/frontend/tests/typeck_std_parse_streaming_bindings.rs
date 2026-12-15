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
fn std_parse_streaming_minimal_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn use_streaming(parser: Parser<Int>, feeder: Feeder, cont: Continuation<Int>, cfg: StreamingConfig) -> Int {
  let _: StreamOutcome<Int> = Parse.stream.run_stream(parser, feeder, cfg)
  let _: StreamOutcome<Int> = Parse.stream.resume(cont, "more")
  let _: DemandHint = Parse.stream.DemandHint()
  let _: StreamOutcome<Int> = Parse.stream.StreamOutcome(0)
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Parse.stream binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_streaming_missing_constructors_are_rejected() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn main() -> Int {
  let _: Feeder = Parse.stream.Feeder(["42"])
  let _: StreamingConfig = Parse.stream.StreamingConfig(8)
  0
}
"#,
    );

    let unresolved = report
        .violations
        .iter()
        .filter(|violation| violation.code == "language.scope.unresolved_ident")
        .map(|violation| violation.message.as_str())
        .collect::<Vec<_>>();
    assert_eq!(unresolved.len(), 2, "missing constructorを二件とも拒否する");
    assert!(unresolved
        .iter()
        .any(|message| message.contains("std.parse.stream.Feeder")));
    assert!(unresolved
        .iter()
        .any(|message| message.contains("std.parse.stream.StreamingConfig")));
}
