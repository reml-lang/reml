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
fn raw_memory_accepts_canonical_generic_signatures_with_copy_inside_unsafe() {
    let report = check(
        r#"
unsafe fn load<T>(ptr: Ptr<T>) -> Result<T, UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.read_unaligned(ptr)
}
unsafe fn load_aligned<T>(ptr: Ptr<T>) -> Result<T, UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.read(ptr)
}
unsafe fn store<T>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.write(ptr, value)
}
unsafe fn store_unaligned<T>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.write_unaligned(ptr, value)
}
unsafe fn move_copy<T>(src: Ptr<T>, dst: MutPtr<T>, count: uint) -> Result<(), UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.copy_to(src, dst, count)
}
unsafe fn distinct_copy<T>(src: Ptr<T>, dst: MutPtr<T>, count: uint) -> Result<(), UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.copy_nonoverlapping(src, dst, count)
}
unsafe fn repeat<T>(dst: MutPtr<T>, value: T, count: uint) -> Result<(), UnsafeError> where T: Copy {
  unsafe std.interop.c.raw.fill(dst, value, count)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn raw_memory_requires_an_unsafe_context() {
    let report = check(
        "fn bad<T>(ptr: Ptr<T>) -> Result<T, UnsafeError> where T: Copy { std.interop.c.raw.read_unaligned(ptr) }",
    );
    assert!(
        codes(&report).contains(&"effects.unsafe.call_required"),
        "{:?}",
        report.violations
    );
}

#[test]
fn raw_memory_checks_each_operation_even_in_an_unsafe_function() {
    let source = "
use std.interop.c.raw as Raw
unsafe fn read_both(ptr: Ptr<int>) -> Result<int, UnsafeError> !{unsafe} {
  let _ = unsafe Raw.read(ptr)
  Raw.read_unaligned(ptr)
}
";
    let report = check(source);
    assert_eq!(
        codes(&report),
        ["effects.unsafe.call_required"],
        "{:?}",
        report.violations
    );
    let violation = &report.violations[0];
    let span = violation.span.unwrap();
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        "Raw.read_unaligned(ptr)"
    );
    assert!(violation
        .notes
        .iter()
        .any(|note| note.message.contains("unsafe f(x)")));
}

#[test]
fn raw_memory_keeps_copy_checking_through_namespace_aliases() {
    let report = check(
        "use std.interop.c.raw as Raw\n\
         fn read(ptr: Ptr<string>) -> Result<string, UnsafeError> = unsafe Raw.read(ptr)",
    );
    assert_eq!(
        codes(&report),
        ["typeclass.obligation.missing"],
        "{:?}",
        report.violations
    );
}

#[test]
fn raw_memory_intrinsic_must_be_called_directly() {
    let report = check(
        "use std.interop.c.raw as Raw\n\
         fn read(ptr: Ptr<int>) -> Result<int, UnsafeError> {\n\
           let load = Raw.read\n\
           unsafe load(ptr)\n\
         }",
    );
    assert_eq!(
        codes(&report),
        ["type.raw_memory.operation_requires_direct_call"],
        "{:?}",
        report.violations
    );
}

#[test]
fn generic_raw_memory_reads_require_copy() {
    let report = check(
        "unsafe fn bad<T>(ptr: Ptr<T>) -> Result<T, UnsafeError> { unsafe std.interop.c.raw.read_unaligned(ptr) }",
    );
    assert!(
        codes(&report).contains(&"typeclass.obligation.missing"),
        "{:?}",
        report.violations
    );
}

#[test]
fn raw_read_requires_an_unsafe_context_and_copy() {
    let missing_unsafe = check(
        "fn bad<T>(ptr: Ptr<T>) -> Result<T, UnsafeError> where T: Copy { std.interop.c.raw.read(ptr) }",
    );
    assert!(
        codes(&missing_unsafe).contains(&"effects.unsafe.call_required"),
        "{:?}",
        missing_unsafe.violations
    );
    let missing_copy = check(
        "unsafe fn bad<T>(ptr: Ptr<T>) -> Result<T, UnsafeError> { unsafe std.interop.c.raw.read(ptr) }",
    );
    assert!(
        codes(&missing_copy).contains(&"typeclass.obligation.missing"),
        "{:?}",
        missing_copy.violations
    );
}

#[test]
fn raw_write_requires_an_unsafe_context_and_copy() {
    for name in ["write", "write_unaligned"] {
        let missing_unsafe = check(&format!(
            "fn bad<T>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> where T: Copy {{ std.interop.c.raw.{name}(ptr, value) }}"
        ));
        assert!(
            codes(&missing_unsafe).contains(&"effects.unsafe.call_required"),
            "{name}: {:?}",
            missing_unsafe.violations
        );
        let missing_copy = check(&format!(
            "unsafe fn bad<T>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> {{ unsafe std.interop.c.raw.{name}(ptr, value) }}"
        ));
        assert!(
            codes(&missing_copy).contains(&"typeclass.obligation.missing"),
            "{name}: {:?}",
            missing_copy.violations
        );
    }
}

#[test]
fn raw_memory_rejects_bitwise_duplication_of_owned_strings() {
    let report = check(
        "unsafe fn bad(ptr: Ptr<string>) -> Result<string, UnsafeError> { unsafe std.interop.c.raw.read_unaligned(ptr) }",
    );
    assert!(
        codes(&report).contains(&"typeclass.obligation.missing"),
        "{:?}",
        report.violations
    );
}

#[test]
fn raw_memory_counts_require_uint() {
    let report = check(
        "unsafe fn bad<T>(src: Ptr<T>, dst: MutPtr<T>, count: int) -> Result<(), UnsafeError> where T: Copy { unsafe std.interop.c.raw.copy_to(src, dst, count) }",
    );
    assert!(
        codes(&report).contains(&"type.mismatch"),
        "{:?}",
        report.violations
    );
}
