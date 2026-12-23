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
fn safe_core_canonical_signatures_preserve_the_ffi_boundary() {
    let report = check(
        r#"
fn open(name: string) -> Result<LibraryHandle, FfiError> !{ffi, unsafe} { std.interop.c.bind_library(name) }
fn resolve(lib: LibraryHandle, name: string, sig: FfiFnSig) -> Result<ForeignFunction, FfiError> !{ffi, unsafe} {
  std.interop.c.get_function(lib, name, sig)
}
fn call(fun: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError> !{ffi, unsafe} {
  std.interop.c.call_ffi(fun, args)
}
fn guarded(cap: FfiCapability, fun: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError> !{ffi, unsafe, security, audit} {
  std.interop.c.call_with_capability(cap, fun, args)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn get_function_requires_a_signature() {
    let report = check(
        "fn bad(lib: LibraryHandle, name: string) !{ffi, unsafe} { std.interop.c.get_function(lib, name) }",
    );
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}

#[test]
fn call_with_capability_requires_a_foreign_function() {
    let report = check(
        "fn bad(cap: FfiCapability, value: int, args: FfiArgs) !{ffi, unsafe, security, audit} { std.interop.c.call_with_capability(cap, value, args) }",
    );
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}
