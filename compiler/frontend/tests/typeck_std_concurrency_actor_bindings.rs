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
fn std_concurrency_actor_spawn_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.concurrency.actor as Actor
use std.concurrency.task as Task
use std.time.duration as Duration

fn init_state() -> int {
  0
}

fn on_message(_message: int, _state: int, _ctx: ActorContext) -> Future<()> {
  Task.future.map(
    Task.sleep_async(Duration.from_millis(1)),
    _ => ()
  )
}

fn spawn_lane() {
  let system: ActorSystem = Actor.in_memory_system()
  let _: Result<ActorRef<int>, AsyncError> =
    Actor.spawn_actor(system, init_state, on_message)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Actor.spawn binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn racpeh_channel_and_callback_ask_fixtures_typecheck() {
    for path in [
        "../../docs/books/programming/examples/V10/runnable/actor_channel_lifecycle.reml",
        "../../docs/books/programming/examples/V10/runnable/actor_callbacks_ask.reml",
    ] {
        let source = std::fs::read_to_string(path).expect("G5 fixture should exist");
        let report = typecheck_source(&source);
        assert!(
            report.violations.is_empty(),
            "{path} で違反が出ないこと: {:?}",
            report
                .violations
                .iter()
                .map(|v| format!("{}:{}", v.code, v.message))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn actor_core_types_keep_nominal_identity_between_producers_and_consumers() {
    let report = typecheck_source(
        r#"
use std.concurrency.actor as Actor
use std.concurrency.task as Task
use std.time.duration as Duration

fn init_state() -> int { 0 }

fn on_message(_message: int, _state: int, _ctx: ActorContext) -> Future<()> {
  Task.future.map(
    Task.sleep_async(Duration.from_millis(1)),
    _ => ()
  )
}

fn main() {
  let system: ActorSystem = Actor.in_memory_system()
  let spawned: Result<ActorRef<int>, AsyncError> =
    Actor.spawn_actor(system, init_state, on_message)
  let _ = spawned
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "ActorSystem/ActorContext/ActorRef<T>のnominal接続で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn actor_core_types_reject_record_literal_construction() {
    for source in [
        r#"fn wrong() -> ActorSystem { {} }"#,
        r#"fn wrong() -> ActorContext { {} }"#,
        r#"fn wrong() -> ActorRef<int> { {} }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "opaque actor型をrecord literalで構築できないこと: {source}"
        );
    }
}

#[test]
fn actor_refs_with_distinct_message_types_are_not_interchangeable() {
    let report = typecheck_source(
        r#"
use std.concurrency.actor as Actor

fn wrong(target: ActorRef<string>) {
  let _: Future<Result<(), AsyncError>> = Actor.tell(target, 1)
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "ActorRef<Str>をInt mailboxとして利用できないこと"
    );
}

#[test]
fn channel_metrics_distinguish_label_records_from_opaque_handles() {
    let positive = typecheck_source(
        r#"
fn label(value: string) -> ChannelId { value }

fn options() -> ChannelMetricOptions {
  {
    collect_dropped_messages: true,
    collect_producer_latency: false,
    collect_consumer_latency: true,
    collect_throughput: true,
  }
}

fn observe(sample: ChannelMetricsSample) -> Measurement<int> {
  sample.dropped_messages
}
"#,
    );
    assert!(
        positive.violations.is_empty(),
        "ChannelId aliasとmetrics record shapeが接続されること: {:?}",
        positive.violations
    );

    for source in [
        r#"fn wrong() -> ChannelMetricOptions { { collect_producer_latency: true, collect_consumer_latency: true, collect_throughput: true } }"#,
        r#"fn wrong() -> ChannelMetricOptions { { collect_dropped_messages: true, collect_producer_latency: 1, collect_consumer_latency: true, collect_throughput: true } }"#,
        r#"fn wrong() -> ChannelMetricsHandle { {} }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "metrics型の欠落field・型違い・opaque偽造を拒否すること: {source}"
        );
    }
}

#[test]
fn channel_endpoints_are_opaque_and_preserve_payload_types() {
    for source in [
        r#"fn wrong() -> DslSender<int> { { id: "sender" } }"#,
        r#"fn wrong() -> DslReceiver<int> { { id: "receiver" } }"#,
        r#"
use std.concurrency.actor as Actor
fn wrong(sender: DslSender<string>) {
  let _: Future<Result<(), AsyncError>> = Actor.send(sender, 1)
}
"#,
        r#"
use std.concurrency.actor as Actor
fn wrong(receiver: DslReceiver<string>) {
  let _: Future<Result<int, AsyncError>> = Actor.receive(receiver)
}
"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "endpoint偽造とpayload型混同を拒否すること: {source}"
        );
    }
}
