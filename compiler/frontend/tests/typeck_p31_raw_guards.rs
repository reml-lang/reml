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
fn raw_guards_accept_canonical_generic_signatures() {
    let report = check(
        r#"
fn address<T>(value: T) -> Ptr<T> { std.interop.c.raw.addr_of(value) }
fn promote<T>(ptr: Ptr<T>) -> Result<NonNullPtr<T>, UnsafeError> {
  std.interop.c.raw.require_non_null(ptr)
}
unsafe fn make_span<T>(ptr: Ptr<T>, len: uint) -> Result<Span<T>, UnsafeError> {
  unsafe std.interop.c.raw.span_from_raw_parts(ptr, len)
}
fn split<T>(span: Span<T>, index: uint) -> Result<(Span<T>, Span<T>), UnsafeError> {
  std.interop.c.raw.span_split_at(span, index)
}
fn aligned<T>(ptr: Ptr<T>) -> bool { std.interop.c.raw.check_alignment(ptr) }
fn describe<T>(ptr: Ptr<T>) -> string { std.interop.c.raw.debug_repr(ptr) }
fn within(ptr: Ptr<uint>, offset: int, bounds: (uint, uint)) -> Result<(), UnsafeError> {
  std.interop.c.raw.bounds_check(ptr, offset, bounds)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let aligned = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "aligned")
        .unwrap();
    assert!(!aligned.is_unsafe);
    assert_eq!(aligned.call_effects.as_ref().unwrap().effects, ["unsafe"]);
}

#[test]
fn building_a_span_from_a_pointer_and_length_requires_an_unsafe_context() {
    let report = check(
        "unsafe fn bad(ptr: Ptr<int>, len: uint) -> Result<Span<int>, UnsafeError> = std.interop.c.raw.span_from_raw_parts(ptr, len)",
    );
    assert!(
        codes(&report).contains(&"effects.unsafe.call_required"),
        "{:?}",
        report.violations
    );
}

#[test]
fn bounds_check_accepts_only_tuple_bounds() {
    let report =
        check("unsafe fn bad(ptr: Ptr<uint>) { std.interop.c.raw.bounds_check(ptr, 0, 0, 4) }");
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}

#[test]
fn span_split_at_preserves_the_element_type() {
    let report = check(
        "unsafe fn bad(span: Span<int>, index: uint) -> Result<(Span<string>, Span<string>), UnsafeError> { std.interop.c.raw.span_split_at(span, index) }",
    );
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}
