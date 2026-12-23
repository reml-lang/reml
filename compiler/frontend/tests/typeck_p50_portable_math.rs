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
fn portable_math_accepts_builtin_instances_and_generic_results() {
    let report = check(
        r#"
fn abs_int(value: int) -> int { std.math.abs(value) }
fn abs_float(value: float) -> float { std.math.abs(value) }
fn add_int(left: int, right: int) -> Result<int, ArithmeticError> { std.math.checked.add(left, right) }
fn sub_uint(left: uint, right: uint) -> Result<uint, ArithmeticError> { std.math.checked.sub(left, right) }
fn mul_int(left: int, right: int) -> Result<int, ArithmeticError> { std.math.checked.mul(left, right) }
fn div_uint(left: uint, right: uint) -> Result<uint, ArithmeticError> {
  std.math.checked.div(left, right)
}
@pure
fn clamp_checked(value: float, lower: float, upper: float) -> Result<float, ClampError> {
  std.math.checked.clamp(value, lower, upper)
}
fn try_float(value: int) -> Result<float, NumericConversionError> {
  std.math.convert.try_into(value)
}
fn round_int(value: float, mode: RoundingMode) -> Result<int, NumericConversionError> {
  std.math.convert.round_into(value, mode)
}
fn cosine(value: float) -> float { std.math.cos(value) }
fn exponential(value: float) -> float { std.math.exp(value) }
fn logarithm(value: float, base: float) -> Result<float, DomainError> {
  std.math.log(value, base)
}
fn maximum(left: int, right: int) -> int { std.math.max(left, right) }
fn minimum(left: uint, right: uint) -> uint { std.math.min(left, right) }
fn power(left: float, right: float) -> float { std.math.pow(left, right) }
fn saturating_add(left: int, right: int) -> int { std.math.saturating.add(left, right) }
fn saturating_sub(left: uint, right: uint) -> uint { std.math.saturating.sub(left, right) }
fn sign(value: float) -> Ordering { std.math.sign(value) }
fn sine(value: float) -> float { std.math.sin(value) }
fn square_root(value: float) -> Result<float, DomainError> { std.math.sqrt(value) }
fn tangent(value: float) -> float { std.math.tan(value) }
fn wrapping_add(left: uint, right: uint) -> uint { std.math.wrapping.add(left, right) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_math_rejects_invalid_concrete_instances() {
    for source in [
        "fn bad(value: bool) -> bool { std.math.abs(value) }",
        "fn bad(value: i32) -> i32 { std.math.abs(value) }",
        "fn bad(value: f32) -> f32 { std.math.abs(value) }",
        "fn old(left: int, right: int) -> Option<int> { std.math.checked.add(left, right) }",
        "fn old(left: int, right: int) -> Option<int> { std.math.checked.sub(left, right) }",
        "fn old(left: int, right: int) -> Option<int> { std.math.checked.mul(left, right) }",
        "fn bad(left: float, right: float) -> Result<float, ArithmeticError> { std.math.checked.add(left, right) }",
        "fn bad(value: bool) -> Result<int, NumericConversionError> { std.math.convert.try_into(value) }",
        "fn bad(value: int) -> int { std.math.exp(value) }",
        "fn bad(left: bool, right: bool) -> bool { std.math.max(left, right) }",
        "fn bad(left: int, right: uint) -> int { std.math.pow(left, right) }",
        "fn bad(value: uint) -> Ordering { std.math.sign(value) }",
        "fn bad(value: int) -> int { std.math.sin(value) }",
        "fn bad(value: bool) -> Result<bool, DomainError> { std.math.sqrt(value) }",
        "fn bad(left: float, right: float) -> float { std.math.wrapping.add(left, right) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "{:?}",
            report.violations
        );
    }
}
