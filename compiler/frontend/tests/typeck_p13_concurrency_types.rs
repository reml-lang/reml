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
fn operation_generated_records_allow_field_reads() {
    let report = check(
        r#"
fn error_kind(value: AsyncError) -> AsyncErrorKind { value.kind }
fn error_message(value: AsyncError) -> string { value.message }
fn error_span(value: AsyncError) -> Option<Span> { value.span }
fn error_cause(value: AsyncError) -> List<AsyncErrorLink> { value.cause }
fn error_metadata(value: AsyncError) -> Map<string, Json> { value.metadata }
fn link_origin(value: AsyncErrorLink) -> AsyncErrorOrigin { value.origin }
fn normalized_declaration(value: CpuQuotaNormalized) -> CpuQuota { value.declaration }
fn normalized_slots(value: CpuQuotaNormalized) -> int { value.scheduler_slots }
fn normalized_share(value: CpuQuotaNormalized) -> float { value.share }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn operation_generated_records_reject_raw_literals() {
    for source in [
        r#"fn bad(kind: AsyncErrorKind, span: Option<Span>, cause: List<AsyncErrorLink>, metadata: Map<string, Json>) -> AsyncError { { kind: kind, message: "x", span: span, cause: cause, metadata: metadata } }"#,
        r#"fn bad(kind: AsyncErrorKind, origin: AsyncErrorOrigin, span: Option<Span>, metadata: Map<string, Json>) -> AsyncErrorLink { { kind: kind, message: "x", origin: origin, span: span, metadata: metadata } }"#,
        r#"fn bad(declaration: CpuQuota) -> CpuQuotaNormalized { { declaration: declaration, scheduler_slots: 1, share: 1.0 } }"#,
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn concurrency_record_fields_are_readonly() {
    for source in [
        "fn bad(value: AsyncError) !{write} { value.message =  \"x\" }",
        "fn bad(value: AsyncErrorLink) !{write} { value.message =  \"x\" }",
        "fn bad(value: CpuQuotaNormalized) !{write} { value.scheduler_slots =  1 }",
        "fn bad(value: RetryPolicy) !{write} { value.max_attempts =  1 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn retry_policy_allows_readonly_input_construction_and_field_reads() {
    let report = check(
        r#"
fn retryable(error: AsyncError) -> bool { true }
fn policy(max_attempts: u32, backoff: BackoffStrategy) -> RetryPolicy {
  { max_attempts: max_attempts, backoff: backoff, should_retry: retryable }
}
fn attempts(value: RetryPolicy) -> u32 { value.max_attempts }
fn backoff(value: RetryPolicy) -> BackoffStrategy { value.backoff }
fn predicate(value: RetryPolicy) -> fn(AsyncError) -> bool { value.should_retry }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn async_error_origin_accepts_canonical_payloads() {
    let report = check(
        r#"
fn task() -> AsyncErrorOrigin { AsyncErrorOrigin.Task }
fn channel() -> AsyncErrorOrigin { AsyncErrorOrigin.Channel }
fn actor_origin() -> AsyncErrorOrigin { AsyncErrorOrigin.Actor }
fn scheduler() -> AsyncErrorOrigin { AsyncErrorOrigin.Scheduler }
fn timer() -> AsyncErrorOrigin { AsyncErrorOrigin.Timer }
fn capability() -> AsyncErrorOrigin { AsyncErrorOrigin.Capability("clock") }
fn ffi() -> AsyncErrorOrigin { AsyncErrorOrigin.Ffi }
fn config() -> AsyncErrorOrigin { AsyncErrorOrigin.Config }
fn external() -> AsyncErrorOrigin { AsyncErrorOrigin.External("host") }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> AsyncErrorOrigin { AsyncErrorOrigin.Capability }",
        "fn bad() -> AsyncErrorOrigin { AsyncErrorOrigin.Task(\"x\") }",
        "fn bad() -> AsyncErrorOrigin { 0 }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn backoff_strategy_distinguishes_tuple_record_and_callback_payloads() {
    let report = check(
        r#"
fn linear(delay: Duration) -> BackoffStrategy { BackoffStrategy.Linear(delay) }
fn exponential(base: Duration, max: Duration) -> BackoffStrategy { BackoffStrategy.Exponential({ base: base, max: max }) }
fn custom(next: fn(u32) -> Duration) -> BackoffStrategy { BackoffStrategy.Custom(next) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(delay: Duration) -> BackoffStrategy { BackoffStrategy.Linear }",
        "fn bad(base: Duration, max: Duration) -> BackoffStrategy { BackoffStrategy.Exponential(base, max) }",
        "fn bad(delay: Duration) -> BackoffStrategy { BackoffStrategy.Custom(delay) }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn error_propagation_policy_preserves_constructor_payloads() {
    let report = check(
        r#"
fn fail_fast() -> ErrorPropagationPolicy { ErrorPropagationPolicy.FailFast }
fn isolate(timeout: Option<Duration>) -> ErrorPropagationPolicy { ErrorPropagationPolicy.Isolate(timeout) }
fn retry(policy: RetryPolicy) -> ErrorPropagationPolicy { ErrorPropagationPolicy.Retry(policy) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> ErrorPropagationPolicy { ErrorPropagationPolicy.Isolate }",
        "fn bad() -> ErrorPropagationPolicy { ErrorPropagationPolicy.Retry }",
        "fn bad(timeout: Option<Duration>) -> ErrorPropagationPolicy { ErrorPropagationPolicy.FailFast(timeout) }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn closed_sum_types_reject_integer_construction() {
    for ty in [
        "AsyncErrorKind",
        "AsyncErrorOrigin",
        "BackoffStrategy",
        "BackpressurePolicy",
        "ErrorPropagationPolicy",
    ] {
        let source = format!("fn bad() -> {ty} {{ 0 }}");
        assert!(!check(&source).violations.is_empty(), "{source}");
    }
}

#[test]
fn opaque_types_reject_construction_from_raw_values() {
    for ty in ["AdaptiveStrategy", "AsyncStream<Int>", "CpuQuota"] {
        let source = format!("fn bad() -> {ty} {{ 0 }}");
        assert!(
            codes(&check(&source)).contains(&"type.mismatch"),
            "{source}"
        );
    }
}
