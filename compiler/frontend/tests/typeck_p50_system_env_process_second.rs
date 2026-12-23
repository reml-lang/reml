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
fn eight_environment_and_process_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn cache(app: string) -> Result<Path, EnvError> !{runtime} { std.system.env.cache_dir(app) }
fn config(app: string) -> Result<Path, EnvError> !{runtime} { std.system.env.config_dir(app) }
fn cwd() -> Result<Path, EnvError> !{runtime} { std.system.env.current_dir() }
fn exe() -> Result<Path, EnvError> !{runtime} { std.system.env.current_exe() }
fn env(name: string) -> Result<Option<string>, EnvError> !{runtime} { std.system.env.get(name) }
fn home() -> Result<Option<Path>, EnvError> !{runtime} { std.system.env.home_dir() }
fn temp() -> Result<Path, EnvError> !{runtime} { std.system.env.temp_dir() }
fn arg(command: Command, value: string) -> Command { std.system.process.arg(command, value) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.system.env.cache_dir",
        "std.system.env.config_dir",
        "std.system.env.current_dir",
        "std.system.env.current_exe",
        "std.system.env.get",
        "std.system.env.home_dir",
        "std.system.env.temp_dir",
        "std.system.process.arg",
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
fn environment_and_process_apis_reject_legacy_drafts_and_invalid_arguments() {
    for source in [
        r#"fn bad() -> Path !{runtime} { std.system.env.temp_dir() }"#,
        r#"fn bad() -> Result<Path, EnvError> !{runtime} { std.system.env.cache_dir() }"#,
        r#"fn bad(command: Command) -> Command { std.system.process.arg(command, 1) }"#,
        r#"fn bad() -> Result<Path, EnvError> !{runtime} { std.system.env.home_dir() }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
