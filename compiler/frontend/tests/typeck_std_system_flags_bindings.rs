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
fn cli_combinators_preserve_result_types() {
    let report = typecheck_source(
        r#"
use std.system.cli as Cli

fn pair(left: ArgDecoder<bool>, right: ArgDecoder<string>) -> ArgDecoder<(bool, string)> =
    Cli.zip(left, right)

fn transform(decoder: ArgDecoder<bool>) -> ArgDecoder<string> =
    Cli.map(decoder, value => if value then "on" else "off")

fn commands(entries: List<CliCommand<string>>) -> ArgDecoder<string> =
    Cli.subcommands(entries)
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
