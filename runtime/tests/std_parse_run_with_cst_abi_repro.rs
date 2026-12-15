use std::ffi::c_void;
use std::ffi::CString;

use reml_runtime::parse_ffi::{
    reml_parse_parser_release, reml_parse_run, reml_parse_run_config_default,
    reml_parse_run_with_cst, reml_std_parse_int10_v1, reml_string_t,
};

const REML_TAG_RECORD: u32 = 6;
const REML_TAG_FOREIGN_OWNER: u32 = 16;

unsafe extern "C" {
    fn dec_ref(ptr: *mut c_void);
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    fn reml_field_access(target: *mut c_void, field: *const i8) -> *mut c_void;
    fn reml_parse_green_cst_release_v1(value: *mut c_void) -> bool;
}

fn reml_str(text: &str) -> (CString, reml_string_t) {
    let owned = CString::new(text).expect("string should not contain NUL");
    let value = reml_string_t {
        data: owned.as_ptr() as *const u8,
        length: text.len() as i64,
    };
    (owned, value)
}

#[test]
fn std_parse_run_abi_baseline_returns_string_payload() {
    let parser = reml_std_parse_int10_v1();
    assert!(!parser.is_null(), "int10 parser should be created");

    let (_input_owned, input) = reml_str("42");
    let config = reml_parse_run_config_default();
    let result = reml_parse_run(parser, &input, config);

    assert!(
        !result.value.is_null(),
        "Parse.run baseline should produce a payload"
    );
    assert!(
        result.diagnostics.is_null(),
        "baseline should not emit diagnostics"
    );

    reml_parse_parser_release(parser);
}

#[test]
fn std_parse_run_with_cst_abi_repro_compares_against_parse_run_baseline() {
    let parser = reml_std_parse_int10_v1();
    assert!(!parser.is_null(), "int10 parser should be created");

    let (_input_owned, input) = reml_str("42");
    let config = reml_parse_run_config_default();

    let baseline = reml_parse_run(parser, &input, config);
    assert!(
        !baseline.value.is_null(),
        "Parse.run baseline should succeed"
    );
    assert!(baseline.diagnostics.is_null());
    eprintln!(
        "[abi-repro] Parse.run value={:?} tag={}",
        baseline.value,
        unsafe { reml_get_type_tag(baseline.value) }
    );

    eprintln!("[abi-repro] calling reml_parse_run_with_cst");
    let cst = reml_parse_run_with_cst(parser, &input, config);
    eprintln!(
        "[abi-repro] Parse.run_with_cst value={:?} diagnostics={:?}",
        cst.value, cst.diagnostics
    );

    assert!(
        !cst.value.is_null(),
        "run_with_cst should produce a CstOutput payload"
    );
    assert!(
        cst.diagnostics.is_null(),
        "run_with_cst should not emit diagnostics on the baseline case"
    );
    assert_eq!(
        unsafe { reml_get_type_tag(cst.value) },
        REML_TAG_RECORD,
        "run_with_cst payload should differ from Parse.run and become record-like"
    );

    let ast = unsafe { reml_field_access(cst.value, c"0".as_ptr()) };
    let cst_field = unsafe { reml_field_access(cst.value, c"1".as_ptr()) };
    assert!(!ast.is_null(), "cst output should keep an ast field");
    eprintln!(
        "[abi-repro] Parse.run_with_cst ast field={:?} tag={}",
        ast,
        unsafe { reml_get_type_tag(ast) }
    );
    assert!(
        !cst_field.is_null(),
        "cst output should keep a cst field once the ABI gap is fixed"
    );
    assert_eq!(
        unsafe { reml_get_type_tag(cst_field) },
        REML_TAG_FOREIGN_OWNER,
        "CstNode must participate in ordinary Reml reference counting"
    );
    assert!(unsafe { reml_parse_green_cst_release_v1(cst_field) });
    assert!(!unsafe { reml_parse_green_cst_release_v1(cst_field) });

    unsafe {
        dec_ref(baseline.value);
        dec_ref(cst.value);
    }
    reml_parse_parser_release(parser);
}

#[test]
fn dropping_cst_output_releases_the_node_owner() {
    let parser = reml_std_parse_int10_v1();
    let (_input_owned, input) = reml_str("42");
    let config = reml_parse_run_config_default();
    let result = reml_parse_run_with_cst(parser, &input, config);
    assert!(!result.value.is_null());
    let cst_field = unsafe { reml_field_access(result.value, c"cst".as_ptr()) };
    assert_eq!(
        unsafe { reml_get_type_tag(cst_field) },
        REML_TAG_FOREIGN_OWNER
    );

    // Dropping the record recursively releases its foreign owner without an explicit green tree release.
    unsafe { dec_ref(result.value) };
    reml_parse_parser_release(parser);
}
