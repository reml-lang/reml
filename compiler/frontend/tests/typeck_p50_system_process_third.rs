use reml_api_ids::StdApiId;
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

#[test]
fn eight_process_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn args(command: Command, values: Iter<string>) -> Command { std.system.process.args(command, values) }
fn command_builder(program: Path) -> Command { std.system.process.command(program) }
fn cwd(command: Command, path: Path) -> Command { std.system.process.cwd(command, path) }
fn env(command: Command, key: string, value: string) -> Command { std.system.process.env(command, key, value) }
fn output(command: Command, options: OutputOptions) -> Result<ProcessOutput, ProcessError> { std.system.process.output(command, options) }
fn spawn_process(command: Command) -> Result<Child, ProcessError> { std.system.process.spawn(command) }
fn stdio(command: Command, options: StdioOptions) -> Command { std.system.process.stdio(command, options) }
fn terminate(child: Child, grace: Duration) -> Result<ExitStatus, ProcessError> { std.system.process.terminate(child, grace) }
fn output_options(limit: uint, timeout: Option<Duration>) -> OutputOptions { { max_stdout_bytes: limit, max_stderr_bytes: limit, timeout: timeout } }
fn stdio_options(path: Option<Path>) -> StdioOptions { { stdin: path, stdout: None, stderr: None } }
fn output_status(value: ProcessOutput) -> ExitStatus { value.status }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.system.process.args",
        "std.system.process.command",
        "std.system.process.cwd",
        "std.system.process.env",
        "std.system.process.output",
        "std.system.process.spawn",
        "std.system.process.stdio",
        "std.system.process.terminate",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}"
        );
    }
}

#[test]
fn third_process_batch_rejects_incomplete_draft_forms_and_invalid_types() {
    for source in [
        r#"fn bad(program: string) -> Command { std.system.process.command(program) }"#,
        r#"fn bad(command: Command) -> Result<ProcessOutput, ProcessError> { std.system.process.output(command) }"#,
        r#"fn bad(command: Command) -> Command { std.system.process.env(command, "KEY", 1) }"#,
        r#"fn bad(child: Child, grace: Duration) -> ExitStatus { std.system.process.terminate(child, grace) }"#,
        r#"fn bad() -> OutputOptions { { max_stdout_bytes: 1, max_stderr_bytes: 1 } }"#,
        r#"fn bad() -> StdioOptions { { stdin: None, stdout: None, stderr: 1 } }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
