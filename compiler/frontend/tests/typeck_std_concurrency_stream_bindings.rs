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
fn std_concurrency_stream_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.concurrency.resource

fn build() -> AsyncStream<int> {
  let xs = [0, 1, 2]
  let stream = std.concurrency.stream.from_iter(xs)
  let plan: ExecutionPlan = {
    strategy: ExecutionStrategy.Serial,
    backpressure: BackpressurePolicy.DropOldest,
    error: ErrorPropagationPolicy.FailFast,
    scheduling: SchedulingPolicy.Auto,
  }
  let limits: ResourceLimitSet =
    std.concurrency.resource.resource_limit_set.new(
      match std.concurrency.resource.memory_limit.mebibytes(128) with
      | Ok(limit) -> Some(limit)
      | Err(_) -> None,
      match std.concurrency.resource.cpu_quota.cores(1) with
      | Ok(quota) -> Some(quota)
      | Err(_) -> None
    )
  let planned = std.concurrency.stream.with_plan(stream, plan)
  std.concurrency.stream.with_resource_limits(planned, limits)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.concurrency.stream binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_concurrency_stream_practical_basic_ok_is_typechecked() {
    let source =
        std::fs::read_to_string("../../tests/examples/practical/std_concurrency/stream/basic_ok.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.concurrency.stream practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_concurrency_stream_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-concurrency-stream-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.concurrency.stream runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn racpeh_stream_request_and_batch_accessors_typecheck() {
    let source = std::fs::read_to_string(
        "../../docs/books/programming/examples/V10/runnable/stream_backpressure.reml",
    )
    .expect("G4 stream fixture should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "G4 stream fixture で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );

    let invalid = typecheck_source(
        r#"
use std.concurrency.stream as Stream

fn main() -> int {
  let stream = Stream.from_iter([1, 2])
  let _ = Stream.request(stream, "one", 2)
  0
}
"#,
    );
    assert!(
        invalid
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "demandの型違反を拒否すること"
    );
}

#[test]
fn canonical_and_legacy_stream_batch_names_share_a_type() {
    let report = typecheck_source(
        r#"
use std.concurrency.stream as Stream

fn compare_batch_names(batch: StreamBatch<int>) -> bool {
  let _: List<int> = Stream.stream_batch.items(batch)
  let _: int = Stream.stream_batch.dropped(batch)
  let _: int = Stream.stream_batch.pending(batch)
  let _: int = Stream.stream_batch.max_buffered(batch)
  let canonical: bool = Stream.stream_batch.completed(batch)

  let _: List<int> = Stream.StreamBatch.items(batch)
  let _: int = Stream.StreamBatch.dropped(batch)
  let _: int = Stream.StreamBatch.pending(batch)
  let _: int = Stream.StreamBatch.max_buffered(batch)
  let legacy: bool = Stream.StreamBatch.completed(batch)
  canonical == legacy
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "StreamBatchの正準名と互換名が同じ型で解決されること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}
