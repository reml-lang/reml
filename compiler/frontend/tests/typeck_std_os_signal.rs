//! `std.os.signal` の型検査。成果物の解決なしで使え、購読を使い回せることを確かめる。
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn assert_rejected(source: &str, expected: &str) {
    let report = check(source);
    assert!(
        report.violations.iter().any(|v| v.code == expected),
        "{expected}: {:?}",
        report.violations
    );
}

#[test]
fn every_operation_checks_without_a_resolved_artifact() {
    let report = check(
        r#"use std.os.signal as Signals
fn open(signals: Set<Signal>) -> Result<SignalSubscription, SignalError> !{signal} { Signals.subscribe(signals) }
fn stopping() -> Result<SignalSubscription, SignalError> !{signal} { Signals.termination() }
fn closing(subscription: SignalSubscription) -> Cancellation { Signals.cancellation(subscription) }
fn receive_twice(subscription: SignalSubscription, cancellation: Cancellation) -> Result<Signal, SignalError> !{signal, io.async} {
  let _ = try Signals.receive(subscription, cancellation)
  Signals.receive(subscription, cancellation)
}
fn finish(subscription: SignalSubscription, signal: Signal) -> Result<(), SignalError> !{signal} {
  let second = subscription
  let _ = try Signals.restore(subscription, signal)
  Signals.close(second)
}
fn deliver(pid: ProcessId, signal: Signal) -> Result<(), SignalError> !{signal, process} {
  let _ = try Signals.raise(signal)
  Signals.send(pid, signal)
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn receiving_needs_the_async_effect_and_a_cancellation() {
    let import = "use std.os.signal as Signals\n";
    assert_rejected(
        &format!("{import}fn bad(value: SignalSubscription, live: Cancellation) -> Result<Signal, SignalError> !{{signal}} {{ Signals.receive(value, live) }}\n"),
        "effects.contract.mismatch",
    );
    for body in [
        "fn bad(value: SignalSubscription) -> Result<Signal, SignalError> { Signals.receive(value) }",
        "fn bad(value: int) -> Result<(), SignalError> { Signals.close(value) }",
        "fn bad(value: int) -> Result<SignalSubscription, SignalError> { Signals.subscribe(value) }",
    ] {
        assert!(!check(&format!("{import}{body}\n")).is_success(), "{body}");
    }
}
