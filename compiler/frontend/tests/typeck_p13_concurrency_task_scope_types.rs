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
fn scheduling_policy_preserves_the_scheduler_handle_payload() {
    let report = check(
        r#"
fn auto() -> SchedulingPolicy { SchedulingPolicy.Auto }
fn policy_explicit(scheduler: SchedulerHandle) -> SchedulingPolicy { SchedulingPolicy.Explicit(scheduler) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> SchedulingPolicy { SchedulingPolicy.Explicit }",
        "fn bad() -> SchedulingPolicy { SchedulingPolicy.Explicit(0) }",
        "fn bad() -> SchedulingPolicy { 0 }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn task_scope_options_is_a_read_only_input_record_with_three_fields() {
    let report = check(
        r#"
fn options(timeout: Option<Duration>, cancel: bool, origin: Option<string>) -> TaskScopeOptions {
  { join_timeout: timeout, cancel_on_timeout: cancel, origin: origin }
}
fn timeout(value: TaskScopeOptions) -> Option<Duration> { value.join_timeout }
fn cancel(value: TaskScopeOptions) -> bool { value.cancel_on_timeout }
fn origin(value: TaskScopeOptions) -> Option<string> { value.origin }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let missing = check(
        "fn bad(cancel: bool, origin: Option<string>) -> TaskScopeOptions { { cancel_on_timeout: cancel, origin: origin } }",
    );
    assert!(
        codes(&missing).contains(&"type.mismatch"),
        "{:?}",
        missing.violations
    );

    let mutation =
        check("fn bad(value: TaskScopeOptions) !{write} { value.cancel_on_timeout =  true }");
    assert!(
        codes(&mutation).contains(&"language.record.immutable_assignment"),
        "{:?}",
        mutation.violations
    );
}

#[test]
fn task_scope_options_preserves_its_named_type_through_bindings() {
    let report = check(
        r#"
use std.concurrency.task as Task

fn body(scope: TaskScope) -> Result<int, AsyncError> { Ok(1) }
fn run(options: TaskScopeOptions) -> Result<int, AsyncError> {
  Task.with_task_scope_options(options, body)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn task_scope_opaque_types_reject_raw_value_construction() {
    for ty in [
        "RestartStrategy",
        "SchedulerHandle",
        "StreamBatch<Int>",
        "Task<Int>",
        "TaskScope",
    ] {
        let source = format!("fn bad() -> {ty} {{ 0 }}");
        assert!(
            codes(&check(&source)).contains(&"type.mismatch"),
            "{source}"
        );
    }
}

#[test]
fn stream_batch_and_task_require_one_type_argument() {
    let report = check(
        r#"
fn batch(value: StreamBatch<int>) -> StreamBatch<int> { value }
fn task(value: Task<int>) -> Task<int> { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(value: StreamBatch) -> StreamBatch { value }",
        "fn bad(value: StreamBatch<int, string>) -> StreamBatch<int, string> { value }",
        "fn bad(value: Task) -> Task { value }",
        "fn bad(value: Task<int, string>) -> Task<int, string> { value }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}
