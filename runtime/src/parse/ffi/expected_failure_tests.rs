//! Compares rejection priority, expected items, diagnostic offsets, and owned captures with the original failure parser.
use super::*;
pub extern "C" fn before_reml_parse_fail_with_expectations(
    message: *const reml_string_t,
    expected: *mut c_void,
    unexpected: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let message = string_from_ptr(message);
    let expected = match string_list_from_value(expected) {
        Ok(expected) => expected,
        Err(_) => return std::ptr::null_mut(),
    };
    let unexpected = string_from_ptr(unexpected);
    let parser = Parser::new(move |state| {
        let mut error = ParseError::new(message.clone(), state.input().position())
            .with_code("parse.expected")
            .with_expected_tokens(expected.clone());
        error.extensions.insert(
            "parser.syntax.unexpected".into(),
            Value::String(unexpected.clone()),
        );
        Reply::Err {
            error,
            consumed: false,
            committed: false,
        }
    });
    parser_into_ptr(parser)
}
use super::super::{
    box_string_from_str, dec_ref, list_push_back_owned_local, parse_error_ref_from_ptr,
    parser_from_ptr, reml_box_bool, reml_parse_parser_release, reml_parse_result_release,
    reml_parse_run, List_u002Eempty,
};
use crate::run_config::RunConfig;
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
fn expected_list(values: &[&str]) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        let value = box_string_from_str(value).ptr();
        list = unsafe { list_push_back_owned_local(list, value) };
        unsafe { dec_ref(value) };
    }
    list
}
#[test]
fn expected_failure_preserves_diagnostics_utf8_positions_and_clone_ownership() {
    for values in [&[][..], &["a"][..], &["あ", "a", "あ"][..]] {
        let expected = expected_list(values);
        let text = "unexpected あ".to_owned();
        for message in [std::ptr::null(), &arg(""), &arg("expected failure")] {
            let a = before_reml_parse_fail_with_expectations(message, expected, &arg(&text));
            let b = reml_parse_fail_with_expectations(message, expected, &arg(&text));
            assert!(super::super::runtime_plan_from_ptr(a).is_none());
            assert!(super::super::runtime_plan_from_ptr(b).is_none());
            let parsers = [parser_from_ptr(a).unwrap(), parser_from_ptr(b).unwrap()];
            for input in ["", "x", "あ", "\nあ\r\n"] {
                for offset in input
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(input.len()))
                {
                    let replies = parsers.each_ref().map(|p| {
                        let mut state = ParseState::new(input, RunConfig::default());
                        state.set_input(state.input().advance(offset));
                        let reply = p.parse(&mut state);
                        (
                            format!("{reply:?}"),
                            state.input().position(),
                            format!("{:?}", state.take_diagnostics()),
                            state.recovered,
                            state.memo.len(),
                        )
                    });
                    assert_eq!(replies[0], replies[1]);
                }
                let native = [a, b].map(|p| {
                    let r = reml_parse_run(p, &arg(input), std::ptr::null());
                    assert!(r.value.is_null());
                    let shown = format!("{:?}", parse_error_ref_from_ptr(r.diagnostics.cast()));
                    assert!(reml_parse_result_release(r));
                    shown
                });
                assert_eq!(native[0], native[1]);
            }
            drop(parsers);
            reml_parse_parser_release(a);
            reml_parse_parser_release(b);
        }
        unsafe { dec_ref(expected) };
    }
}
#[test]
fn invalid_expected_is_rejected_without_reading_unexpected() {
    let invalid = unsafe { reml_box_bool(1) };
    let unreadable = std::ptr::dangling::<reml_string_t>();
    assert!(before_reml_parse_fail_with_expectations(&arg("m"), invalid, unreadable).is_null());
    assert!(reml_parse_fail_with_expectations(&arg("m"), invalid, unreadable).is_null());
    unsafe { dec_ref(invalid) };
}
#[test]
fn failure_diagnostic_owns_snapshot_after_all_three_inputs_are_released() {
    let message = "owned message".to_owned();
    let unexpected = "owned unexpected".to_owned();
    let expected = expected_list(&["owned expected"]);
    let parsers = [
        before_reml_parse_fail_with_expectations(&arg(&message), expected, &arg(&unexpected)),
        reml_parse_fail_with_expectations(&arg(&message), expected, &arg(&unexpected)),
    ];
    drop(message);
    drop(unexpected);
    unsafe { dec_ref(expected) };
    let results = parsers.map(|p| reml_parse_run(p, &arg("あ"), std::ptr::null()));
    for p in parsers {
        reml_parse_parser_release(p);
    }
    let shown = results.map(|r| {
        let s = format!("{:?}", parse_error_ref_from_ptr(r.diagnostics.cast()));
        assert!(reml_parse_result_release(r));
        s
    });
    assert_eq!(shown[0], shown[1]);
    assert!(shown[0].contains("owned message"));
    assert!(shown[0].contains("owned expected"));
    assert!(shown[0].contains("owned unexpected"));
}
