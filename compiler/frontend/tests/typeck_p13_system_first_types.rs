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
fn qualified_record_literals_check_the_selected_type() {
    let report = check(
        r#"
use std.collections.map as Map
use std.observability.log as Log
use std.observability.log.{LogEvent as Event}

fn fully_qualified() -> Event {
  std.observability.log.LogEvent { level: LogLevel.Info, message: "a", fields: Map.empty_map(), diagnostic: None }
}
fn module_alias() -> Log.LogEvent {
  Log.LogEvent { level: LogLevel.Info, message: "a", fields: Map.empty_map(), diagnostic: None }
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let wrong_namespace = check(
        r#"
type alias Envelope = { value: int }
fn bad() { Unknown.Envelope { value: 42 } }
"#,
    );
    assert!(
        codes(&wrong_namespace).contains(&"type.unresolved_ident"),
        "{:?}",
        wrong_namespace.violations
    );

    let wrong_fields = check(
        "use std.collections.map as Map\nfn bad() { std.observability.log.LogEvent { level: 42, message: \"a\", fields: Map.empty_map(), diagnostic: None } }",
    );
    assert!(
        codes(&wrong_fields).contains(&"type.mismatch"),
        "{:?}",
        wrong_fields.violations
    );

    let nominal =
        check("struct Point { value: int }\nfn make() -> int { Point { value: 42 }.value }");
    assert!(nominal.violations.is_empty(), "{:?}", nominal.violations);
}

#[test]
fn qualified_selection_before_a_control_body_is_an_expression() {
    let report = check(
        r#"
type alias Gate = { Enabled: bool }
fn choose() -> int {
  let gate = Gate { Enabled: false }
  let skip = ()
  while gate.Enabled { skip }
  let answer = 42
  if gate.Enabled { 1 } else { answer }
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
