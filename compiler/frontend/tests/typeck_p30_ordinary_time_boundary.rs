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
fn canonical_instant_now_typechecks_with_an_owned_result() {
    let report = check(
        r#"
use std.time as Time

fn sample() -> Result<Instant, TimeError> {
  Time.instant_now()
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn instant_now_is_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn shallow() -> Result<Instant, TimeError> {
  instant_now()
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn clock_values_cannot_be_constructed_from_raw_records() {
    for clock_type in ["Timestamp", "Instant"] {
        let source = format!("fn forged() -> {clock_type} {{ {{ seconds: 0, nanos: 0 }} }}");
        let report = check(&source);
        assert!(!report.violations.is_empty(), "{clock_type}");
    }
}

#[test]
fn clocks_have_distinct_results_and_require_the_time_effect() {
    let accepted = check(
        r#"
fn wall() -> Result<Timestamp, TimeError> !{time} { std.time.now() }
fn point() -> Result<Instant, TimeError> !{time} { std.time.instant_now() }
"#,
    );
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);

    for source in [
        "fn retired() { std.time.monotonic_now() }",
        "fn retired() { std.time.timestamp_now() }",
        "fn wrong(point: Instant) { std.time.format(point, TimeFormat.Rfc3339) }",
        "@pure\nfn wall() { std.time.now() }",
        "@pure\nfn point() { std.time.instant_now() }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}
