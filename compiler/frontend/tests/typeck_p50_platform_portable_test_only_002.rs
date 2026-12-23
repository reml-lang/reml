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
fn six_portable_platform_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn set_environment(name: string, text: string) -> Result<(), EnvError> !{io, security, audit} {
  std.platform.system.env.set_env(name, text)
}

fn kill_process(resource: ProcessHandle, sig: Signal) -> Result<(), ProcessError> !{process, signal} {
  std.platform.system.process.kill(resource, sig)
}

fn detail(info: SignalInfo) -> SignalDetail {
  std.platform.system.signal.from_runtime_info(info)
}

fn raise_signal(sig: Signal) -> Result<(), SignalError> !{signal} {
  std.platform.system.signal.raise(sig)
}

fn send_signal(process_id: ProcessId, sig: Signal) -> Result<(), SignalError> !{signal, process} {
  std.platform.system.signal.send(process_id, sig)
}

fn wait_signal(signals_set: Set<Signal>, deadline: Option<Duration>) -> Result<SignalDetail, SignalError> !{signal, io_blocking} {
  std.platform.system.signal.wait(signals_set, deadline)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_platform_apis_reject_wrong_argument_and_result_types() {
    for source in [
        r#"fn invalid_env(name: string) -> Result<(), EnvError> !{io, security, audit} { std.platform.system.env.set_env(name, 1) }"#,
        r#"fn invalid_process(resource: ProcessHandle) -> Result<(), ProcessError> !{process, signal} { std.platform.system.process.kill(resource, "TERM") }"#,
        r#"fn bad(info: SignalInfo) -> SignalInfo { std.platform.system.signal.from_runtime_info(info) }"#,
        r#"fn bad(pid: ProcessId) -> Result<(), SignalError> !{signal, process} { std.platform.system.signal.send(pid, "TERM") }"#,
        r#"fn bad(signals: List<Signal>) -> Result<SignalDetail, SignalError> !{signal, io_blocking} { std.platform.system.signal.wait(signals, None) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}

#[test]
fn portable_platform_apis_borrow_opaque_inputs() {
    let report = check(
        r#"
fn kill_twice(resource: ProcessHandle, sig: Signal) -> Result<(), ProcessError> !{process, signal} {
  let _ = std.platform.system.process.kill(resource, sig)
  std.platform.system.process.kill(resource, sig)
}

fn detail_twice(info: SignalInfo) -> SignalDetail {
  let _ = std.platform.system.signal.from_runtime_info(info)
  std.platform.system.signal.from_runtime_info(info)
}
"#,
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}
