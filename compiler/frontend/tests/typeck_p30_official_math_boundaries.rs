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
fn official_math_does_not_resolve_as_a_compiler_builtin() {
    let report = check(
        r#"
fn relocated(values: Iter<Float>) -> Option<Float> {
  official.math.array.mean(values)
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "official package artifactなしにofficial.mathをbuiltin解決してはならない"
    );
}

#[test]
fn std_math_statistics_are_available_without_the_official_package() {
    let report = check(
        r#"
fn statistics(mean_values: Iter<Float>, variance_values: Iter<Float>) -> Result<Float, StatisticsError> {
  let variance = try std.math.variance(variance_values)
  let mean = try std.math.mean(mean_values)
  Ok(mean + variance)
}
"#,
    );

    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
