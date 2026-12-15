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
fn eight_resource_and_stream_apis_accept_complete_signatures() {
    let violations = typecheck(
        r#"
use std.concurrency.resource.memory_limit as MemoryLimitApi
use std.concurrency.resource.resource_limit_set as ResourceLimitSetApi
use std.concurrency.stream as Stream
use std.concurrency.stream.stream_batch as StreamBatchApi
use std.concurrency.stream.StreamBatch as LegacyStreamBatchApi

fn resource_signatures() {
  let _: fn(Int) -> Result<MemoryLimit, ResourceLimitError> = MemoryLimitApi.mebibytes
  let _: fn(Float) -> Result<MemoryLimit, ResourceLimitError> = MemoryLimitApi.relative
  let _: fn(MemoryLimit, Option<Int>) -> Result<MemoryLimitResolved, ResourceLimitError> = MemoryLimitApi.resolve
  let _: fn(Option<MemoryLimit>, Option<CpuQuota>) -> ResourceLimitSet = ResourceLimitSetApi.new
}

fn stream_signatures() {
  let _: fn([Int]) -> AsyncStream<Int> = Stream.from_iter
  let _: fn(AsyncStream<Int>, Int, Int) -> Result<StreamBatch<Int>, AsyncError> = Stream.request
  let _: fn(AsyncStream<Int>) -> Result<(), AsyncError> = Stream.close
  let _: fn(StreamBatch<Int>) -> Bool = StreamBatchApi.completed
  let _: fn(StreamBatch<Int>) -> Bool = LegacyStreamBatchApi.completed
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn memory_limit_resolve_requires_a_target_limit_and_baseline() {
    let violations = typecheck(
        r#"
fn wrong() -> Result<MemoryLimitResolved, ResourceLimitError> {
  std.concurrency.resource.memory_limit.resolve(None)
}
"#,
    );
    assert!(!violations.is_empty());
}

#[test]
fn mebibytes_keeps_its_fallible_type() {
    let violations = typecheck(
        r#"
fn wrong() -> MemoryLimit {
  std.concurrency.resource.memory_limit.mebibytes(2)
}
"#,
    );
    assert!(!violations.is_empty());
}
