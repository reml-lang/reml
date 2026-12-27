use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn typecheck(source: &str) -> Vec<String> {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.expect("module");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
        .violations
        .into_iter()
        .map(|violation| format!("{}:{}", violation.code, violation.message))
        .collect()
}

#[test]
fn eight_task_lifecycle_apis_accept_canonical_signatures() {
    let violations = typecheck(
        r#"
use std.concurrency.task as TaskApi
use std.time.duration as Duration

fn signatures(
  future: Future<int>,
  second: Future<int>,
  scope: TaskScope,
  strategy: RestartStrategy,
  scheduler: SchedulerHandle
) {
  let _: Result<RestartStrategy, AsyncError> = TaskApi.restart_strategy.permanent(3, Duration.from_millis(50))
  let _: Future<()> = TaskApi.sleep_async(Duration.from_millis(1))
  let _: Task<int> = TaskApi.spawn(future)
  let _: Result<Task<int>, AsyncError> = TaskApi.spawn_supervised(second, strategy, scheduler)
  let _: Task<()> = TaskApi.task_scope.spawn(scope, TaskApi.sleep_async(Duration.from_millis(1)))
  let _: Result<(), AsyncError> = TaskApi.task_scope.join_all(scope)
  let _: Result<(), AsyncError> = TaskApi.task_scope.cancel_all(scope, None)
  let _: Future<Result<int, AsyncError>> = TaskApi.timeout(TaskApi.future.map(TaskApi.sleep_async(Duration.from_millis(1)), _ => 1), Duration.from_millis(5))
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn legacy_supervised_and_direct_permanent_values_are_rejected() {
    let violations = typecheck(
        r#"
use std.concurrency.task as TaskApi
use std.time.duration as Duration

fn wrong(strategy: RestartStrategy, scheduler: SchedulerHandle) {
  let _: RestartStrategy = TaskApi.restart_strategy.permanent(3, Duration.from_millis(50))
  let _: Result<Task<int>, string> = TaskApi.spawn_supervised(42, strategy, scheduler)
}
"#,
    );
    assert!(!violations.is_empty());
}
