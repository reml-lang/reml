//! Tests pretty-printing results, rejection behavior, and ownership.
use super::*;

pub(super) fn pretty_bridge_returns_managed_doc_and_printer_owners() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let doc_releases = TEXT_DOC_OWNER_RELEASES.load(Ordering::SeqCst);
    let printer_releases = TEXT_CST_PRINTER_OWNER_RELEASES.load(Ordering::SeqCst);

    let literal = Pretty_u002Etext(crate::parse::ffi::reml_string_t {
        data: "answer".as_ptr(),
        length: "answer".len() as i64,
    });
    let printer = Pretty_u002Ecst_printer();
    let node = store_cst_node_handle(crate::parse::CstNode::empty());
    let cst_doc = Pretty_u002Ecst_doc(printer, node);
    assert_eq!(
        unsafe { reml_get_type_tag(literal) },
        REML_TAG_FOREIGN_OWNER
    );
    assert_eq!(
        unsafe { reml_get_type_tag(printer) },
        REML_TAG_FOREIGN_OWNER
    );
    assert_eq!(
        unsafe { reml_get_type_tag(cst_doc) },
        REML_TAG_FOREIGN_OWNER
    );
    assert_eq!(
        unsafe { runtime_string_from_abi(Pretty_u002Erender(literal, 80)) },
        "answer"
    );

    unsafe {
        dec_ref(literal);
        dec_ref(cst_doc);
        dec_ref(printer);
        dec_ref(node);
    }
    assert_eq!(
        TEXT_DOC_OWNER_RELEASES.load(Ordering::SeqCst),
        doc_releases + 2
    );
    assert_eq!(
        TEXT_CST_PRINTER_OWNER_RELEASES.load(Ordering::SeqCst),
        printer_releases + 1
    );
}

pub(super) fn portable_text_test_only_fifth_checks_pretty_layout_and_borrowing() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let left = runtime_pretty_doc_owner(crate::text::text("a"));
    let right = runtime_pretty_doc_owner(crate::text::text("b"));
    let softline = reml_runtime_std_text_pretty_softline_v1();
    let tail = reml_runtime_std_text_pretty_concat_v1(softline, right);
    let nested = reml_runtime_std_text_pretty_nest_v1(2, tail);
    let joined = reml_runtime_std_text_pretty_concat_v1(left, nested);
    let grouped = reml_runtime_std_text_pretty_group_v1(joined);

    for value in [softline, tail, nested, joined, grouped] {
        assert_eq!(unsafe { reml_get_type_tag(value) }, REML_TAG_FOREIGN_OWNER);
    }
    let wide = reml_runtime_std_text_pretty_render_v1(grouped, 10);
    let narrow = reml_runtime_std_text_pretty_render_v1(grouped, 1);
    assert_eq!(unsafe { runtime_string_from_abi(wide) }, "a b");
    assert_eq!(unsafe { runtime_string_from_abi(narrow) }, "a\n  b");

    let line = reml_runtime_std_text_pretty_line_v1();
    let hard_tail = reml_runtime_std_text_pretty_concat_v1(line, right);
    let hard = reml_runtime_std_text_pretty_concat_v1(left, hard_tail);
    let rendered_hard = reml_runtime_std_text_pretty_render_v1(hard, 80);
    assert_eq!(unsafe { runtime_string_from_abi(rendered_hard) }, "a\nb");

    let printer = reml_runtime_std_text_pretty_cst_printer_v1();
    let node = store_cst_node_handle(crate::parse::CstNode::empty());
    let cst_doc = reml_runtime_std_text_pretty_cst_doc_v1(printer, node);
    let rendered_cst = reml_runtime_std_text_pretty_render_v1(cst_doc, 80);
    assert_eq!(unsafe { runtime_string_from_abi(rendered_cst) }, "");

    assert!(reml_runtime_std_text_pretty_concat_v1(printer, right).is_null());
    let invalid = reml_runtime_std_text_pretty_render_v1(printer, 80);
    assert!(invalid.data.is_null());
    assert_eq!(invalid.length, 0);

    unsafe {
        for value in [wide, narrow, rendered_hard, rendered_cst] {
            reml_string_release(value);
        }
        for value in [
            left, right, softline, tail, nested, joined, grouped, line, hard_tail, hard, printer,
            node, cst_doc,
        ] {
            dec_ref(value);
        }
    }
}

pub(super) fn pretty_bridge_rejects_mismatched_text_owners_without_reinterpreting_payloads() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let doc = Pretty_u002Etext(crate::parse::ffi::reml_string_t {
        data: "doc".as_ptr(),
        length: "doc".len() as i64,
    });
    let printer = Pretty_u002Ecst_printer();

    let rendered = Pretty_u002Erender(printer, 80);
    assert!(rendered.data.is_null());
    assert_eq!(rendered.length, 0);
    assert!(Pretty_u002Ecst_doc(doc, std::ptr::null_mut()).is_null());

    unsafe {
        dec_ref(doc);
        dec_ref(printer);
    }
}
