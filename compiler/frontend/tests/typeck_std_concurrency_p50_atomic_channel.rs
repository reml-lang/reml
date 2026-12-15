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

fn atomic_load(value: Atomic<Int>, order: MemoryOrder) -> Int {
  AtomicApi.load(value, order)
}

fn atomic_exchange(value: Atomic<Int>, current: Int, next: Int, order: MemoryOrder) -> Result<Int, Int> {
  AtomicApi.compare_exchange(value, current, next, order, order)
}

fn make_channel() -> (Sender<Int>, Receiver<Int>) {
  Channel.bounded(2)
}

fn channel_ops(sender: Sender<Int>, receiver: Receiver<Int>, cancellation: Cancellation) -> Result<(), SendError<Int>> {
  let _: Int = Channel.capacity(sender)
  let _: Bool = Channel.is_closed(receiver)
  let _: Result<Option<Int>, ReceiveError> = Channel.receive(receiver, cancellation)
  Channel.send(sender, 7, cancellation)
}

fn channel_close(sender: Sender<Int>) -> () {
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

fn wrong(receiver: Receiver<Int>) -> Int {
  Channel.capacity(receiver)
}
"#,
    );
    assert!(!violations.is_empty());
}
