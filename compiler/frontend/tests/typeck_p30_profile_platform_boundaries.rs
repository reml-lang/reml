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
fn std_system_temp_dir_resolves_after_p50_wiring() {
    let report = check("fn relocated() -> int { let _ = std.system.env.temp_dir(); 0 }");
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn std_platform_preserves_eight_compatibility_functions() {
    let report = check(
        r#"
fn retained(command: Command, options: SpawnOptions, proc_handle: ProcessHandle, timeout: Option<Duration>, app: string, key: string) -> Unit {
  let _ = std.platform.posix.process.spawn(app)
  let _ = std.platform.posix.process.wait(proc_handle)
  let _ = std.platform.system.env.cache_dir(app)
  let _ = std.platform.system.env.config_dir(app)
  let _ = std.platform.system.env.get_env(key)
  let _ = std.platform.system.env.get_temp_dir()
  let _ = std.platform.system.process.spawn(command, options)
  let _ = std.platform.system.process.wait(proc_handle, timeout)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
