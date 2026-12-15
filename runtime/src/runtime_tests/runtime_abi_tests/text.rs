//! Tests text results, rejection behavior, and ownership.
use super::*;

pub(super) fn std_text_format_renders_basic_placeholder() {
    let answer = unsafe { super::super::reml_box_i64(42) };
    let mut args = [answer];
    let rendered = super::super::reml_runtime_std_text_format(
        crate::parse::ffi::reml_string_t {
            data: "answer={}".as_ptr(),
            length: "answer={}".len() as i64,
        },
        args.len() as i64,
        args.as_mut_ptr(),
    );
    let rendered = unsafe { super::super::runtime_string_from_abi(rendered) };
    assert_eq!(rendered, "answer=42");
}

pub(super) fn std_text_format_renders_numeric_specs_and_escaped_braces() {
    let count = unsafe { super::super::reml_box_i64(7) };
    let ratio = unsafe { super::super::reml_box_float(std::f64::consts::PI) };
    let mut args = [count, ratio];
    let rendered = super::super::reml_runtime_std_text_format(
        crate::parse::ffi::reml_string_t {
            data: "count={:04} ratio={:.2} {{ok}}".as_ptr(),
            length: "count={:04} ratio={:.2} {{ok}}".len() as i64,
        },
        args.len() as i64,
        args.as_mut_ptr(),
    );
    let rendered = unsafe { super::super::runtime_string_from_abi(rendered) };
    assert_eq!(rendered, "count=0007 ratio=3.14 {ok}");
}

pub(super) fn std_text_format_returns_error_string_on_argument_mismatch() {
    let rendered = super::super::reml_runtime_std_text_format(
        crate::parse::ffi::reml_string_t {
            data: "value={} {}".as_ptr(),
            length: "value={} {}".len() as i64,
        },
        0,
        std::ptr::null_mut(),
    );
    let rendered = unsafe { super::super::runtime_string_from_abi(rendered) };
    assert_eq!(rendered, "[format error]");
}

pub(super) fn text_pretty_render_bridge_preserves_literal_doc_text() {
    let doc = super::super::Pretty_u002Etext(crate::parse::ffi::reml_string_t {
        data: "answer".as_ptr(),
        length: "answer".len() as i64,
    });
    assert!(!doc.is_null(), "Pretty.text should produce a doc handle");

    let rendered = super::super::Pretty_u002Erender(doc, 80);
    let rendered = unsafe { super::super::runtime_string_from_abi(rendered) };
    assert_eq!(
        rendered, "answer",
        "Pretty.render should preserve literal doc text in the direct runtime owner"
    );
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(doc) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
    unsafe { super::super::dec_ref(doc) };
}

pub(super) fn text_doc_run_doctest_bridge_accepts_success_only_runner_lane() {
    let page = unsafe {
        Doc_u002Eextract(crate::parse::ffi::reml_string_t {
            data: "/// add\nfn add(a: Int, b: Int) -> Int { a + b }".as_ptr(),
            length: "/// add\nfn add(a: Int, b: Int) -> Int { a + b }".len() as i64,
        })
    };
    let page = decode_ok_payload(page);
    assert!(
        !page.is_null(),
        "Doc.extract should provide a page handle before run_doctest"
    );

    let result = unsafe { Doc_u002Erun_doctest(page) };
    let payload = decode_ok_payload(result);
    assert!(
        !payload.is_null(),
        "Doc.run_doctest success lane should return an Ok payload"
    );
}
