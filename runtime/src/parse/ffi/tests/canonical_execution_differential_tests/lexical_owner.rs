//! Existing lexical outputs, rejection cases, and ownership.
use super::*;

fn run_prefix(
    parser: *mut super::super::reml_parse_parser_t,
    input: &str,
) -> super::super::reml_parse_result_t {
    super::super::partial_runner::run_partial_success(parser, &string_arg(input), std::ptr::null())
}

pub(super) fn p50_parse_test_only_006_preserves_commit_lexical_and_callback_ownership() {
    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
    ) -> super::super::reml_parse_result_t {
        super::super::reml_parse_run(parser, &string_arg(input), std::ptr::null())
    }

    let cut_source = reml_std_parse_string_v1(&string_arg("a"));
    let cut = super::super::reml_parse_cut(cut_source);
    let fallback = reml_std_parse_string_v1(&string_arg("b"));
    let committed_choice = super::super::reml_parse_or(cut, fallback);
    let committed = run_text(committed_choice, "b");
    assert!(
        committed.value.is_null(),
        "cut failure must suppress fallback"
    );
    assert!(super::super::reml_parse_result_release(committed));

    let attempted_cut = super::super::reml_parse_attempt(cut);
    let attempted_choice = super::super::reml_parse_or(attempted_cut, fallback);
    let still_committed = run_text(attempted_choice, "b");
    assert!(
        still_committed.value.is_null(),
        "attempt must not erase committed failure"
    );
    assert!(super::super::reml_parse_result_release(still_committed));

    let commit = super::super::reml_parse_cut_here();
    let expected_a = reml_std_parse_string_v1(&string_arg("a"));
    let committed_sequence = super::super::reml_parse_skip_l(commit, expected_a);
    let cut_here_fallback = reml_std_parse_string_v1(&string_arg("b"));
    let cut_here_choice = super::super::reml_parse_or(committed_sequence, cut_here_fallback);
    let cut_here_failure = run_text(cut_here_choice, "b");
    assert!(cut_here_failure.value.is_null());
    assert!(super::super::reml_parse_result_release(cut_here_failure));

    let open = reml_std_parse_string_v1(&string_arg("("));
    let body = reml_std_parse_string_v1(&string_arg("body"));
    let close = reml_std_parse_string_v1(&string_arg(")"));
    let delimited = super::super::reml_parse_delimited(open, body, close);
    for parser in [open, body, close] {
        reml_parse_parser_release(parser);
    }
    let delimited_result = run_text(delimited, "(body)");
    assert_eq!(
        string_from_value(delimited_result.value),
        Some("body".into())
    );
    assert!(super::super::reml_parse_result_release(delimited_result));

    let failing = reml_std_parse_string_v1(&string_arg("expected"));
    let failed_result = run_text(failing, "actual");
    let message = super::super::reml_parse_diagnostics_first_message(failed_result);
    assert!(super::super::reml_parse_result_release(failed_result));
    let message_text = super::super::string_from_ptr_checked(&message).expect("owned message");
    assert!(message_text.contains("expected"), "{message_text}");
    assert!(super::super::reml_parse_string_release(message));

    let success_source = reml_std_parse_string_v1(&string_arg("ok"));
    let success_result = run_text(success_source, "ok");
    let empty_message = super::super::reml_parse_diagnostics_first_message(success_result);
    assert!(super::super::reml_parse_result_release(success_result));
    assert_eq!(
        super::super::string_from_ptr_checked(&empty_message),
        Ok(String::new())
    );
    assert!(super::super::reml_parse_string_release(empty_message));

    let builder = unsafe {
        super::super::reml_closure_new(
            std::ptr::null_mut(),
            p50_do_build_callback as *mut std::ffi::c_void,
        )
    };
    P50_DO_BUILD_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let do_parser = super::super::reml_parse_do_notation(builder);
    unsafe { dec_ref(builder) };
    for _ in 0..2 {
        let result = run_text(do_parser, "done");
        assert_eq!(string_from_value(result.value), Some("done".into()));
        assert!(super::super::reml_parse_result_release(result));
    }
    assert_eq!(
        P50_DO_BUILD_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        2
    );
    assert!(super::super::reml_parse_do_notation(std::ptr::null_mut()).is_null());

    let eof = super::super::reml_parse_eof();
    let eof_ok = run_text(eof, "");
    assert!(!eof_ok.value.is_null());
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(eof_ok.value) },
        super::super::REML_TAG_RECORD
    );
    assert_eq!(super::super::record_field_count(eof_ok.value), 0);
    assert!(super::super::reml_parse_result_release(eof_ok));
    let eof_failure = run_text(eof, "x");
    assert!(eof_failure.value.is_null());
    assert!(super::super::reml_parse_result_release(eof_failure));

    let eol = super::super::reml_std_parse_eol_v1();
    for ending in ["\n", "\r\n"] {
        let result = run_prefix(eol, ending);
        assert!(!result.value.is_null(), "{ending:?}");
        assert!(super::super::reml_parse_result_release(result));
    }
    let eol_failure = run_text(eol, "x");
    assert!(eol_failure.value.is_null());
    assert!(super::super::reml_parse_result_release(eol_failure));

    let keyword = super::super::reml_parse_expect_keyword(&string_arg("let"));
    let keyword_ok = run_prefix(keyword, "let ");
    assert!(!keyword_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(keyword_ok));
    let keyword_failure = run_text(keyword, "lex");
    assert!(keyword_failure.value.is_null());
    assert!(super::super::reml_parse_result_release(keyword_failure));
    let empty_keyword = super::super::reml_parse_expect_keyword(&string_arg(""));
    let empty_keyword_ok = run_prefix(empty_keyword, "x");
    assert!(!empty_keyword_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(empty_keyword_ok));

    for parser in [
        cut_source,
        cut,
        fallback,
        committed_choice,
        attempted_cut,
        attempted_choice,
        commit,
        expected_a,
        committed_sequence,
        cut_here_fallback,
        cut_here_choice,
        delimited,
        failing,
        success_source,
        do_parser,
        eof,
        eol,
        keyword,
        empty_keyword,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_007_preserves_failure_unicode_and_lexical_ownership() {
    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
    ) -> super::super::reml_parse_result_t {
        super::super::reml_parse_run(parser, &string_arg(input), std::ptr::null())
    }

    let symbol = super::super::reml_parse_expect_symbol(&string_arg("=>"));
    let symbol_ok = run_prefix(symbol, "=>x");
    assert!(!symbol_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(symbol_ok));
    let symbol_failure = run_text(symbol, "=x");
    assert!(symbol_failure.value.is_null());
    let symbol_error = super::super::parse_error_ref_from_ptr(symbol_failure.diagnostics.cast())
        .expect("symbol diagnostic");
    assert_eq!(symbol_error.position.byte, 0);
    assert_eq!(symbol_error.expected_tokens, ["symbol `=>`"]);
    assert!(super::super::reml_parse_result_release(symbol_failure));
    let empty_symbol = super::super::reml_parse_expect_symbol(&string_arg(""));
    let empty_symbol_ok = run_prefix(empty_symbol, "x");
    assert!(!empty_symbol_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(empty_symbol_ok));

    let fail = super::super::reml_parse_fail(&string_arg("always failed"));
    let failed = run_text(fail, "input");
    let failed_error =
        super::super::parse_error_ref_from_ptr(failed.diagnostics.cast()).expect("fail diagnostic");
    assert_eq!(failed_error.message, "always failed");
    assert_eq!(failed_error.position.byte, 0);
    assert!(super::super::reml_parse_result_release(failed));

    let source_error = super::super::parse_error_into_ptr(
        super::super::ParseError::new(
            "borrowed error",
            super::super::InputPosition {
                byte: 7,
                line: 2,
                column: 3,
            },
        )
        .with_code("parse.borrowed")
        .with_expected_tokens(["item"]),
    );
    let fail_error = super::super::reml_parse_fail_error(source_error);
    assert!(!fail_error.is_null());
    assert_eq!(
        super::super::error_ownership::owner_count(source_error as usize),
        Some(1),
        "constructor must not consume the borrowed ParseError owner"
    );
    super::super::reml_parse_error_release(source_error);
    let copied_failure = run_text(fail_error, "input");
    let copied_error = super::super::parse_error_ref_from_ptr(copied_failure.diagnostics.cast())
        .expect("copied fail_error diagnostic");
    assert_eq!(copied_error.message, "borrowed error");
    assert_eq!(copied_error.position.byte, 7);
    assert_eq!(copied_error.expected_tokens, ["item"]);
    assert_eq!(copied_error.code, Some("parse.borrowed"));
    assert!(super::super::reml_parse_result_release(copied_failure));

    let first = box_string_from_str("integer");
    let second = box_string_from_str("float");
    let expected = unsafe {
        let list = super::super::List_u002Eempty();
        let list = super::super::List_u002Epush_back(list, first.ptr());
        super::super::List_u002Epush_back(list, second.ptr())
    };
    let fail_expected = super::super::reml_parse_fail_with_expectations(
        &string_arg("number required"),
        expected,
        &string_arg("word"),
    );
    unsafe { dec_ref(expected) };
    let expected_failure = run_text(fail_expected, "word");
    let expected_error =
        super::super::parse_error_ref_from_ptr(expected_failure.diagnostics.cast())
            .expect("expectation diagnostic");
    assert_eq!(expected_error.message, "number required");
    assert_eq!(expected_error.expected_tokens, ["integer", "float"]);
    assert_eq!(
        expected_error.extensions["parser.syntax.unexpected"],
        "word"
    );
    assert_eq!(expected_error.position.byte, 0);
    assert!(super::super::reml_parse_result_release(expected_failure));

    let invalid_item = unsafe { super::super::reml_box_i64(1) };
    let invalid_expected = unsafe {
        let list = super::super::List_u002Eempty();
        super::super::List_u002Epush_back(list, invalid_item)
    };
    unsafe { dec_ref(invalid_item) };
    assert!(super::super::reml_parse_fail_with_expectations(
        &string_arg("invalid"),
        invalid_expected,
        &string_arg("value")
    )
    .is_null());
    unsafe { dec_ref(invalid_expected) };

    let float = super::super::reml_std_parse_float_v1();
    let float_ok = run_prefix(float, "-12.50e+2x");
    assert_eq!(string_from_value(float_ok.value), Some("-12.50e+2".into()));
    assert!(super::super::reml_parse_result_release(float_ok));
    for incomplete in ["1", "1.", "1.0e", "1.0e+"] {
        let result = run_text(float, incomplete);
        assert!(result.value.is_null(), "{incomplete:?}");
        assert!(super::super::reml_parse_result_release(result));
    }

    let bidi = super::super::reml_std_parse_forbid_bidi_controls_v1();
    let safe_literal = reml_std_parse_string_v1(&string_arg("safe"));
    let guarded = super::super::reml_parse_skip_l(bidi, safe_literal);
    let safe = run_text(guarded, "safe");
    assert_eq!(string_from_value(safe.value), Some("safe".into()));
    assert!(super::super::reml_parse_result_release(safe));
    let unsafe_bidi = run_text(bidi, "safe\u{202e}suffix");
    assert!(unsafe_bidi.value.is_null());
    let bidi_error = super::super::parse_error_ref_from_ptr(unsafe_bidi.diagnostics.cast())
        .expect("bidi diagnostic");
    assert_eq!(bidi_error.position.byte, 0);
    assert!(super::super::reml_parse_result_release(unsafe_bidi));

    let grapheme = super::super::reml_std_parse_grapheme_v1();
    let grapheme_ok = run_prefix(grapheme, "e\u{301}x");
    assert_eq!(
        string_from_value(grapheme_ok.value),
        Some("e\u{301}".into())
    );
    assert!(super::super::reml_parse_result_release(grapheme_ok));
    let grapheme_empty = run_text(grapheme, "");
    assert!(grapheme_empty.value.is_null());
    assert!(super::super::reml_parse_result_release(grapheme_empty));

    let hspace = super::super::reml_std_parse_hspace0_v1();
    let newline = reml_std_parse_string_v1(&string_arg("\n"));
    let horizontal_then_newline = super::super::reml_parse_skip_l(hspace, newline);
    for input in [" \t\n", "\n"] {
        let result = run_text(horizontal_then_newline, input);
        assert_eq!(
            string_from_value(result.value),
            Some("\n".into()),
            "{input:?}"
        );
        assert!(super::super::reml_parse_result_release(result));
    }

    for parser in [
        symbol,
        empty_symbol,
        fail,
        fail_error,
        fail_expected,
        float,
        bidi,
        safe_literal,
        guarded,
        grapheme,
        hspace,
        newline,
        horizontal_then_newline,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_009_preserves_tuple_keyword_label_and_layout_ownership() {
    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
    ) -> super::super::reml_parse_result_t {
        super::super::reml_parse_run(parser, &string_arg(input), std::ptr::null())
    }

    fn layout_profile(indent: &str, dedent: &str, newline: &str) -> *mut std::ffi::c_void {
        let allow_mixed_tabs = unsafe { super::super::reml_box_bool(0) };
        let dedent_token = box_string_from_str(dedent).ptr();
        let indent_token = box_string_from_str(indent).ptr();
        let newline_token = box_string_from_str(newline).ptr();
        let offside = unsafe { super::super::reml_box_bool(1) };
        let mut fields = [
            allow_mixed_tabs,
            dedent_token,
            indent_token,
            newline_token,
            offside,
        ];
        let record =
            unsafe { super::super::reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { dec_ref(field) };
        }
        record
    }

    let int_auto = super::super::reml_std_parse_int_auto_v1();
    for (input, radix, digits) in [("0xCA_FE!", 16, "CA_FE"), ("42!", 10, "42")] {
        let result = run_prefix(int_auto, input);
        assert_eq!(
            unsafe { super::super::reml_get_type_tag(result.value) },
            super::super::REML_TAG_TUPLE
        );
        assert_eq!(
            unsafe { super::super::reml_unbox_i64(super::super::reml_tuple_get(result.value, 0)) },
            radix
        );
        assert_eq!(
            string_from_value(unsafe { super::super::reml_tuple_get(result.value, 1) }),
            Some(digits.into())
        );
        assert!(super::super::reml_parse_result_release(result));
    }
    for input in ["0x", "0x1_", "0x1__2", "0b2", "\u{0661}"] {
        let result = run_text(int_auto, input);
        assert!(result.value.is_null(), "{input:?}");
        let error = super::super::parse_error_ref_from_ptr(result.diagnostics.cast())
            .expect("int_auto diagnostic");
        assert_eq!(error.position.byte, 0);
        assert!(super::super::reml_parse_result_release(result));
    }

    let space = super::super::reml_std_parse_hspace0_v1();
    let keyword = super::super::reml_parse_keyword(space, &string_arg("let"));
    let keyword_with = super::super::reml_parse_keyword_with(&string_arg("let"), space);
    super::super::reml_parse_parser_release(space);
    assert!(!keyword.is_null());
    assert!(!keyword_with.is_null());
    for parser in [keyword, keyword_with] {
        let ok = run_text(parser, "let ");
        assert!(!ok.value.is_null());
        assert!(super::super::reml_parse_result_release(ok));
        let boundary = run_text(parser, "letter");
        assert!(boundary.value.is_null());
        let error = super::super::parse_error_ref_from_ptr(boundary.diagnostics.cast())
            .expect("keyword boundary diagnostic");
        assert_eq!(error.position.byte, 3);
        assert!(super::super::reml_parse_result_release(boundary));
    }
    assert!(super::super::reml_parse_keyword(std::ptr::null_mut(), &string_arg("let")).is_null());
    assert!(
        super::super::reml_parse_keyword_with(&string_arg("let"), std::ptr::null_mut()).is_null()
    );

    let label_body = super::super::reml_std_parse_string_v1(&string_arg("x"));
    let label = super::super::reml_parse_label(&string_arg("named-x"), label_body);
    let label_with = super::super::reml_parse_label_with(label_body, &string_arg("named-x"));
    super::super::reml_parse_parser_release(label_body);
    for parser in [label, label_with] {
        let ok = run_text(parser, "x");
        assert_eq!(string_from_value(ok.value), Some("x".into()));
        assert!(super::super::reml_parse_result_release(ok));
        let failed = run_text(parser, "y");
        let error = super::super::parse_error_ref_from_ptr(failed.diagnostics.cast())
            .expect("label diagnostic");
        assert_eq!(error.position.byte, 0);
        assert!(error.expected_tokens.iter().any(|token| token == "named-x"));
        assert!(super::super::reml_parse_result_release(failed));
    }

    let profile = layout_profile("<indent>", "<dedent>", "<newline>");
    let layout = super::super::reml_std_parse_layout_v1(profile);
    let block = super::super::reml_std_parse_string_v1(&string_arg("block"));
    let newline = super::super::reml_parse_layout_token(profile, &string_arg("<newline>"));
    let indent = super::super::reml_parse_layout_token(profile, &string_arg("<indent>"));
    let line = super::super::reml_std_parse_string_v1(&string_arg("line"));
    let block_then_newline = super::super::reml_parse_skip_l(block, newline);
    let newline_then_indent = super::super::reml_parse_skip_l(block_then_newline, indent);
    let content = super::super::reml_parse_skip_l(newline_then_indent, line);
    let layout_block = super::super::reml_parse_skip_l(layout, content);
    unsafe { dec_ref(profile) };
    let layout_ok = run_prefix(layout_block, "block\n  line!");
    assert_eq!(string_from_value(layout_ok.value), Some("line".into()));
    assert!(super::super::reml_parse_result_release(layout_ok));

    let invalid_profile = layout_profile("same", "same", "newline");
    assert!(super::super::reml_std_parse_layout_v1(invalid_profile).is_null());
    assert!(super::super::reml_parse_layout_token(invalid_profile, &string_arg("same")).is_null());
    unsafe { dec_ref(invalid_profile) };
    let non_record = unsafe { super::super::reml_box_i64(1) };
    assert!(super::super::reml_std_parse_layout_v1(non_record).is_null());
    unsafe { dec_ref(non_record) };
    let valid_profile = layout_profile("i", "d", "n");
    let unknown = super::super::reml_parse_layout_token(valid_profile, &string_arg("other"));
    unsafe { dec_ref(valid_profile) };
    let unknown_result = run_text(unknown, "other");
    assert!(unknown_result.value.is_null());
    assert!(super::super::reml_parse_result_release(unknown_result));

    let leading_space = super::super::reml_std_parse_hspace0_v1();
    let leading_body = super::super::reml_std_parse_int10_v1();
    let leading = super::super::reml_parse_skip_l(leading_space, leading_body);
    super::super::reml_parse_parser_release(leading_space);
    super::super::reml_parse_parser_release(leading_body);
    let leading_ok = run_prefix(leading, "  42!");
    assert_eq!(string_from_value(leading_ok.value), Some("42".into()));
    assert!(super::super::reml_parse_result_release(leading_ok));

    for parser in [
        int_auto,
        keyword,
        keyword_with,
        label,
        label_with,
        layout,
        block,
        newline,
        indent,
        line,
        block_then_newline,
        newline_then_indent,
        content,
        layout_block,
        unknown,
        leading,
    ] {
        super::super::reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_010_preserves_lexeme_line_ending_and_located_ownership() {
    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
    ) -> super::super::reml_parse_result_t {
        super::super::reml_parse_run(parser, &string_arg(input), std::ptr::null())
    }

    let space = super::super::reml_std_parse_hspace1_v1();
    let body = super::super::reml_std_parse_int10_v1();
    let lexeme = super::super::reml_parse_lexeme(space, body);
    let lexeme_with = super::super::reml_parse_lexeme_with(body, space);
    super::super::reml_parse_parser_release(space);
    super::super::reml_parse_parser_release(body);
    for parser in [lexeme, lexeme_with] {
        let success = run_prefix(parser, "42  !");
        assert_eq!(string_from_value(success.value), Some("42".into()));
        assert!(super::super::reml_parse_result_release(success));
        let nonconsuming_space_failure = run_prefix(parser, "42!");
        assert_eq!(
            string_from_value(nonconsuming_space_failure.value),
            Some("42".into())
        );
        assert!(super::super::reml_parse_result_release(
            nonconsuming_space_failure
        ));
    }

    let line_ending = super::super::reml_std_parse_line_ending_v1();
    for input in ["\nrest", "\r\nrest"] {
        let success = run_prefix(line_ending, input);
        assert!(!success.value.is_null(), "{input:?}");
        assert!(super::super::reml_parse_result_release(success));
    }
    for input in ["\rrest", "x"] {
        let failed = run_text(line_ending, input);
        assert!(failed.value.is_null(), "{input:?}");
        let error =
            parse_error_ref_from_ptr(failed.diagnostics.cast()).expect("line ending diagnostic");
        assert_eq!(error.position.byte, 0);
        assert!(super::super::reml_parse_result_release(failed));
    }

    let whitespace = super::super::reml_std_parse_hspace0_v1();
    let identifier = super::super::reml_parse_identifier_profile_ascii_compat();
    let profile = super::super::reml_parse_lex_profile_new(whitespace, identifier);
    assert!(!profile.is_null());
    super::super::reml_parse_parser_release(whitespace);
    let retained_parser = unsafe { super::super::lex_profile_arc_from_ptr(profile) }
        .expect("registered lex profile")
        .whitespace();
    let whitespace_result = run(&retained_parser, "  x", &RunConfig::default());
    assert!(whitespace_result.value.is_some());
    unsafe { super::super::reml_parse_lex_profile_release(profile) };

    let source = super::super::reml_std_parse_int10_v1();
    let located = super::super::reml_parse_located(source);
    super::super::reml_parse_parser_release(source);
    let parsed = run_prefix(located, "42!");
    assert!(!parsed.value.is_null());
    assert_eq!(
        super::super::source_metadata(parsed.value, false).as_deref(),
        Some("span\u{1f}synthetic\u{1f}value")
    );
    assert_eq!(
        string_from_value(field_ptr(parsed.value, 2)),
        Some("42".into())
    );

    P50_LOCATION_MAP_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let callback = unsafe {
        super::super::reml_closure_new(
            std::ptr::null_mut(),
            p50_location_map_callback as *mut std::ffi::c_void,
        )
    };
    let mapped = super::super::reml_parse_location_map(parsed.value, callback);
    assert!(!mapped.is_null());
    assert_eq!(
        P50_LOCATION_MAP_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );
    assert_eq!(string_from_value(field_ptr(mapped, 2)), Some("42".into()));
    assert!(super::super::reml_parse_result_release(parsed));
    unsafe { dec_ref(callback) };
    assert_eq!(string_from_value(field_ptr(mapped, 2)), Some("42".into()));
    unsafe { dec_ref(mapped) };

    for parser in [lexeme, lexeme_with, line_ending, located] {
        super::super::reml_parse_parser_release(parser);
    }
}
