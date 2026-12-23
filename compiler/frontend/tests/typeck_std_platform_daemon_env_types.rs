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
fn daemon_options_can_be_constructed_and_errors_expose_public_fields() {
    let report = typecheck_source(
        r#"
fn options(name: string, pid_file: Option<Path>, working_dir: Option<Path>) -> DaemonOptions {
  { name: name, pid_file: pid_file, working_dir: working_dir }
}

fn daemon_kind(error: DaemonError) -> DaemonErrorKind { error.kind }
fn daemon_message(error: DaemonError) -> string { error.message }
fn unsupported() -> DaemonErrorKind { DaemonErrorKind.Unsupported }

fn env_kind(error: EnvError) -> EnvErrorKind { error.kind }
fn env_message(error: EnvError) -> string { error.message }
fn env_key(error: EnvError) -> Option<string> { error.key }
fn invalid_encoding() -> EnvErrorKind { EnvErrorKind.InvalidEncoding }

fn daemonize(options: DaemonOptions) -> Result<(), DaemonError> {
  std.platform.system.daemon.daemonize(options)
}

fn get_env(key: string) -> Result<Option<string>, EnvError> {
  std.platform.system.env.get_env(key)
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "daemon/env recordとerror kindが型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn daemon_options_reject_invalid_records_and_errors_reject_literal_construction() {
    for source in [
        r#"fn wrong(name: string) -> DaemonOptions { { name: name, pid_file: None } }"#,
        r#"fn wrong(name: string) -> DaemonOptions { { name: name, pid_file: None, working_dir: None, detach: true } }"#,
        r#"fn wrong() -> DaemonError { { kind: DaemonErrorKind.Unsupported, message: "x" } }"#,
        r#"fn wrong() -> EnvError { { kind: EnvErrorKind.IoFailure, message: "x", key: None } }"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            !report.violations.is_empty(),
            "shape違反またはerror literal偽造を拒否すること: {source}"
        );
    }
}
