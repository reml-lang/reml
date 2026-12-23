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
fn eight_atomic_and_channel_bindings_typecheck() {
    let violations = typecheck(
        r#"
use std.concurrency.atomic as AtomicApi
use std.concurrency.channel as Channel

fn atomic_load(value: Atomic<int>, order: MemoryOrder) -> int {
  AtomicApi.load(value, order)
}

fn atomic_exchange(value: Atomic<int>, current: int, next: int, order: MemoryOrder) -> Result<int, int> {
  AtomicApi.compare_exchange(value, current, next, order, order)
}

fn make_channel() -> (Sender<int>, Receiver<int>) {
  Channel.bounded(2)
}

fn channel_ops(sender: Sender<int>, receiver: Receiver<int>, cancellation: Cancellation) -> Result<(), SendError<int>> {
  let _: int = Channel.capacity(sender)
  let _: bool = Channel.is_closed(receiver)
  let _: Result<Option<int>, ReceiveError> = Channel.receive(receiver, cancellation)
  Channel.send(sender, 7, cancellation)
}

fn channel_close(sender: Sender<int>) -> () {
  Channel.close(sender)
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn channel_rejects_mismatched_endpoint_types() {
    let violations = typecheck(
        r#"
use std.concurrency.channel as Channel

fn wrong(receiver: Receiver<int>) -> int {
  Channel.capacity(receiver)
}
"#,
    );
    assert!(!violations.is_empty());
}
