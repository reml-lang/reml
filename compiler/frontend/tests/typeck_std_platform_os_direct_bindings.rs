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
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn std_platform_mac_foundation_nsstring_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
fn utf16_len(value: string) -> int {
  std.platform.mac.cocoa.foundation.nsstring_utf16_len(value)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_mac_foundation_nsstring_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-platform-mac-foundation-nsstring-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.platform.mac.cocoa.foundation nsstring runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_posix_process_spawn_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
fn spawn_true() -> int {
  std.platform.posix.process.spawn("/usr/bin/true")
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.platform.posix.process.spawn binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_posix_process_wait_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
fn wait_true() -> int {
  match std.platform.posix.process.spawn_handle("/usr/bin/true", []) with
    | Ok(child) -> std.platform.posix.process.wait(child)
    | Err(_) -> -1
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.platform.posix.process.wait binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_posix_process_kill_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
fn kill_sleep() -> Result<Unit, ProcessError> {
  match std.platform.posix.process.spawn_handle("/bin/sleep", ["5"]) with
    | Ok(child) -> std.platform.posix.process.kill(child)
    | Err(error) -> Err(error)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.platform.posix.process.kill binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_posix_process_spawn_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-platform-posix-process-spawn-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.platform.posix.process.spawn runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_posix_process_wait_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-platform-posix-process-wait-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.platform.posix.process.wait runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_posix_process_kill_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-platform-posix-process-kill-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.platform.posix.process.kill runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_platform_system_daemon_fail_closed_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-platform-system-daemon-fail-closed-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std.platform.system.daemon.daemonize runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
