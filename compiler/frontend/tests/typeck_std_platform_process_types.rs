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
fn canonical_platform_process_signatures_share_nominal_types() {
    let report = typecheck_source(
        r#"
fn spawn_handle() -> Result<ProcessHandle, ProcessError> {
  std.platform.posix.process.spawn_handle("/usr/bin/true", std.collections.list.empty())
}

fn preserve_pid(pid: ProcessId) -> ProcessId { pid }
fn preserve_status(status: ExitStatus) -> ExitStatus { status }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "process型が正準署名へ接続されること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn platform_process_types_reject_integer_and_record_literals() {
    for source in [
        r#"fn wrong(value: int) -> ProcessId { value }"#,
        r#"fn wrong(value: int) -> ExitStatus { value }"#,
        r#"fn wrong(pid: ProcessId) -> ExitStatus { pid }"#,
        r#"fn wrong() -> ProcessHandle { {} }"#,
        r#"fn wrong(pid: ProcessId) -> ProcessHandle { { pid: pid, started_at: None } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "opaque process型の暗黙変換・literal偽造を拒否すること: {source}"
        );
    }
}

#[test]
fn platform_process_options_can_be_constructed_and_errors_expose_public_fields() {
    let report = typecheck_source(
        r#"
fn command(program: Path, args: List<string>, cwd: Option<Path>, env: Option<Map<string, string>>, stdio: Option<StdioOptions>) -> Command {
  { program: program, args: args, cwd: cwd, env: env, stdio: stdio }
}

fn options(stdin: Option<Path>, stdout: Option<Path>, stderr: Option<Path>, detach: bool) -> SpawnOptions {
  { stdin: stdin, stdout: stdout, stderr: stderr, detach: detach }
}

fn error_kind(error: ProcessError) -> ProcessErrorKind { error.kind }
fn error_message(error: ProcessError) -> string { error.message }
fn unsupported() -> ProcessErrorKind { ProcessErrorKind.Unsupported }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "process設定recordとerror観測が型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn platform_process_options_reject_invalid_records_and_errors_reject_forgery() {
    for source in [
        r#"fn wrong(program: Path) -> Command { { program: program, args: std.collections.list.empty(), cwd: None } }"#,
        r#"fn wrong(program: Path) -> Command { { program: program, args: std.collections.list.singleton(1), cwd: None, env: None, stdio: None } }"#,
        r#"fn wrong() -> SpawnOptions { { stdin: None, stdout: None, stderr: None, detach: false, verbose: true } }"#,
        r#"fn wrong() -> SpawnOptions { { stdin: None, stdout: None, stderr: None, detach: 1 } }"#,
        r#"fn wrong() -> ProcessError { { kind: ProcessErrorKind.Unsupported, message: "x", context: None } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "record shape違反またはProcessError偽造を拒否すること: {source}"
        );
    }
}
