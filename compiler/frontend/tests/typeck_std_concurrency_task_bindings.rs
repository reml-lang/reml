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
fn task_handle_moves_and_only_join_or_result_can_recover_the_value() {
    let report = typecheck_source(
        r#"
use std.collections.list as List
use std.concurrency.task as Task

fn check_once(task: Task<int>) -> int {
  Task.cancel(task, None)
  join task
}

fn reject_alias(task: Task<int>) -> int {
  let moved = task
  let _ = Task.result(moved)
  join task
}

fn reject_join_twice(task: Task<int>) -> Result<int, AsyncError> {
  let _ = join task
  Task.result(task)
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
    scope => {
      let _: Task<int> = Task.task_scope.spawn(scope, () => {
        Task.sleep(Duration.from_millis(1))
        1
      })
      let _: Result<(), AsyncError> = Task.task_scope.join_all(scope)
      let _: () = Task.task_scope.cancel(scope)
      Ok(())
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
fn works_are_functions_and_results_are_plain_values() {
    let report = typecheck_source(
        r#"
use std.concurrency.task as Task
use std.time.duration as Duration

fn load(path: string) -> Result<int, string> { Ok(1) }

fn values(scope: TaskScope, empty: List<() -> int>) {
  let _: () = Task.sleep(Duration.from_millis(1))
  let _: Result<int, AsyncError> = Task.timeout(Duration.from_millis(1), () => 42)
  let _: Option<int> = Task.race([() => 1, () => 2])
  let _: Option<int> = Task.race(empty)
  let _: Result<int, List<string>> = Task.first_ok([() => load("a"), () => load("b")])
  let task: Task<int> = scope.spawn(() => 42)
  let _: Result<int, AsyncError> = Task.result(task)
  scope.cancel()
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for call in [
        "Task.timeout(Duration.from_millis(1), 42)",
        "Task.timeout(() => 42, Duration.from_millis(1))",
        "Task.race([1, 2])",
        "Task.first_ok([() => 1])",
        "Task.result(42)",
        "scope.spawn(42)",
    ] {
        let report = typecheck_source(&format!(
            "use std.concurrency.task as Task\nuse std.time.duration as Duration\n\
             fn wrong(scope: TaskScope) {{ let _ = {call} }}"
        ));
        assert!(
            report.violations.iter().any(|v| v.code == "type.mismatch"),
            "{call}: {:?}",
            report.violations
        );
    }
}

#[test]
fn removed_task_functions_and_types_do_not_resolve() {
    for name in [
        "sleep_async",
        "spawn",
        "join_task",
        "future.map",
        "select",
        "select_cancel_remaining",
        "with_task_scope",
        "task_scope.cancel_all",
    ] {
        let report = typecheck_source(&format!(
            "use std.concurrency.task as Task\nfn wrong() {{ let _ = Task.{name}(1) }}"
        ));
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.code == "language.scope.unresolved_ident"),
            "{name}: {:?}",
            report.violations
        );
    }
    let report = typecheck_source("fn wrong(value: Future<int>) { let _ = value }");
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code == "type.unresolved_ident"),
        "{:?}",
        report.violations
    );
}

#[test]
fn task_names_require_canonical_paths() {
    let canonical = r#"
use std.concurrency.task as Task
use std.time.duration as Duration

fn operations(scope: TaskScope) {
  let _: Result<RestartStrategy, AsyncError> = Task.restart_strategy.permanent(3, Duration.from_millis(10))
  let _: Task<int> = Task.task_scope.spawn(scope, () => 42)
  let _: Result<(), AsyncError> = Task.task_scope.join_all(scope)
  let _: () = Task.task_scope.cancel(scope)
}
"#;
    let report = typecheck_source(canonical);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let legacy = canonical
        .replace("Task.restart_strategy.", "Task.RestartStrategy.")
        .replace("Task.task_scope.", "Task.TaskScope.");
    let report = typecheck_source(&legacy);
    for removed in [
        "RestartStrategy.permanent",
        "TaskScope.spawn",
        "TaskScope.join_all",
        "TaskScope.cancel",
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
