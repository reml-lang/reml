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
use base.intrinsics.atomic as AtomicApi
use std.concurrency.channel as Channel

fn atomic_load(value: Atomic<int>) -> int {
  AtomicApi.load(value, MemoryOrder.Acquire)
}

fn atomic_exchange(value: Atomic<int>, current: int, next: int) -> int {
  AtomicApi.compare_exchange(value, current, next, MemoryOrder.AcqRel, MemoryOrder.Acquire)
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

fn atomic_codes(body: &str) -> Vec<String> {
    typecheck(&format!(
        "use base.intrinsics.atomic as Atomic\nuse base.intrinsics.atomic.MemoryOrder\n{body}\n"
    ))
}

#[test]
fn shared_atomics_do_not_need_unsafe() {
    for body in [
        "fn probe() -> Atomic<bool> = Atomic.new(true)",
        "fn probe(a: Atomic<u8>) -> () = Atomic.store(a, 3, MemoryOrder.Release)",
        "fn probe(a: Atomic<i64>) -> i64 = Atomic.exchange(a, 3, MemoryOrder.AcqRel)",
        "fn probe(a: Atomic<i64>) -> i64 = Atomic.fetch_sub(a, 3, MemoryOrder.Relaxed)",
        "fn probe<T: AtomicValue>(a: Atomic<T>, v: T) -> T = Atomic.compare_exchange(a, v, v, MemoryOrder.SeqCst, MemoryOrder.Relaxed)",
        "fn probe<T: AtomicInteger>(v: T) -> T = Atomic.fetch_add(Atomic.new(v), v, MemoryOrder.SeqCst)",
        "fn keep<T: Shareable>(v: T) -> T = v\nfn probe(a: Atomic<int>) -> Atomic<int> = keep(a)",
    ] {
        let violations = atomic_codes(body);
        assert!(violations.is_empty(), "{body}: {violations:?}");
    }
}

#[test]
fn shared_atomics_reject_other_values_and_orders() {
    let unsupported = "type.atomic.value_unsupported";
    let literal = "type.atomic.memory_order_literal_required";
    let invalid = "type.atomic.memory_order_invalid";
    let direct = "type.atomic.operation_requires_direct_call";
    for (body, code) in [
        ("fn probe() -> Atomic<string> = Atomic.new(\"x\")", unsupported),
        ("fn probe() -> Atomic<float> = Atomic.new(1.5)", unsupported),
        ("fn probe<T>(v: T) -> Atomic<T> = Atomic.new(v)", unsupported),
        ("fn probe(a: Atomic<bool>) -> bool = Atomic.fetch_add(a, true, MemoryOrder.SeqCst)", unsupported),
        ("fn probe<T: AtomicValue>(a: Atomic<T>, v: T) -> T = Atomic.fetch_sub(a, v, MemoryOrder.SeqCst)", unsupported),
        ("fn probe(a: Atomic<int>, order: MemoryOrder) -> int = Atomic.load(a, order)", literal),
        ("fn probe(a: Atomic<int>) -> int = Atomic.load(a, MemoryOrder.Release)", invalid),
        ("fn probe(a: Atomic<int>) -> () = Atomic.store(a, 1, MemoryOrder.Acquire)", invalid),
        ("fn probe(a: Atomic<int>) -> int = Atomic.compare_exchange(a, 1, 2, MemoryOrder.SeqCst, MemoryOrder.AcqRel)", invalid),
        ("fn probe() -> (int) -> Atomic<int> = Atomic.new", direct),
        ("fn probe() -> (Atomic<int>, MemoryOrder) -> int = Atomic.load", direct),
        ("fn probe(a: Atomic<int>) -> () = Atomic.store(a, \"x\", MemoryOrder.SeqCst)", "type.mismatch"),
    ] {
        let violations = atomic_codes(body);
        assert!(violations.iter().any(|violation| violation.starts_with(code)), "{body}: {violations:?}");
    }
}
