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
fn opaque_ptr_rejects_raw_construction_and_field_access() {
    for body in ["0", "{}"] {
        let source = format!("fn bad() -> Ptr<Int> {{ {body} }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
    let report = check("fn bad(value: Ptr<Int>) -> Int { value.address }");
    assert!(
        codes(&report).contains(&"language.scope.unresolved_ident"),
        "{:?}",
        report.violations
    );
}

#[test]
fn ptr_requires_one_type_argument() {
    for source in [
        "fn bad(value: Ptr) -> Int { 0 }",
        "fn bad(value: Ptr<Int, Str>) -> Int { 0 }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.generic_arity_mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn copying_ptr_tokens_is_pure_and_checked_operations_are_callable() {
    let copy = check("fn copy(value: Ptr<Int>) -> Ptr<Int> { value }");
    assert!(copy.violations.is_empty(), "{:?}", copy.violations);

    let accepted = check(
        r#"
fn make(value: Int) -> Ptr<Int> { std.interop.c.raw.addr_of(value) }
fn promote(value: Ptr<Int>) -> Result<NonNullPtr<Int>, UnsafeError> { std.interop.c.raw.require_non_null(value) }
fn inspect(value: Ptr<Int>) -> Str { std.interop.c.raw.debug_repr(value) }
"#,
    );
    assert!(accepted.violations.is_empty(), "{:?}", accepted.violations);
}
