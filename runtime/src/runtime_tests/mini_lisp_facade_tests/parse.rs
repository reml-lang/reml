//! Tests parser results, rejection behavior, and ownership.
use super::*;

pub(super) fn text_and_parse_facades_cover_mini_lisp_inputs() {
    #[repr(C)]
    struct RuntimeRecord {
        field_count: i64,
        values: *mut *mut c_void,
    }

    let tokens = reml_runtime_std_text_split_whitespace(reml_test_str("  +  40\t2\n"));
    assert_eq!(
        unsafe { collect_string_list(tokens) },
        vec!["+".to_string(), "40".to_string(), "2".to_string()]
    );

    assert!(reml_runtime_std_text_is_empty(reml_test_str("")));

    let parsed = reml_runtime_std_parse_parse_f64(reml_test_str("42.0"));
    assert!(unsafe { reml_is_ctor_Ok(parsed) });
    let payload = unsafe { reml_ctor_payload_Ok(parsed) };
    assert_eq!(unsafe { reml_unbox_float(payload) }, 42.0);
    unsafe { dec_ref(parsed) };

    for invalid in ["NaN", "inf", "-inf"] {
        let result = reml_runtime_std_parse_parse_f64(reml_test_str(invalid));
        assert!(unsafe { reml_is_ctor_Err(result) }, "{invalid}");
        let error = unsafe { &*reml_ctor_payload_Err(result).cast::<RuntimeRecord>() };
        assert_eq!(error.field_count, 3, "{invalid}");
        let fields = unsafe { std::slice::from_raw_parts(error.values, 3) };
        assert_eq!(unsafe { reml_unbox_i64(fields[2]) }, 0, "{invalid}");
        assert_eq!(
            unsafe { reml_unbox_i64(fields[0]) },
            i64::from(invalid.as_bytes()[0]),
            "{invalid}"
        );
        unsafe { dec_ref(result) };
    }
}

pub(super) fn std_parse_many_returns_list_compatible_value() {
    let sc = crate::parse::ffi::reml_std_parse_whitespace_v1();
    let identifier = crate::parse::ffi::reml_std_parse_identifier_v1();
    let lexeme = crate::parse::ffi::reml_parse_lexeme(sc, identifier);
    let parser = crate::parse::ffi::reml_parse_many(lexeme);
    assert!(!parser.is_null());

    let input = reml_test_str("alpha beta");
    let result = crate::parse::ffi::reml_parse_run(
        parser,
        &input as *const crate::parse::ffi::reml_string_t,
        std::ptr::null(),
    );
    assert!(!result.value.is_null());

    let values = unsafe { collect_string_list(result.value) };
    assert_eq!(values, vec!["alpha".to_string(), "beta".to_string()]);

    crate::parse::ffi::reml_parse_parser_release(sc);
    crate::parse::ffi::reml_parse_parser_release(identifier);
    crate::parse::ffi::reml_parse_parser_release(lexeme);
    crate::parse::ffi::reml_parse_parser_release(parser);
}

pub(super) fn std_parse_run_value_survives_list_pop_front_for_mini_lisp_tokens() {
    let spaces = crate::parse::ffi::reml_std_parse_whitespace_v1();
    let sc = crate::parse::ffi::reml_std_parse_skip_many_v1(spaces);

    let lparen = crate::parse::ffi::reml_parse_symbol(sc, &reml_test_str("("));
    let rparen = crate::parse::ffi::reml_parse_symbol(sc, &reml_test_str(")"));
    let plus = crate::parse::ffi::reml_parse_symbol(sc, &reml_test_str("+"));
    let minus = crate::parse::ffi::reml_parse_symbol(sc, &reml_test_str("-"));
    let star = crate::parse::ffi::reml_parse_symbol(sc, &reml_test_str("*"));
    let slash = crate::parse::ffi::reml_parse_symbol(sc, &reml_test_str("/"));
    let int10 = crate::parse::ffi::reml_std_parse_int10_v1();
    let number = crate::parse::ffi::reml_parse_lexeme(sc, int10);
    let identifier = crate::parse::ffi::reml_std_parse_identifier_v1();
    let ident = crate::parse::ffi::reml_parse_lexeme(sc, identifier);

    let mut raw = crate::parse::ffi::reml_parse_or(lparen, rparen);
    raw = crate::parse::ffi::reml_parse_or(raw, plus);
    raw = crate::parse::ffi::reml_parse_or(raw, minus);
    raw = crate::parse::ffi::reml_parse_or(raw, star);
    raw = crate::parse::ffi::reml_parse_or(raw, slash);
    raw = crate::parse::ffi::reml_parse_or(raw, number);
    raw = crate::parse::ffi::reml_parse_or(raw, ident);

    let many = crate::parse::ffi::reml_parse_many(raw);
    let eof = crate::parse::ffi::reml_parse_eof();
    let body = crate::parse::ffi::reml_parse_skip_r(many, eof);
    let token_stream = crate::parse::ffi::reml_parse_skip_l(sc, body);
    let parser = crate::parse::ffi::reml_parse_rule(&reml_test_str("lisp.tokens"), token_stream);

    let input = reml_test_str("(+ 40 2)");
    let result = crate::parse::ffi::reml_parse_run(
        parser,
        &input as *const crate::parse::ffi::reml_string_t,
        std::ptr::null(),
    );
    assert!(!result.value.is_null());

    let popped = reml_runtime_list_pop_front(result.value);
    assert!(!popped.is_null());
    let tail = unsafe { reml_tuple_get(popped, 1) };
    assert_eq!(unsafe { runtime_collect_ptr_list(result.value) }.len(), 5);
    assert_eq!(unsafe { runtime_collect_ptr_list(tail) }.len(), 4);

    crate::parse::ffi::reml_parse_parser_release(spaces);
    crate::parse::ffi::reml_parse_parser_release(sc);
    crate::parse::ffi::reml_parse_parser_release(lparen);
    crate::parse::ffi::reml_parse_parser_release(rparen);
    crate::parse::ffi::reml_parse_parser_release(plus);
    crate::parse::ffi::reml_parse_parser_release(minus);
    crate::parse::ffi::reml_parse_parser_release(star);
    crate::parse::ffi::reml_parse_parser_release(slash);
    crate::parse::ffi::reml_parse_parser_release(int10);
    crate::parse::ffi::reml_parse_parser_release(number);
    crate::parse::ffi::reml_parse_parser_release(identifier);
    crate::parse::ffi::reml_parse_parser_release(ident);
    crate::parse::ffi::reml_parse_parser_release(raw);
    crate::parse::ffi::reml_parse_parser_release(many);
    crate::parse::ffi::reml_parse_parser_release(eof);
    crate::parse::ffi::reml_parse_parser_release(body);
    crate::parse::ffi::reml_parse_parser_release(token_stream);
    crate::parse::ffi::reml_parse_parser_release(parser);
}
