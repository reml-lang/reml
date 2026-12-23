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
fn five_process_apis_accept_complete_signatures_and_three_types() {
    let report = check(
        r#"
fn try_wait_process(child: Child) -> Result<Option<ExitStatus>, ProcessError> { std.system.process.try_wait(child) }
fn wait_process(child: Child, deadline: Option<Deadline>) -> Result<ExitStatus, ProcessError> { std.system.process.wait(child, deadline) }
fn is_terminal(stream: StandardStream) -> bool { std.system.terminal.is_terminal(stream) }
fn read_secret(prompt: string) -> Result<SecretText, TerminalError> { std.system.terminal.read_secret(prompt) }
fn terminal_size(stream: StandardStream) -> Result<TerminalSize, TerminalError> { std.system.terminal.size(stream) }
fn stdin_stream() -> StandardStream { StandardStream.Stdin }
fn terminal_error(operation: string, message: string, code: Option<int>) -> TerminalError { { operation: operation, message: message, os_code: code } }
fn rows(size: TerminalSize) -> uint { size.rows }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.system.process.try_wait",
        "std.system.process.wait",
        "std.system.terminal.is_terminal",
        "std.system.terminal.read_secret",
        "std.system.terminal.size",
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
fn fourth_process_batch_rejects_draft_defaults_and_invalid_types() {
    for source in [
        r#"fn bad(child: Child) -> Result<ExitStatus, ProcessError> { std.system.process.wait(child) }"#,
        r#"fn bad(child: Child) -> Result<Option<ExitStatus>, ProcessError> { std.system.process.try_wait(1) }"#,
        r#"fn bad() -> bool { std.system.terminal.is_terminal(1) }"#,
        r#"fn bad() -> Result<SecretText, TerminalError> { std.system.terminal.read_secret(1) }"#,
        r#"fn bad() -> TerminalSize { { rows: 1 } }"#,
        r#"fn bad() -> TerminalError { { operation: "size", message: "bad", os_code: "1" } }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
