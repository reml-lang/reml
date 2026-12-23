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
fn ffi_args_and_span_uint8_have_the_same_type_identity() {
    let report = check(
        r#"
fn to_args(value: Span<u8>) -> FfiArgs { value }
fn to_span(value: FfiArgs) -> Span<u8> { value }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn ffi_error_exposes_four_read_only_fields() {
    let report = check(
        r#"
fn make_error(kind: FfiErrorKind, message: string, library_path: Option<Path>, symbol_name: Option<string>) -> FfiError {
  { kind: kind, message: message, library_path: library_path, symbol_name: symbol_name }
}
fn kind(error: FfiError) -> FfiErrorKind { error.kind }
fn message(error: FfiError) -> string { error.message }
fn library_path(error: FfiError) -> Option<Path> { error.library_path }
fn symbol_name(error: FfiError) -> Option<string> { error.symbol_name }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let readonly = check("fn bad(value: FfiError) !{write} { value.message =  value.message }");
    assert!(
        codes(&readonly).contains(&"language.record.immutable_assignment"),
        "{:?}",
        readonly.violations
    );
}

#[test]
fn ffi_error_kind_exposes_eight_canonical_constructors() {
    let report = check(
        r#"
fn c0() -> FfiErrorKind { FfiErrorKind.LibraryNotFound }
fn c1() -> FfiErrorKind { FfiErrorKind.SymbolNotFound }
fn c2() -> FfiErrorKind { FfiErrorKind.InvalidSignature }
fn c3() -> FfiErrorKind { FfiErrorKind.InvalidArgument }
fn c4() -> FfiErrorKind { FfiErrorKind.NullReturn }
fn c5() -> FfiErrorKind { FfiErrorKind.OwnershipViolation }
fn c6() -> FfiErrorKind { FfiErrorKind.UnsupportedPlatform }
fn c7() -> FfiErrorKind { FfiErrorKind.CallFailed }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn opaque_interop_types_reject_raw_values_record_literals_and_field_access() {
    for name in [
        "ConstPtr<Int>",
        "FfiCapability",
        "FfiFnSig",
        "FfiLibrary",
        "FfiRawFn",
        "FfiType",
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
        let source = format!("fn bad(value: {name}) -> int {{ value.address }}");
        let report = check(&source);
        assert!(
            codes(&report).contains(&"language.scope.unresolved_ident"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn const_ptr_enforces_generic_arity() {
    for source in [
        "fn bad(value: ConstPtr) -> int { 0 }",
        "fn bad(value: ConstPtr<int, string>) -> int { 0 }",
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
fn generic_raw_functions_preserve_quantified_layout_variables_and_copy_dictionaries_in_mir() {
    let report = check(
        r#"
fn aligned<T: Copy>(ptr: Ptr<T>) -> bool {
  std.interop.c.raw.check_alignment(ptr)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let function = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "aligned")
        .expect("aligned MIR function");
    assert_eq!(function.generic_layout_params.len(), 1);
    let layout = &function.generic_layout_params[0];
    assert_eq!(layout.schema_version, "reml.generic-layout-param/1");
    assert!(layout.type_variable.starts_with("'t"));
    assert_eq!(layout.copy_witness_param, None);
    assert_eq!(
        layout.copy_witness_trait.as_deref(),
        Some("language.prelude::Copy")
    );
}

#[test]
fn concrete_generic_function_values_preserve_the_instantiated_function_type_in_mir() {
    let report = check(
        r#"
fn identity<T: Copy>(value: T) -> T { value }
fn apply(value: int) -> int {
  let f: fn(int) -> int = identity
  f(value)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let function = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "apply")
        .expect("apply MIR function");
    let identity = function
        .exprs
        .iter()
        .find(|expr| format!("{:?}", expr.kind).contains("identity"))
        .expect("identity function value");
    assert_eq!(identity.ty, "(i64) -> i64");
}
