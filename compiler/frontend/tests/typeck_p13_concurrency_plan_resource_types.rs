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
fn execution_plan_and_digest_are_read_only_input_records_with_four_fields() {
    let report = check(
        r#"
fn plan(strategy: ExecutionStrategy, backpressure: BackpressurePolicy, error: ErrorPropagationPolicy, scheduling: SchedulingPolicy) -> ExecutionPlan {
  { strategy: strategy, backpressure: backpressure, error: error, scheduling: scheduling }
}
fn digest(value: ExecutionPlan) -> ExecutionPlanDigest { value }
fn strategy(value: ExecutionPlanDigest) -> ExecutionStrategy { value.strategy }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let bad = check(
        r#"fn bad(strategy: ExecutionStrategy, backpressure: BackpressurePolicy, error: ErrorPropagationPolicy, scheduling: SchedulingPolicy) -> ExecutionPlan { { strategy: strategy, backpressure: backpressure, error_policy: error, scheduling: scheduling } }"#,
    );
    assert!(
        codes(&bad).contains(&"type.mismatch"),
        "{:?}",
        bad.violations
    );
}

#[test]
fn parallel_execution_strategy_preserves_its_record_payload() {
    let report = check(
        r#"
fn serial() -> ExecutionStrategy { ExecutionStrategy.Serial }
fn parallel(limit: Option<Int>) -> ExecutionStrategy { ExecutionStrategy.Parallel({ max_concurrency: limit, }) }
fn streaming() -> ExecutionStrategy { ExecutionStrategy.Streaming }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> ExecutionStrategy { ExecutionStrategy.Parallel }",
        "fn bad(limit: Option<Int>) -> ExecutionStrategy { ExecutionStrategy.Parallel(limit) }",
        "fn bad() -> ExecutionStrategy { ExecutionStrategy.Serial({ max_concurrency: None }) }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn resource_limit_error_preserves_five_variants_and_their_record_payloads() {
    let report = check(
        r#"
fn zero() -> ResourceLimitError { ResourceLimitError.ZeroOrNegative }
fn range(min: Float, max: Float) -> ResourceLimitError { ResourceLimitError.PercentageOutOfRange({ min: min, max: max }) }
fn missing() -> ResourceLimitError { ResourceLimitError.MissingBaseline }
fn memory(requested: UInt64, available: UInt64) -> ResourceLimitError { ResourceLimitError.ExceedsPhysicalMemory({ requested: requested, available: available }) }
fn scheduling(requested: UInt16, available: UInt16) -> ResourceLimitError { ResourceLimitError.SchedulingOverflow({ requested: requested, available: available }) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> ResourceLimitError { ResourceLimitError.PercentageOutOfRange }",
        "fn bad(min: Float, max: Float) -> ResourceLimitError { ResourceLimitError.PercentageOutOfRange(min, max) }",
        "fn bad(requested: Float, available: Float) -> ResourceLimitError { ResourceLimitError.SchedulingOverflow({ requested: requested, available: available }) }",
        "fn bad() -> ResourceLimitError { \"resource\" }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn resource_limit_set_is_a_read_only_input_record_with_three_fields() {
    let report = check(
        r#"
fn limits(memory: Option<MemoryLimit>, cpu: Option<CpuQuota>, annotations: Map<Str, Json>) -> ResourceLimitSet {
  { memory: memory, cpu: cpu, annotations: annotations }
}
fn memory(value: ResourceLimitSet) -> Option<MemoryLimit> { value.memory }
fn cpu(value: ResourceLimitSet) -> Option<CpuQuota> { value.cpu }
fn annotations(value: ResourceLimitSet) -> Map<Str, Json> { value.annotations }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let bad = check("fn bad(value: ResourceLimitSet) !{mut} { value.memory =  None }");
    assert!(
        codes(&bad).contains(&"language.record.immutable_assignment"),
        "{:?}",
        bad.violations
    );
}

#[test]
fn resolved_memory_limit_exposes_fields_but_rejects_raw_literals() {
    let report = check(
        r#"
fn declaration(value: MemoryLimitResolved) -> MemoryLimit { value.declaration }
fn hard(value: MemoryLimitResolved) -> Int { value.hard_bytes }
fn soft(value: MemoryLimitResolved) -> Option<Int> { value.soft_bytes }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let raw = check(
        "fn bad(declaration: MemoryLimit) -> MemoryLimitResolved { { declaration: declaration, hard_bytes: 1, soft_bytes: None } }",
    );
    assert!(
        codes(&raw).contains(&"type.mismatch"),
        "{:?}",
        raw.violations
    );
}

#[test]
fn future_and_memory_limit_preserve_opaque_type_identity() {
    let report = check(
        r#"
fn future(value: Future<Int>) -> Future<Int> { value }
fn memory(value: MemoryLimit) -> MemoryLimit { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> Future<Int> { 0 }",
        "fn bad() -> MemoryLimit { 128 }",
    ] {
        assert!(codes(&check(source)).contains(&"type.mismatch"), "{source}");
    }
}
