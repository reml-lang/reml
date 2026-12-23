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

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn config_compatibility_and_cli_types_are_nongeneric() {
    for name in [
        "NumberCompatibility",
        "ResolveCompatOptions",
        "ResolvedConfigCompatibility",
        "TrailingCommaMode",
        "CliError",
        "CliErrorKind",
    ] {
        let source = format!("fn bad(value: {name}<int>) -> int {{ 0 }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn resolved_config_records_distinguish_construction_rules_from_public_fields() {
    let report = check(
        r#"
fn options(format: ConfigFormat, stage: StageId, cli: Option<CompatibilityLayer>, env: Option<CompatibilityLayer>, manifest: Option<CompatibilityLayer>) -> ResolveCompatOptions {
  { format: format, stage: stage, cli: cli, env: env, manifest: manifest }
}
fn option_stage(value: ResolveCompatOptions) -> StageId { value.stage }
fn resolved_source(value: ResolvedConfigCompatibility) -> ConfigSource { value.source }
fn resolved_compat(value: ResolvedConfigCompatibility) -> ConfigCompatibility { value.compatibility }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let raw = check(
        "fn bad(format: ConfigFormat, source: ConfigSource, label: Option<string>, compatibility: ConfigCompatibility) -> ResolvedConfigCompatibility { { format: format, source: source, profile_label: label, compatibility: compatibility } }",
    );
    assert!(
        codes(&raw).contains(&"type.mismatch"),
        "{:?}",
        raw.violations
    );

    let mutation =
        check("fn bad(value: ResolveCompatOptions) !{write} { value.stage =  value.stage }");
    assert!(
        codes(&mutation).contains(&"language.record.immutable_assignment"),
        "{:?}",
        mutation.violations
    );
}

#[test]
fn config_and_cli_expose_11_canonical_constructors() {
    let report = check(
        r#"
fn n0() -> NumberCompatibility { NumberCompatibility.Strict }
fn n1() -> NumberCompatibility { NumberCompatibility.AllowLeadingPlus }
fn n2() -> NumberCompatibility { NumberCompatibility.AllowHexFloat }
fn t0() -> TrailingCommaMode { TrailingCommaMode.Forbid }
fn t1() -> TrailingCommaMode { TrailingCommaMode.Arrays }
fn t2() -> TrailingCommaMode { TrailingCommaMode.Objects }
fn t3() -> TrailingCommaMode { TrailingCommaMode.ArraysAndObjects }
fn k0() -> CliErrorKind { CliErrorKind.MissingArgument }
fn k1() -> CliErrorKind { CliErrorKind.UnknownFlag }
fn k2() -> CliErrorKind { CliErrorKind.UnknownCommand }
fn k3() -> CliErrorKind { CliErrorKind.ValueParseFailed }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad() -> NumberCompatibility { NumberCompatibility.Decimal }",
        "fn bad() -> CliErrorKind { CliErrorKind.IoFailure }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn cli_decoder_and_error_preserve_opaque_construction_and_read_only_field_access() {
    let report = check(
        r#"
fn decoder_copy(value: ArgDecoder<bool>) -> ArgDecoder<bool> { let copy = value; value }
fn error_kind(value: CliError) -> CliErrorKind { value.kind }
fn error_message(value: CliError) -> string { value.message }
fn error_hint(value: CliError) -> Option<string> { value.hint }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let raw_decoder = check("fn bad() -> ArgDecoder<bool> { { raw: 0 } }");
    assert!(
        codes(&raw_decoder).contains(&"type.mismatch"),
        "{:?}",
        raw_decoder.violations
    );
    let raw_error = check(
        "fn bad(kind: CliErrorKind, message: string, hint: Option<string>) -> CliError { { kind: kind, message: message, hint: hint } }",
    );
    assert!(
        codes(&raw_error).contains(&"type.mismatch"),
        "{:?}",
        raw_error.violations
    );
}

#[test]
fn three_closed_config_and_cli_sum_types_require_exhaustive_matches() {
    for source in [
        "fn bad(value: NumberCompatibility) -> int { match value with | NumberCompatibility.Strict -> 0 }",
        "fn bad(value: TrailingCommaMode) -> int { match value with | TrailingCommaMode.Forbid -> 0 }",
        "fn bad(value: CliErrorKind) -> int { match value with | CliErrorKind.MissingArgument -> 0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"pattern.exhaustiveness.missing"),
            "{source}: {:?}",
            report.violations
        );
    }
}
