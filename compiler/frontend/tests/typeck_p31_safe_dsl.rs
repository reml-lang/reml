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
fn safe_dsl_canonical_signatures_keep_descriptors_separate_from_ffi_execution() {
    let report = check(
        r#"
fn pointer(ty: FfiType) -> FfiType { std.interop.c.dsl.ptr(ty) }
fn const_pointer(ty: FfiType) -> FfiType { std.interop.c.dsl.const_ptr(ty) }
fn signature(params: List<FfiType>, returns: FfiType) -> FfiFnSig {
  std.interop.c.dsl.fn_sig(params, returns, false)
}
fn open(name: string) -> Result<FfiLibrary, FfiError> !{ffi, unsafe} {
  std.interop.c.dsl.bind_library(name)
}
fn make_wrapper(lib: FfiLibrary, name: string, sig: FfiFnSig, options: FfiWrapSpec) !{ffi, unsafe} {
  let native_fn = try std.interop.c.dsl.ffi_library.bind_fn(lib, name, sig)
  std.interop.c.dsl.wrap(native_fn, options)
}
fn bind(lib: FfiLibrary, name: string, sig: FfiFnSig) !{ffi, unsafe} {
  std.interop.c.dsl.ffi_library.bind_fn(lib, name, sig)
}
fn bind_alias(lib: FfiLibrary, name: string, sig: FfiFnSig) !{ffi, unsafe} {
  std.interop.c.dsl.FfiLibrary.bind_fn(lib, name, sig)
}
fn verified(sig: FfiFnSig) -> Result<float, FfiError> !{ffi} {
  let bound = try std.interop.c.dsl.bind_verified("cos", sig)
  std.interop.ffi.call_verified(bound, 0.0)
}
"#,
    );
    assert_eq!(
        codes(&report),
        ["api.deprecated_alias"],
        "{:?}",
        report.violations
    );
}

#[test]
fn pointer_descriptor_requires_an_ffi_type() {
    let report = check("fn bad(value: int) { std.interop.c.dsl.ptr(value) }");
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}

#[test]
fn bind_fn_requires_an_ffi_signature() {
    let report = check(
        "fn bad(lib: FfiLibrary, name: string, sig: int) !{ffi, unsafe} { std.interop.c.dsl.ffi_library.bind_fn(lib, name, sig) }",
    );
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}

#[test]
fn unchecked_binding_requires_unsafe_and_cannot_be_called_as_an_ordinary_function() {
    let refused_binding = check(
        "fn bind(lib: FfiLibrary, name: string, sig: FfiFnSig) !{ffi} { std.interop.c.dsl.ffi_library.bind_fn(lib, name, sig) }",
    );
    assert!(
        codes(&refused_binding).contains(&"effects.contract.mismatch"),
        "{:?}",
        refused_binding.violations
    );
    let refused_call = check(
        r#"
fn call(lib: FfiLibrary, name: string, sig: FfiFnSig) -> Result<float, FfiError> !{ffi, unsafe} {
  let bound = try std.interop.c.dsl.ffi_library.bind_fn(lib, name, sig)
  bound(0.0)
}
"#,
    );
    assert!(
        codes(&refused_call).contains(&"type.mismatch"),
        "{:?}",
        refused_call.violations
    );
}
