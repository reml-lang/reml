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
fn abs_int(value: Int) -> Int { std.math.abs(value) }
fn abs_float(value: Float) -> Float { std.math.abs(value) }
fn add_int(left: Int, right: Int) -> Result<Int, ArithmeticError> { std.math.checked.add(left, right) }
fn sub_uint(left: UInt, right: UInt) -> Result<UInt, ArithmeticError> { std.math.checked.sub(left, right) }
fn mul_int(left: Int, right: Int) -> Result<Int, ArithmeticError> { std.math.checked.mul(left, right) }
fn div_uint(left: UInt, right: UInt) -> Result<UInt, ArithmeticError> {
  std.math.checked.div(left, right)
}
@pure
fn clamp_checked(value: Float, lower: Float, upper: Float) -> Result<Float, ClampError> {
  std.math.checked.clamp(value, lower, upper)
}
fn try_float(value: Int) -> Result<Float, NumericConversionError> {
  std.math.convert.try_into(value)
}
fn round_int(value: Float, mode: RoundingMode) -> Result<Int, NumericConversionError> {
  std.math.convert.round_into(value, mode)
}
fn cosine(value: Float) -> Float { std.math.cos(value) }
fn exponential(value: Float) -> Float { std.math.exp(value) }
fn logarithm(value: Float, base: Float) -> Result<Float, DomainError> {
  std.math.log(value, base)
}
fn maximum(left: Int, right: Int) -> Int { std.math.max(left, right) }
fn minimum(left: UInt, right: UInt) -> UInt { std.math.min(left, right) }
fn power(left: Float, right: Float) -> Float { std.math.pow(left, right) }
fn saturating_add(left: Int, right: Int) -> Int { std.math.saturating.add(left, right) }
fn saturating_sub(left: UInt, right: UInt) -> UInt { std.math.saturating.sub(left, right) }
fn sign(value: Float) -> Ordering { std.math.sign(value) }
fn sine(value: Float) -> Float { std.math.sin(value) }
fn square_root(value: Float) -> Result<Float, DomainError> { std.math.sqrt(value) }
fn tangent(value: Float) -> Float { std.math.tan(value) }
fn wrapping_add(left: UInt, right: UInt) -> UInt { std.math.wrapping.add(left, right) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn portable_math_rejects_invalid_concrete_instances() {
    for source in [
        "fn bad(value: Bool) -> Bool { std.math.abs(value) }",
        "fn bad(value: i32) -> i32 { std.math.abs(value) }",
        "fn bad(value: f32) -> f32 { std.math.abs(value) }",
        "fn old(left: Int, right: Int) -> Option<Int> { std.math.checked.add(left, right) }",
        "fn old(left: Int, right: Int) -> Option<Int> { std.math.checked.sub(left, right) }",
        "fn old(left: Int, right: Int) -> Option<Int> { std.math.checked.mul(left, right) }",
        "fn bad(left: Float, right: Float) -> Result<Float, ArithmeticError> { std.math.checked.add(left, right) }",
        "fn bad(value: Bool) -> Result<Int, NumericConversionError> { std.math.convert.try_into(value) }",
        "fn bad(value: Int) -> Int { std.math.exp(value) }",
        "fn bad(left: Bool, right: Bool) -> Bool { std.math.max(left, right) }",
        "fn bad(left: Int, right: UInt) -> Int { std.math.pow(left, right) }",
        "fn bad(value: UInt) -> Ordering { std.math.sign(value) }",
        "fn bad(value: Int) -> Int { std.math.sin(value) }",
        "fn bad(value: Bool) -> Result<Bool, DomainError> { std.math.sqrt(value) }",
        "fn bad(left: Float, right: Float) -> Float { std.math.wrapping.add(left, right) }",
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
