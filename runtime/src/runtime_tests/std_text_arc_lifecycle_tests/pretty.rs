//! Tests pretty-printing results, rejection behavior, and ownership.
use super::*;

#[test]
fn pretty_bridge_returns_managed_doc_owners() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let doc_releases = TEXT_DOC_OWNER_RELEASES.load(Ordering::SeqCst);

    let literal = Pretty_u002Etext(crate::parse::ffi::reml_string_t {
        data: "answer".as_ptr(),
        length: "answer".len() as i64,
    });
    assert_eq!(
        unsafe { reml_get_type_tag(literal) },
        REML_TAG_FOREIGN_OWNER
    );
    assert_eq!(
        unsafe { runtime_string_from_abi(Pretty_u002Erender(literal, 80)) },
        "answer"
    );

    unsafe { dec_ref(literal) };
    assert_eq!(
        TEXT_DOC_OWNER_RELEASES.load(Ordering::SeqCst),
        doc_releases + 1
    );
}

#[test]
fn portable_text_test_only_fifth_checks_pretty_layout_and_borrowing() {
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

    let other = runtime_text_locale_owner(crate::text::LocaleId::parse("ja-JP").expect("locale"));
    assert!(reml_runtime_std_text_pretty_concat_v1(other, right).is_null());
    let invalid = reml_runtime_std_text_pretty_render_v1(other, 80);
    assert!(invalid.data.is_null());
    assert_eq!(invalid.length, 0);

    unsafe {
        for value in [wide, narrow, rendered_hard] {
            reml_string_release(value);
        }
        for value in [
            left, right, softline, tail, nested, joined, grouped, line, hard_tail, hard, other,
        ] {
            dec_ref(value);
        }
    }
}

#[test]
fn pretty_bridge_rejects_mismatched_text_owners_without_reinterpreting_payloads() {
    let _guard = TEXT_OWNER_TEST_LOCK.lock().expect("text owner test lock");
    let other = runtime_text_locale_owner(crate::text::LocaleId::parse("ja-JP").expect("locale"));

    let rendered = Pretty_u002Erender(other, 80);
    assert!(rendered.data.is_null());
    assert_eq!(rendered.length, 0);

    unsafe { dec_ref(other) };
}
