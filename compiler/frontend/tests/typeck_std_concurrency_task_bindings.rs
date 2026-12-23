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
fn task_handle_moves_and_only_join_or_terminal_race_can_recover_results() {
    let report = typecheck_source(
        r#"
use std.collections.list as List
use std.concurrency.task as Task

fn check_once(task: Task<int>) -> Result<int, AsyncError> {
  Task.cancel(task, None)
  join task
}

fn reject_alias(task: Task<int>) -> Result<int, AsyncError> {
  let moved = task
  let _ = Task.join_task(moved)
  join task
}

fn reject_join_twice(task: Task<int>) -> Result<int, AsyncError> {
  let _ = join task
  Task.join_task(task)
}

fn inspect(tasks: List<Task<Slot<int>>>, token: Cancellation) -> Result<int, AsyncError> =
  Task.race_index(tasks, token)

fn reject_retaining_result(tasks: List<Task<Slot<int>>>) -> Result<Option<Slot<int>>, AsyncError> =
  Task.try_race(tasks)
"#,
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "ownership.unique.use_after_move")
            .count(),
        2,
        "{:?}",
        report.violations
    );
    assert_eq!(report.violations.len(), 3, "{:?}", report.violations);
    assert!(report.violations.iter().any(|violation| {
        violation.code == "typeclass.obligation.missing" && violation.message.contains("Immutable")
    }));
}

#[test]
fn fifteen_canonical_async_error_kinds_typecheck() {
    let report = typecheck_source(
        r#"
fn all_async_error_kinds() {
  let _: AsyncErrorKind = AsyncErrorKind.TaskFailure
  let _: AsyncErrorKind = AsyncErrorKind.Cancelled
  let _: AsyncErrorKind = AsyncErrorKind.Timeout
  let _: AsyncErrorKind = AsyncErrorKind.RuntimeUnavailable
  let _: AsyncErrorKind = AsyncErrorKind.InvalidConfiguration
  let _: AsyncErrorKind = AsyncErrorKind.CodecFailure
  let _: AsyncErrorKind = AsyncErrorKind.Backpressure
  let _: AsyncErrorKind = AsyncErrorKind.ChannelEmpty
  let _: AsyncErrorKind = AsyncErrorKind.ChannelClosed
  let _: AsyncErrorKind = AsyncErrorKind.InvalidChannelState
  let _: AsyncErrorKind = AsyncErrorKind.ActorStopped
  let _: AsyncErrorKind = AsyncErrorKind.InvalidTaskState
  let _: AsyncErrorKind = AsyncErrorKind.InvalidStreamState
  let _: AsyncErrorKind = AsyncErrorKind.ResourceLimitExceeded
  let _: AsyncErrorKind = AsyncErrorKind.CleanupIncomplete
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "AsyncErrorKindの正準集合が登録されること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_concurrency_task_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.concurrency.task as Task
use std.time.duration as Duration

fn spawn_flow() -> Result<(), AsyncError> {
  Task.with_task_scope_options(
    {
      join_timeout: Some(Duration.seconds(5)),
      cancel_on_timeout: true,
      origin: Some("typeck.std.concurrency.task"),
    },
    |scope| {
      let future: Future<int> =
        Task.future.map(
          Task.sleep_async(Duration.from_millis(1)),
          |_| 1
        )
      let _: Task<int> = Task.task_scope.spawn(scope, future)
      let _: Result<(), AsyncError> = Task.task_scope.join_all(scope)
      Task.task_scope.cancel_all(scope, None)
    }
  )
}

"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.concurrency.task binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn spawn_and_join_keep_the_single_future_argument_contract() {
    let report = typecheck_source(
        r#"
use std.concurrency.task as Task
use std.time.duration as Duration

fn spawn_join_flow() -> Result<int, AsyncError> {
  let future: Future<int> =
    Task.future.map(Task.sleep_async(Duration.from_millis(1)), |_| 42)
  let task: Task<int> = Task.spawn(future)
  Task.join_task(task)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "spawn/join binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );

    let old_signature = typecheck_source(
        r#"
use std.concurrency.task as Task

fn old_spawn_flow() {
  let _: Task<int> = Task.spawn(42)
}
"#,
    );
    assert!(
        old_signature
            .violations
            .iter()
            .any(|violation| violation.code == "type.arity_mismatch"
                || violation.code == "type.mismatch"),
        "旧spawn(T, SchedulerHandle)を受理しないこと: {:?}",
        old_signature
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_concurrency_task_practical_basic_sleep_is_typechecked() {
    let source =
        std::fs::read_to_string("../../tests/examples/practical/std_concurrency/task/basic_sleep.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.concurrency.task basic_sleep representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_concurrency_task_practical_timeout_is_typechecked() {
    let source =
        std::fs::read_to_string("../../tests/examples/practical/std_concurrency/task/timeout_basic.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.concurrency.task timeout representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn task_names_require_canonical_paths() {
    let canonical = r#"
use std.concurrency.task as Task
use std.time.duration as Duration

fn operations(scope: TaskScope, future: Future<int>) {
  let _: Future<string> = Task.future.map(future, |value| "ok")
  let _: Result<RestartStrategy, AsyncError> = Task.restart_strategy.permanent(3, Duration.from_millis(10))
  let _: Task<int> = Task.task_scope.spawn(scope, future)
  let _: Result<(), AsyncError> = Task.task_scope.join_all(scope)
  let _: Result<(), AsyncError> = Task.task_scope.cancel_all(scope, None)
}
"#;
    let report = typecheck_source(canonical);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let legacy = canonical
        .replace("Task.future.", "Task.Future.")
        .replace("Task.restart_strategy.", "Task.RestartStrategy.")
        .replace("Task.task_scope.", "Task.TaskScope.");
    let report = typecheck_source(&legacy);
    for removed in [
        "Future.map",
        "RestartStrategy.permanent",
        "TaskScope.spawn",
        "TaskScope.join_all",
        "TaskScope.cancel_all",
    ] {
        assert!(
            report.violations.iter().any(|violation| {
                violation.code == "language.scope.unresolved_ident"
                    && violation.message.contains(removed)
            }),
            "{removed}: {:?}",
            report.violations
        );
    }
}
