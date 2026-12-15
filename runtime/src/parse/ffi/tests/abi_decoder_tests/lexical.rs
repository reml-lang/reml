//! Existing lexical ABI outputs, rejection rules, and ownership.
use super::*;

pub(super) fn string_lit_decoder_returns_text_and_decodes_escapes() {
    assert_eq!(decode_string_literal_body("plain"), Ok("plain".into()));
    assert_eq!(
        decode_string_literal_body(r#"line\n\u{3042}"#),
        Ok("line\nあ".into())
    );
    assert!(decode_string_literal_body(r#"bad\q"#).is_err());
}

pub(super) fn take_and_raw_hash_reject_negative_counts_and_return_text_for_zero() {
    let config = RunConfig::default();
    assert_eq!(dedent_multiline_body("  a\n    b\n"), "a\n  b\n");

    for parser in [
        reml_std_parse_take_v1(-1),
        reml_std_parse_take_codepoints_v1(-1),
    ] {
        let parsed = run(
            &parser_from_ptr(parser).expect("invalid count parser"),
            "abc",
            &config,
        );
        assert!(parsed.value.is_none());
        reml_parse_parser_release(parser);
    }

    let zero = reml_std_parse_take_codepoints_v1(0);
    let parsed = run(&parser_from_ptr(zero).expect("zero parser"), "λ", &config);
    let value = parsed.value.expect("zero text result").ptr();
    assert_eq!(string_from_value(value).as_deref(), Some(""));
    unsafe { dec_ref(value) };
    reml_parse_parser_release(zero);

    let utf8 = reml_std_parse_take_v1(2);
    let parsed = run(&parser_from_ptr(utf8).expect("utf8 parser"), "é!", &config);
    let value = parsed.value.expect("utf8 text result").ptr();
    assert_eq!(string_from_value(value).as_deref(), Some("é"));
    unsafe { dec_ref(value) };
    reml_parse_parser_release(utf8);

    for level in [-1, 256] {
        let parser = reml_std_parse_string_raw_hash_v1(level);
        let parsed = run(
            &parser_from_ptr(parser).expect("invalid hash parser"),
            "r\"x\"",
            &config,
        );
        assert!(parsed.value.is_none());
        reml_parse_parser_release(parser);
    }

    let symbol_text = string_arg("+");
    let missing_space = reml_parse_symbol(std::ptr::null_mut(), &symbol_text);
    let parsed = run(
        &parser_from_ptr(missing_space).expect("missing space parser"),
        "+",
        &config,
    );
    assert!(parsed.value.is_none());
    reml_parse_parser_release(missing_space);
}

pub(super) fn string_decoder_keeps_legacy_empty_fallback_for_invalid_length() {
    let negative = reml_string_t {
        data: std::ptr::null(),
        length: -1,
    };
    assert_eq!(string_from_ptr(&negative), "");
}

pub(super) fn string_decoder_decodes_valid_utf8_through_common_adapter() {
    let value = "parse adapter";
    let input = reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    };
    assert_eq!(string_from_ptr(&input), value);
}

pub(super) fn explicit_parse_literal_routes_preserve_value_and_failure_semantics() {
    let char_parser = reml_parse_char('λ' as u32);
    let parsed = run(
        &parser_from_ptr(char_parser).expect("char parser"),
        "λx",
        &RunConfig::default(),
    );
    let value = parsed.value.expect("char result").ptr();
    assert_eq!(unsafe { reml_unbox_char(value) }, 'λ' as u32);
    unsafe { dec_ref(value) };
    assert!(run(
        &parser_from_ptr(char_parser).expect("char parser"),
        "x",
        &RunConfig::default(),
    )
    .value
    .is_none());

    let case_text = string_arg("Straße");
    let case_parser = reml_parse_string_case_insensitive(&case_text);
    let parsed = run(
        &parser_from_ptr(case_parser).expect("casefold parser"),
        "STRASSE!",
        &RunConfig::default(),
    );
    let value = parsed.value.expect("casefold result").ptr();
    assert_eq!(string_from_value(value).as_deref(), Some("STRASSE"));
    unsafe { dec_ref(value) };
    assert_eq!(runtime_nfkc_casefold("Straße"), "strasse");

    let composed_text = string_arg("é");
    let composed_parser = reml_parse_string_case_insensitive(&composed_text);
    let parsed = run(
        &parser_from_ptr(composed_parser).expect("composed casefold parser"),
        "e\u{301}!",
        &RunConfig::default(),
    );
    let value = parsed.value.expect("decomposed casefold result").ptr();
    assert_eq!(string_from_value(value).as_deref(), Some("e\u{301}"));
    unsafe { dec_ref(value) };
    reml_parse_parser_release(composed_parser);

    for (parser, input) in [
        (reml_parse_expect_keyword(&string_arg("let")), "let "),
        (reml_parse_expect_symbol(&string_arg("=>")), "=>x"),
    ] {
        assert!(run(
            &parser_from_ptr(parser).expect("exact unit parser"),
            input,
            &RunConfig::default(),
        )
        .value
        .is_some());
        assert!(run(
            &parser_from_ptr(parser).expect("exact unit parser"),
            "mismatch",
            &RunConfig::default(),
        )
        .value
        .is_none());
        reml_parse_parser_release(parser);
    }

    assert!(reml_parse_char(0x11_0000).is_null());
    reml_parse_parser_release(char_parser);
    reml_parse_parser_release(case_parser);
}

pub(super) fn one_of_and_none_of_return_scalars_and_map_rejects_invalid_callbacks() {
    let included = string_arg("λa");
    let one_of = reml_std_parse_one_of_v1(&included);
    let parsed = run(
        &parser_from_ptr(one_of).expect("one_of parser"),
        "λx",
        &RunConfig::default(),
    );
    let value = parsed.value.expect("included unicode scalar").ptr();
    assert_eq!(unsafe { reml_unbox_char(value) }, 'λ' as u32);
    unsafe { dec_ref(value) };
    assert!(run(
        &parser_from_ptr(one_of).expect("one_of parser"),
        "zx",
        &RunConfig::default(),
    )
    .value
    .is_none());

    let excluded = string_arg("ab");
    let parser = reml_std_parse_none_of_v1(&excluded);
    let parsed = run(
        &parser_from_ptr(parser).expect("none_of parser"),
        "λx",
        &RunConfig::default(),
    );
    let value = parsed.value.expect("unicode scalar").ptr();
    assert_eq!(unsafe { reml_unbox_char(value) }, 'λ' as u32);
    unsafe { dec_ref(value) };
    assert!(run(
        &parser_from_ptr(parser).expect("none_of parser"),
        "ax",
        &RunConfig::default(),
    )
    .value
    .is_none());
    assert!(run(
        &parser_from_ptr(parser).expect("none_of parser"),
        "",
        &RunConfig::default(),
    )
    .value
    .is_none());

    assert!(reml_parse_map(parser, std::ptr::null_mut()).is_null());
    let not_closure = unsafe { reml_box_i64(1) };
    assert!(reml_parse_map(parser, not_closure).is_null());
    unsafe { dec_ref(not_closure) };

    P50_PARSE_MAP_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let callback = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            p50_parse_map_identity as *mut std::ffi::c_void,
        )
    };
    let mapped = reml_parse_map(parser, callback);
    assert!(!mapped.is_null());
    unsafe { dec_ref(callback) };

    let parsed = run(
        &parser_from_ptr(mapped).expect("mapped parser"),
        "λx",
        &RunConfig::default(),
    );
    let value = parsed.value.expect("mapped unicode scalar").ptr();
    assert_eq!(unsafe { reml_unbox_char(value) }, 'λ' as u32);
    assert_eq!(
        P50_PARSE_MAP_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    unsafe { dec_ref(value) };
    assert!(run(
        &parser_from_ptr(mapped).expect("mapped parser"),
        "ax",
        &RunConfig::default(),
    )
    .value
    .is_none());
    assert_eq!(
        P50_PARSE_MAP_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    reml_parse_parser_release(mapped);
    reml_parse_parser_release(parser);
    reml_parse_parser_release(one_of);
}

pub(super) fn peek_returns_unconsumed_unicode_scalar_and_none_at_eof() {
    let parser_ptr = reml_std_parse_peek_v1();
    let parser = parser_from_ptr(parser_ptr).expect("peek parser");

    let present = run(&parser, "éx", &RunConfig::default());
    let present_value = present.value.expect("peek Some");
    assert_eq!(unsafe { reml_unbox_char(present_value.0) }, 'é' as u32);
    let present_span = present.span.expect("peek span");
    assert_eq!(present_span.start.byte, 0);
    assert_eq!(present_span.end.byte, 0);
    unsafe { dec_ref(present_value.0) };

    let absent = run(&parser, "", &RunConfig::default());
    let absent_value = absent.value.expect("peek None sentinel");
    assert!(reml_option_is_none_value(absent_value.0));
    unsafe { dec_ref(absent_value.0) };

    reml_parse_parser_release(parser_ptr);
}
