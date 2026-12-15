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
fn ffi_value_and_span_uint8_have_the_same_type_identity() {
    let report = check(
        r#"
fn to_value(value: Span<UInt8>) -> FfiValue { value }
fn to_span(value: FfiValue) -> Span<UInt8> { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn ffi_wrap_spec_is_user_constructible_with_four_read_only_fields() {
    let report = check(
        r#"
fn make_spec(name: Str, null_check: Bool, own: Option<Ownership>, error_map: Option<Str>) -> FfiWrapSpec {
  { name: name, null_check: null_check, ownership_mode: own, error_map: error_map }
}
fn get_name(cfg: FfiWrapSpec) -> Str { cfg.name }
fn get_null_check(cfg: FfiWrapSpec) -> Bool { cfg.null_check }
fn get_ownership(cfg: FfiWrapSpec) -> Option<Ownership> { cfg.ownership_mode }
fn get_error_map(cfg: FfiWrapSpec) -> Option<Str> { cfg.error_map }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let readonly = check("fn bad(value: FfiWrapSpec) !{mut} { value.name =  value.name }");
    assert!(
        codes(&readonly).contains(&"language.record.immutable_assignment"),
        "{:?}",
        readonly.violations
    );
}

#[test]
fn ownership_exposes_only_three_canonical_constructors() {
    let report = check(
        r#"
fn c0() -> Ownership { Ownership.Borrowed }
fn c1() -> Ownership { Ownership.Owned }
fn c2() -> Ownership { Ownership.Transferred }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let pinned = check("fn bad() -> Ownership { Ownership.Pinned }");
    assert!(
        codes(&pinned).contains(&"language.scope.unresolved_ident"),
        "{:?}",
        pinned.violations
    );
}

#[test]
fn opaque_ffi_types_reject_raw_values_record_literals_and_field_access() {
    for name in [
        "FfiWrappedFn",
        "ForeignFunction",
        "LibraryHandle",
        "MutPtr<Int>",
        "NonNullPtr<Int>",
    ] {
        for body in ["0", "{}"] {
            let source = format!("fn bad() -> {name} {{ {body} }}");
            let report = check(&source);
            assert!(
                codes(&report).contains(&"type.mismatch"),
                "{source}: {:?}",
                report.violations
            );
        }
        let source = format!("fn bad(value: {name}) -> Int {{ value.address }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"language.scope.unresolved_ident"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn raw_pointer_enforces_generic_arity_and_accepts_checked_promotion() {
    for name in ["MutPtr", "NonNullPtr"] {
        for source in [
            format!("fn bad(value: {name}) -> Int {{ 0 }}"),
            format!("fn bad(value: {name}<Int, Str>) -> Int {{ 0 }}"),
        ] {
            let report = check(&source);
            assert!(
                codes(&report).contains(&"type.generic_arity_mismatch"),
                "{source}: {:?}",
                report.violations
            );
        }
    }

    let accepted = check(
        "fn ok(value: Ptr<Int>) -> Result<NonNullPtr<Int>, UnsafeError> { std.interop.c.raw.require_non_null(value) }",
    );
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
}
