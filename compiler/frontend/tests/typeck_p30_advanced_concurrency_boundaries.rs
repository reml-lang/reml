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
fn concurrency_accepts_canonical_qualified_names() {
    let report = check(
        r#"
use std.concurrency.task as Task

fn retained(
  future: Future<int>,
  strategy: RestartStrategy,
  scheduler: SchedulerHandle,
  scope: TaskScope,
  scoped_future: Future<int>
) {
  let _: Result<Task<int>, AsyncError> = Task.spawn_supervised(future, strategy, scheduler)
  let _: Task<int> = Task.task_scope.spawn(scope, scoped_future)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn advanced_concurrency_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow(future: Future<int>, strategy: RestartStrategy, scheduler: SchedulerHandle) {
  let _ = spawn_supervised(future, strategy, scheduler)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
