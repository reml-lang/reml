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
fn eight_cli_apis_accept_complete_signatures_and_two_referenced_types() {
    let report = check(
        r#"
fn flag() -> ArgDecoder<bool> { std.system.cli.flag("verbose", "verbose output") }
fn command<T>(decoder: ArgDecoder<T>) -> CliCommand<T> { std.system.cli.command("tool", "tool help", decoder) }
fn option<T>(decoder: (string) -> Result<T, CliError>) -> ArgDecoder<Option<T>> { std.system.cli.option("output", "output path", decoder) }
fn positional<T>(decoder: (string) -> Result<T, CliError>) -> ArgDecoder<T> { std.system.cli.positional("input", "input path", decoder) }
fn subcommand<T>(child: CliCommand<T>) -> ArgDecoder<T> { std.system.cli.subcommand("serve", child) }
fn parse_cli<T>(command: CliCommand<T>, args: List<string>) -> Result<T, CliError> { std.system.cli.parse(command, args) }
fn help<T>(command: CliCommand<T>, width: uint) -> string { std.system.cli.render_help(command, width) }
fn dispatch<T>(command: CliCommand<T>, run: (T) -> Result<int, Diagnostic>) -> int !{process} { std.system.cli.dispatch(command, run) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.system.cli.command",
        "std.system.cli.dispatch",
        "std.system.cli.flag",
        "std.system.cli.option",
        "std.system.cli.parse",
        "std.system.cli.positional",
        "std.system.cli.render_help",
        "std.system.cli.subcommand",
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
fn first_cli_batch_rejects_invalid_types() {
    for source in [
        r#"fn bad(value: ValueDecoder) -> ValueDecoder { value }"#,
        r#"fn bad(command: CliCommand<bool>) -> string { std.system.cli.render_help(command, "80") }"#,
        r#"fn bad<T>(decoder: ValueDecoder<T>) -> ArgDecoder<T> { std.system.cli.option("x", "x", decoder) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
