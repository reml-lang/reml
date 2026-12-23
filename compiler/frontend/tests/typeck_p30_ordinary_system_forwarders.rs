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
fn three_canonical_cli_functions_accept_generic_carrier_signatures() {
    let report = check(
        r#"
use std.system.cli as Cli

fn default_kind() -> Cli.CliErrorKind = Cli.CliErrorKind.MissingArgument

fn flag() -> ArgDecoder<bool> {
  std.system.cli.flag("verbose", "enable verbose output")
}

fn command(decoder: ArgDecoder<bool>) -> CliCommand<bool> {
  std.system.cli.command("reml", "Reml compiler", decoder)
}

fn parse_explicit(command: CliCommand<bool>, args: List<string>) -> Result<bool, CliError> {
  std.system.cli.parse(command, args)
}

fn parse_default(command: CliCommand<bool>) -> Result<bool, CliError> {
  std.system.cli.parse(command)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn canonical_env_get_accepts_a_fallible_return_type() {
    let report = check(
        r#"
fn get(name: string) -> Result<Option<string>, EnvError> {
  std.system.env.get(name)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn retired_cli_and_environment_names_are_unresolved() {
    for source in [
        r#"fn invalid() { std.system.flags.builder() }"#,
        r#"fn invalid() { std.system.environment.get("KEY") }"#,
        r#"fn invalid(value: CliBuilder) -> CliBuilder { value }"#,
        r#"fn invalid(value: CliSpec) -> CliSpec { value }"#,
        r#"fn invalid(value: CliValues) -> CliValues { value }"#,
        r#"fn invalid() { CliEntry.Flag("x", "x") }"#,
        r#"fn invalid(value: std.system.flags.CliError) -> std.system.flags.CliError { value }"#,
        "use std.system.flags as Flags\nfn invalid(value: Flags.CliError) -> Flags.CliError { value }",
        r#"fn invalid() { std.system.flags.CliErrorKind.MissingArgument }"#,
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|diagnostic| {
                matches!(
                    diagnostic.code,
                    "language.scope.unresolved_ident"
                        | "language.module.item_unresolved"
                        | "type.unresolved_ident"
                )
            }),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn canonical_system_signatures_reject_array_arguments_and_infallible_environment_results() {
    for source in [
        r#"fn invalid(cli: CliCommand<bool>, args: [string]) -> Result<bool, CliError> {
  std.system.cli.parse(cli, args)
}"#,
        r#"fn invalid(name: string) -> Option<string> { std.system.env.get(name) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}

#[test]
fn generic_cli_types_require_one_type_argument() {
    for source in [
        r#"fn invalid(value: ArgDecoder) -> ArgDecoder { value }"#,
        r#"fn invalid(value: CliCommand) -> CliCommand { value }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}

#[test]
fn canonical_system_functions_are_not_reexported_into_the_prelude() {
    for source in [
        r#"fn invalid() -> ArgDecoder<bool> { flag("x", "x") }"#,
        r#"fn invalid(name: string) -> Result<Option<string>, EnvError> { get(name) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "{source}");
    }
}
