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
            .map(|diagnostic| &diagnostic.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("ASTを取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn io_error_exposes_public_fields_with_exact_types() {
    let report = typecheck_source(
        r#"
fn kind(error: IoError) -> IoErrorKind { error.kind }
fn message(error: IoError) -> string { error.message }
fn path(error: IoError) -> Option<Path> { error.path }
fn operation(error: IoError) -> Option<string> { error.operation }
fn capability(error: IoError) -> Option<CapabilityId> { error.capability }
fn read_exact_eof(error: IoError) -> Option<{partial: bytes, requested: int}> {
  error.read_exact_eof
}
"#,
    );
    assert!(
        report.violations.is_empty() && report.can_publish_mir(),
        "IoErrorの公開fieldを型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn io_error_cannot_be_constructed_from_a_record_literal() {
    let report = typecheck_source(
        r#"
fn invalid() -> IoError {
  { kind: IoErrorKind.Closed, message: "closed", path: None, operation: None, capability: None,
    read_exact_eof: None }
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "操作が生成するIoErrorのレコードリテラル構築を拒否すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
    assert!(!report.can_publish_mir());
}

#[test]
fn io_error_kind_registers_fourteen_constructors_as_a_closed_sum() {
    let report = typecheck_source(
        r#"
fn not_found() -> IoErrorKind { IoErrorKind.NotFound }
fn permission_denied() -> IoErrorKind { IoErrorKind.PermissionDenied }
fn connection_refused() -> IoErrorKind { IoErrorKind.ConnectionRefused }
fn invalid_input() -> IoErrorKind { IoErrorKind.InvalidInput }
fn timed_out() -> IoErrorKind { IoErrorKind.TimedOut }
fn write_zero() -> IoErrorKind { IoErrorKind.WriteZero }
fn interrupted() -> IoErrorKind { IoErrorKind.Interrupted }
fn unexpected_eof() -> IoErrorKind { IoErrorKind.UnexpectedEof }
fn out_of_memory() -> IoErrorKind { IoErrorKind.OutOfMemory }
fn limit_exceeded() -> IoErrorKind { IoErrorKind.LimitExceeded }
fn security_violation() -> IoErrorKind { IoErrorKind.SecurityViolation }
fn unsupported_platform() -> IoErrorKind { IoErrorKind.UnsupportedPlatform }
fn closed() -> IoErrorKind { IoErrorKind.Closed }
fn broken_pipe() -> IoErrorKind { IoErrorKind.BrokenPipe }
"#,
    );
    assert!(
        report.violations.is_empty() && report.can_publish_mir(),
        "IoErrorKindの14 constructorを型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn io_error_keeps_the_context_field_private() {
    let report = typecheck_source(r#"fn invalid(error: IoError) -> string { error.context }"#);
    assert!(
        !report.violations.is_empty(),
        "runtime内部IoContextを公開fieldとして漏らさないこと"
    );
}
