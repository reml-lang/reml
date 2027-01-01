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
fn process_operations_share_one_child_type() {
    let report = typecheck_source(
        r#"
fn start(command: Command) -> Result<Child, ProcessError> {
  std.os.process.spawn(std.os.process.detach(command))
}

fn start_piped(command: Command) -> Result<Child, ProcessError> { std.os.process.spawn_piped(command) }
fn stop(child: Child, signal: Signal) -> Result<(), ProcessError> { std.os.process.kill(child, signal) }
fn status(child: Child) -> Result<ExitStatus, ProcessError> { std.os.process.wait(child, None) }
fn output(child: Child) -> Result<ProcessOutput, ProcessError> { std.os.process.wait_output(child, None) }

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
fn process_types_reject_integer_and_record_literals() {
    for source in [
        r#"fn wrong(value: int) -> ProcessId { value }"#,
        r#"fn wrong(value: int) -> ExitStatus { value }"#,
        r#"fn wrong(pid: ProcessId) -> ExitStatus { pid }"#,
        r#"fn wrong() -> Child { {} }"#,
        r#"fn wrong(pid: ProcessId) -> Child { { pid: pid, started_at: None } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "opaque process型の暗黙変換・literal偽造を拒否すること: {source}"
        );
    }
}

#[test]
fn process_options_can_be_constructed_and_errors_expose_public_fields() {
    let report = typecheck_source(
        r#"
fn command(program: Path, args: List<string>, cwd: Option<Path>, env: Option<Map<string, string>>, stdio: Option<StdioOptions>, detach: bool) -> Command {
  { program: program, args: args, cwd: cwd, env: env, stdio: stdio, detach: detach }
}

fn options(stdin: Option<Path>, stdout: Option<Path>, stderr: Option<Path>) -> StdioOptions {
  { stdin: stdin, stdout: stdout, stderr: stderr }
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
fn process_options_reject_invalid_records_and_errors_reject_forgery() {
    for source in [
        r#"fn wrong(program: Path) -> Command { { program: program, args: base.builtin.list.empty(), cwd: None } }"#,
        r#"fn wrong(program: Path) -> Command { { program: program, args: base.builtin.list.singleton(1), cwd: None, env: None, stdio: None, detach: false } }"#,
        r#"fn wrong() -> StdioOptions { { stdin: None, stdout: None, stderr: None, verbose: true } }"#,
        r#"fn wrong() -> StdioOptions { { stdin: None, stdout: None, stderr: 1 } }"#,
        r#"fn wrong() -> ProcessError { { kind: ProcessErrorKind.Unsupported, message: "x", context: None } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "record shape違反またはProcessError偽造を拒否すること: {source}"
        );
    }
}
