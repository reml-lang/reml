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
fn eight_stream_and_task_apis_accept_complete_signatures_and_aliases() {
    let violations = typecheck(
        r#"
use std.concurrency.stream as Stream
use std.concurrency.stream.stream_batch as Batch
use std.concurrency.stream.StreamBatch as LegacyBatch
use std.concurrency.task.future as FutureApi
use std.concurrency.task.Future as LegacyFutureApi
use std.concurrency.task as TaskApi

fn stream_signatures() {
  let _: fn(StreamBatch<int>) -> int = Batch.dropped
  let _: fn(StreamBatch<int>) -> List<int> = Batch.items
  let _: fn(StreamBatch<int>) -> int = Batch.max_buffered
  let _: fn(StreamBatch<int>) -> int = Batch.pending
  let _: fn(StreamBatch<int>) -> List<int> = LegacyBatch.items
  let _: fn(AsyncStream<int>, ExecutionPlan) -> AsyncStream<int> = Stream.with_plan
  let _: fn(AsyncStream<int>, ResourceLimitSet) -> AsyncStream<int> = Stream.with_resource_limits
}

fn task_signatures() {
  let _: fn(Future<int>, fn(int) -> string) -> Future<string> = FutureApi.map
  let _: fn(Future<int>, fn(int) -> string) -> Future<string> = LegacyFutureApi.map
  let _: fn(Task<int>) -> Result<int, AsyncError> = TaskApi.join_task
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn join_task_rejects_a_future_argument() {
    let violations = typecheck(
        r#"
fn wrong(future: Future<int>) -> Result<int, AsyncError> {
  std.concurrency.task.join_task(future)
}
"#,
    );
    assert!(!violations.is_empty());
}
