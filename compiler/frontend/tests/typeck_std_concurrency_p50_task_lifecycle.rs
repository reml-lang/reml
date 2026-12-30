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
fn task_lifecycle_apis_accept_canonical_signatures() {
    let violations = typecheck(
        r#"
use std.concurrency.task as TaskApi
use std.time.duration as Duration

fn signatures(
  scope: TaskScope,
  strategy: RestartStrategy,
  scheduler: SchedulerHandle
) {
  let _: Result<RestartStrategy, AsyncError> = TaskApi.restart_strategy.permanent(3, Duration.from_millis(50))
  let _: () = TaskApi.sleep(Duration.from_millis(1))
  let _: Result<Task<int>, AsyncError> = TaskApi.spawn_supervised(() => 1, strategy, scheduler)
  let _: Task<()> = TaskApi.task_scope.spawn(scope, () => TaskApi.sleep(Duration.from_millis(1)))
  let _: Result<(), AsyncError> = TaskApi.task_scope.join_all(scope)
  let _: () = TaskApi.task_scope.cancel(scope)
  let _: Result<int, AsyncError> = TaskApi.timeout(Duration.from_millis(5), () => { TaskApi.sleep(Duration.from_millis(1)); 1 })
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
