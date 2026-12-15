use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

fn typecheck_source(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let module: Module = parsed.value.expect("AST should be available");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn assert_smoke(path: &str) {
    let source = fs::read_to_string(path).expect("authoring parse smoke should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "authoring parse binding violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn recursive_parser_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-recursive-smoke.reml");
}

#[test]
fn typed_parse_config_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-typed-parse-config-smoke.reml");
}

#[test]
fn typed_parse_limits_boundary_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-limits-boundary-smoke.reml");
}

#[test]
fn typed_parse_limits_lifecycle_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-limits-lifecycle-smoke.reml");
}

#[test]
fn typed_parse_limits_early_return_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-limits-early-return-smoke.reml");
}

#[test]
fn typed_parse_limits_return_move_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-limits-return-move-smoke.reml");
}

#[test]
fn parse_parser_temporary_lifecycle_surface_is_typechecked() {
    assert_smoke(
        "../../tests/examples/runtime_smoke/authoring-parse-parser-temporary-lifecycle-smoke.reml",
    );
}

#[test]
fn parse_parser_capture_lifecycle_surface_is_typechecked() {
    assert_smoke(
        "../../tests/examples/runtime_smoke/authoring-parse-parser-capture-lifecycle-smoke.reml",
    );
}

#[test]
fn parse_parser_aggregate_lifecycle_surface_is_typechecked() {
    assert_smoke(
        "../../tests/examples/runtime_smoke/authoring-parse-parser-aggregate-lifecycle-smoke.reml",
    );
}

#[test]
fn parse_parser_unused_lifecycle_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-parser-unused-lifecycle-smoke.reml");
}

#[test]
fn located_parser_surface_is_typechecked() {
    assert_smoke("../../tests/examples/runtime_smoke/authoring-parse-located-smoke.reml");
}
