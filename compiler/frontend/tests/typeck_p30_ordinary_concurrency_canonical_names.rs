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
fn concurrency_accepts_the_canonical_names_from_the_spec() {
    let report = check(
        r#"
use std.concurrency.task as Task

fn join_canonical<T>(task: Task<T>) -> Result<T, AsyncError> {
  Task.join_task(task)
}

fn scope_canonical<T>(body: fn(TaskScope) -> Result<T, AsyncError>) -> Result<T, AsyncError> {
  Task.with_task_scope(body)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn unlisted_short_scope_members_are_not_registered() {
    let report = check(
        r#"
use std.concurrency.task as Task

fn invalid_scope<T>(body: fn(TaskScope) -> Result<T, AsyncError>) -> Result<T, AsyncError> {
  Task.scope(body)
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn join_remains_reserved_syntax() {
    let result = ParserDriver::parse(
        r#"
use std.concurrency.task as Task

fn invalid_join<T>(task: Task<T>) -> Result<T, AsyncError> {
  Task.join(task)
}
"#,
    );
    if result.diagnostics.is_empty() {
        let report =
            TypecheckDriver::infer_module(result.value.as_ref(), &TypecheckConfig::default());
        assert!(!report.violations.is_empty());
    }
}
