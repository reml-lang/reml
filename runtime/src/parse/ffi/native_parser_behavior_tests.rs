//! Tests native parser constructors with explicit values, end positions, and rejections.
use super::*;
use crate::parse::combinator::{ParseState, Reply};

unsafe extern "C" fn is_digit(_: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void {
    assert_eq!(argc, 1);
    let value = unsafe { reml_unbox_char(*argv) };
    unsafe { reml_box_bool(u8::from((48..58).contains(&value))) }
}

/// Runs a native parser and returns its text form and the consumed byte count, or the message.
fn run(parser: *mut reml_parse_parser_t, source: &str) -> Result<(String, usize), String> {
    let decoded = parser_from_ptr(parser).expect("parser");
    let mut state = ParseState::new(source, Default::default());
    let outcome = match decoded.parse(&mut state) {
        Reply::Ok { value, rest, .. } => {
            let text = format!("{value:?}");
            if value.ptr() != unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
            Ok((text, rest.byte_offset()))
        }
        Reply::Err { error, .. } => Err(error.message),
    };
    drop(decoded);
    reml_parse_parser_release(parser);
    outcome
}

#[test]
fn string_literals_decode_each_form_and_reject_missing_terminators() {
    for (parser, source, text, end) in [
        (reml_std_parse_string_lit_v1(), r#""a\n雪"x"#, "a\n雪", 8),
        (reml_std_parse_string_raw_v1(), r#"r"a\n"x"#, r"a\n", 6),
        (
            reml_std_parse_string_raw_hash_v1(1),
            r##"r#"a"b"#x"##,
            r#"a"b"#,
            8,
        ),
        (
            reml_std_parse_string_multiline_v1(false),
            "\"\"\"a\nb\"\"\"x",
            "a\nb",
            9,
        ),
    ] {
        let (value, offset) = run(parser, source).unwrap_or_else(|error| panic!("{error}"));
        assert!(
            value.contains(text) || value.contains(&text.escape_debug().to_string()),
            "{value}"
        );
        assert_eq!(offset, end, "{source}");
    }
    for (parser, source) in [
        (reml_std_parse_string_lit_v1(), "\"a"),
        (reml_std_parse_string_lit_v1(), "\"a\nb\""),
        (reml_std_parse_string_raw_v1(), "r\"a"),
        (reml_std_parse_string_raw_hash_v1(1), "r#\"a\""),
        (reml_std_parse_string_multiline_v1(false), "\"\"\"a\""),
        (reml_std_parse_string_lit_v1(), "a"),
    ] {
        assert!(run(parser, source).is_err(), "{source}");
    }
}

#[test]
fn predicate_parsers_consume_the_matching_prefix() {
    let closure = unsafe { reml_closure_new(std::ptr::null_mut(), is_digit as *mut c_void) };
    let end = |parser, source| run(parser, source).map(|(_, end)| end).ok();
    assert_eq!(end(reml_std_parse_satisfy_v1(closure), "12a"), Some(1));
    assert_eq!(end(reml_std_parse_satisfy_v1(closure), "a"), None);
    assert_eq!(end(reml_std_parse_take_while_v1(closure), "12a"), Some(2));
    assert_eq!(end(reml_std_parse_take_while_v1(closure), "a"), Some(0));
    assert_eq!(end(reml_std_parse_take_while1_v1(closure), "12a"), Some(2));
    assert_eq!(end(reml_std_parse_take_while1_v1(closure), "a"), None);
    unsafe { dec_ref(closure) };
    assert!(reml_std_parse_satisfy_v1(std::ptr::null_mut()).is_null());
}

#[test]
fn till_and_unicode_parsers_stop_at_the_expected_position() {
    let text = |value: &str| reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    };
    let till = || {
        let end = reml_std_parse_string_v1(&text(";"));
        let parser = reml_std_parse_till_v1(end);
        reml_parse_parser_release(end);
        parser
    };
    assert_eq!(run(till(), "雪b;c").unwrap().1, 4);
    assert_eq!(run(till(), ";").unwrap().1, 0);
    assert_eq!(run(till(), "ab").unwrap_err(), "till: 終端が見つかりません");
    let han = || reml_std_parse_unicode_script_v1(&text("Han"));
    assert_eq!(run(han(), "雪a").unwrap().1, 3);
    assert!(run(han(), "a").is_err());
}

#[test]
fn values_compare_and_print_by_structure() {
    let array = |values: &[i64]| {
        let mut items: Vec<_> = values
            .iter()
            .map(|value| unsafe { reml_box_i64(*value) })
            .collect();
        let tuple = unsafe { reml_tuple_from(items.len() as i64, items.as_mut_ptr()) };
        for item in items {
            unsafe { dec_ref(item) };
        }
        ParseValue(tuple)
    };
    let (a, b, c) = (array(&[1, 2]), array(&[1, 2]), array(&[1, 3]));
    assert!(a == b);
    assert!(a != c);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    assert_ne!(format!("{a:?}"), format!("{c:?}"));
    for value in [a, b, c] {
        unsafe { dec_ref(value.ptr()) };
    }
}
