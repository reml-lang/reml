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
fn eight_try_channel_and_stream_bindings_typecheck() {
    let violations = typecheck(
        r#"
use std.concurrency.channel as Channel
use std.concurrency.stream as Stream

fn try_ops(sender: Sender<Int>, receiver: Receiver<Int>) -> Result<(), TrySendError<Int>> {
  let _: Result<Option<Int>, TryReceiveError> = Channel.try_receive(receiver)
  Channel.try_send(sender, 7)
}

fn pipeline(
  receiver: Receiver<Int>,
  predicate: fn(Int) -> Bool,
  mapper: fn(Int) -> Str,
  ordering: StreamOrdering,
  cancellation: Cancellation,
) -> Result<List<Str>, StreamError> {
  let source: AsyncStream<Int> = Stream.from_receiver(receiver)
  let filtered: AsyncStream<Int> = Stream.filter(source, predicate)
  let mapped: AsyncStream<Str> = Stream.map(filtered, mapper)
  let buffered: AsyncStream<Str> = Stream.buffer(mapped, 8, ordering)
  Stream.collect(buffered, 32, cancellation)
}

fn stop(stream: AsyncStream<Int>, reason: CancelReason) -> () {
  Stream.cancel(stream, reason)
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn stream_buffer_rejects_a_boolean_capacity() {
    let violations = typecheck(
        r#"
use std.concurrency.stream as Stream

fn wrong(stream: AsyncStream<Int>) -> AsyncStream<Int> {
  Stream.buffer(stream, true, StreamOrdering.Preserve)
}
"#,
    );
    assert!(!violations.is_empty());
}
