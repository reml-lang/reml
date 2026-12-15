use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn typecheck(source: &str) -> Vec<String> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
        .violations
        .into_iter()
        .map(|violation| format!("{}:{}", violation.code, violation.message))
        .collect()
}

#[test]
fn yield_now_takes_no_arguments_and_returns_unit() {
    let violations = typecheck(
        r#"
use std.concurrency.task as Task

fn yield_once() -> () {
  Task.yield_now()
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn yield_now_rejects_extra_arguments() {
    let violations = typecheck(
        r#"
use std.concurrency.task as Task

fn wrong() -> () {
  Task.yield_now(1)
}
"#,
    );
    assert!(!violations.is_empty());
}
