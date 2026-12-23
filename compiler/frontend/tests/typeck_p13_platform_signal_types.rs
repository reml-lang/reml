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
fn signal_and_int_have_the_same_type_identity() {
    let report = check(
        r#"
fn to_signal(value: int) -> Signal { value }
fn to_int(value: Signal) -> int { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn signal_types_are_nongeneric() {
    for name in [
        "Signal",
        "SignalInfo",
        "SignalDetail",
        "SignalError",
        "SignalErrorKind",
    ] {
        let source = format!("fn bad(value: {name}<int>) -> int {{ 0 }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn signal_info_and_detail_allow_public_construction_and_read_only_field_access() {
    let report = check(
        r#"
fn make_info(signal: Signal, sender: Option<ProcessId>) -> SignalInfo {
  { signal: signal, sender: sender }
}
fn info_signal(value: SignalInfo) -> Signal { value.signal }
fn info_sender(value: SignalInfo) -> Option<ProcessId> { value.sender }
fn make_detail(info: SignalInfo, timestamp: Option<Timestamp>, payload: Option<Json>, source_pid: Option<ProcessId>, raw_code: Option<int>) -> SignalDetail {
  { info: info, timestamp: timestamp, payload: payload, source_pid: source_pid, raw_code: raw_code }
}
fn detail_payload(value: SignalDetail) -> Option<Json> { value.payload }
fn detail_raw_code(value: SignalDetail) -> Option<int> { value.raw_code }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(value: SignalInfo) !{write} { value.sender =  value.sender }",
        "fn bad(value: SignalDetail) !{write} { value.payload =  value.payload }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn signal_error_exposes_fields_but_rejects_structural_literals() {
    let projection = check(
        r#"
fn error_kind(value: SignalError) -> SignalErrorKind { value.kind }
fn error_message(value: SignalError) -> string { value.message }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    let raw = check(
        "fn bad(message: string) -> SignalError { { kind: SignalErrorKind.Unsupported, message: message } }",
    );
    assert!(
        codes(&raw).contains(&"type.mismatch"),
        "{:?}",
        raw.violations
    );
}

#[test]
fn signal_error_kind_exposes_only_five_canonical_constructors() {
    let report = check(
        r#"
fn c0() -> SignalErrorKind { SignalErrorKind.Unsupported }
fn c1() -> SignalErrorKind { SignalErrorKind.PermissionDenied }
fn c2() -> SignalErrorKind { SignalErrorKind.TimedOut }
fn c3() -> SignalErrorKind { SignalErrorKind.InvalidSignal }
fn c4() -> SignalErrorKind { SignalErrorKind.RuntimeFailure }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let unknown = check("fn bad() -> SignalErrorKind { SignalErrorKind.Interrupted }");
    assert!(
        codes(&unknown).contains(&"language.scope.unresolved_ident"),
        "{:?}",
        unknown.violations
    );
}
