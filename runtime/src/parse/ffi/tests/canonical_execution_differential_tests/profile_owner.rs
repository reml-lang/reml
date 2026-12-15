//! Existing profile-driven outputs, rejection cases, and ownership.
use super::*;

fn run_prefix(
    parser: *mut super::super::reml_parse_parser_t,
    input: &str,
    config: *const super::super::reml_parse_run_config_t,
) -> super::super::reml_parse_result_t {
    super::super::partial_runner::run_partial_success(parser, &string_arg(input), config)
}

pub(super) fn p50_parse_test_only_005_preserves_unit_profile_cst_ownership_and_failures() {
    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
        config: *const super::super::reml_parse_run_config_t,
    ) -> super::super::reml_parse_result_t {
        super::super::reml_parse_run(parser, &string_arg(input), config)
    }

    let unicode_prefix = reml_std_parse_string_v1(&string_arg("あ"));
    let unicode_column = super::super::reml_std_parse_column_v1();
    let unicode_sequence = super::super::reml_parse_skip_l(unicode_prefix, unicode_column);
    reml_parse_parser_release(unicode_prefix);
    reml_parse_parser_release(unicode_column);
    let unicode_result = run_prefix(unicode_sequence, "あx", std::ptr::null());
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(unicode_result.value) },
        2
    );
    assert!(super::super::reml_parse_result_release(unicode_result));

    let line_prefix = reml_std_parse_string_v1(&string_arg("あ\r\n"));
    let line_column = super::super::reml_std_parse_column_v1();
    let line_sequence = super::super::reml_parse_skip_l(line_prefix, line_column);
    reml_parse_parser_release(line_prefix);
    reml_parse_parser_release(line_column);
    let line_result = run_prefix(line_sequence, "あ\r\nx", std::ptr::null());
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(line_result.value) },
        1
    );
    assert!(super::super::reml_parse_result_release(line_result));

    let line = super::super::reml_std_parse_comment_line_v1(&string_arg("//"));
    let line_ok = run_prefix(line, "// comment\r\nx", std::ptr::null());
    assert!(!line_ok.value.is_null());
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(line_ok.value) },
        super::super::REML_TAG_RECORD
    );
    assert_eq!(super::super::record_field_count(line_ok.value), 0);
    assert!(super::super::reml_parse_result_release(line_ok));
    let line_mismatch = run_text(line, "# comment", std::ptr::null());
    assert!(line_mismatch.value.is_null());
    assert!(super::super::reml_parse_result_release(line_mismatch));
    assert!(super::super::reml_std_parse_comment_line_v1(&string_arg("")).is_null());

    let block =
        super::super::reml_std_parse_comment_block_v1(&string_arg("/*"), &string_arg("*/"), true);
    let block_ok = run_prefix(block, "/* outer /* inner */ done */x", std::ptr::null());
    assert!(!block_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(block_ok));
    let block_unterminated = run_text(block, "/* open", std::ptr::null());
    assert!(block_unterminated.value.is_null());
    assert!(super::super::reml_parse_result_release(block_unterminated));
    assert!(super::super::reml_std_parse_comment_block_v1(
        &string_arg(""),
        &string_arg("*/"),
        true,
    )
    .is_null());
    assert!(super::super::reml_std_parse_comment_block_v1(
        &string_arg("/*"),
        &string_arg(""),
        true,
    )
    .is_null());

    let invalid_empty = crate::config::ConfigTriviaProfile {
        line: vec![String::new()],
        block: Vec::new(),
        shebang: false,
        hash_inline: false,
        doc_comment: None,
    };
    assert_eq!(
        super::super::validate_config_trivia_profile(&invalid_empty),
        Err(super::super::ListDecodeError::InvalidProfile)
    );
    let invalid_ambiguous = crate::config::ConfigTriviaProfile {
        line: vec!["/".into(), "//".into()],
        block: Vec::new(),
        shebang: false,
        hash_inline: false,
        doc_comment: None,
    };
    assert_eq!(
        super::super::validate_config_trivia_profile(&invalid_ambiguous),
        Err(super::super::ListDecodeError::InvalidProfile)
    );

    let trivia = super::super::reml_std_parse_config_trivia_v1(std::ptr::null_mut());
    let trivia_ok = run_prefix(trivia, " \t\nx", std::ptr::null());
    assert!(!trivia_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(trivia_ok));

    let config = RunConfig {
        require_eof: true,
        ..RunConfig::default()
    };
    let config_ptr = &config as *const RunConfig as *const super::super::reml_parse_run_config_t;
    let lexeme_source = reml_std_parse_string_v1(&string_arg("x"));
    let lexeme = super::super::reml_std_parse_config_lexeme_v1(std::ptr::null_mut(), lexeme_source);
    reml_parse_parser_release(lexeme_source);
    let lexeme_ok = run_text(lexeme, "x  ", config_ptr);
    assert_eq!(string_from_value(lexeme_ok.value), Some("x".into()));
    assert!(super::super::reml_parse_result_release(lexeme_ok));
    let symbol =
        super::super::reml_std_parse_config_symbol_v1(std::ptr::null_mut(), &string_arg("="));
    let symbol_ok = run_text(symbol, "= \n", config_ptr);
    assert!(!symbol_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(symbol_ok));

    let cst_parser = reml_std_parse_string_v1(&string_arg("node"));
    let cst_result =
        super::super::reml_parse_run_with_cst(cst_parser, &string_arg("node"), std::ptr::null());
    reml_parse_parser_release(cst_parser);
    assert_eq!(
        string_from_value(field_ptr(cst_result.value, 0)),
        Some("node".into())
    );
    let cst = field_ptr(cst_result.value, 1);
    unsafe { inc_ref(cst) };
    assert!(super::super::reml_parse_result_release(cst_result));
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(cst) },
        crate::REML_TAG_FOREIGN_OWNER
    );
    unsafe { dec_ref(cst) };

    for parser in [
        unicode_sequence,
        line_sequence,
        line,
        block,
        trivia,
        lexeme,
        symbol,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_008_eight_values_preserve_profile_indent_and_integer_ownership() {
    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
        config: *const super::super::reml_parse_run_config_t,
    ) -> super::super::reml_parse_result_t {
        super::super::reml_parse_run(parser, &string_arg(input), config)
    }

    let hspace = super::super::reml_std_parse_hspace1_v1();
    let newline = super::super::reml_std_parse_line_ending_v1();
    let horizontal_then_newline = super::super::reml_parse_skip_l(hspace, newline);
    let spaced = run_text(horizontal_then_newline, " \t\n", std::ptr::null());
    assert!(!spaced.value.is_null());
    assert!(super::super::reml_parse_result_release(spaced));
    for input in ["\n", "\u{3000}\n"] {
        let rejected = run_text(hspace, input, std::ptr::null());
        assert!(rejected.value.is_null(), "{input:?}");
        let error = super::super::parse_error_ref_from_ptr(rejected.diagnostics.cast())
            .expect("hspace diagnostic");
        assert_eq!(error.position.byte, 0);
        assert!(super::super::reml_parse_result_release(rejected));
    }

    let unicode_singleton = super::super::reml_parse_identifier_profile_unicode();
    let unicode_again = super::super::reml_parse_identifier_profile_unicode();
    let ascii_singleton = super::super::reml_parse_identifier_profile_ascii_compat();
    assert_eq!(unicode_singleton, unicode_again);
    assert_ne!(unicode_singleton, ascii_singleton);

    let identifier = super::super::reml_std_parse_identifier_v1();
    let unicode = run_prefix(identifier, "\u{03bb}_2!", std::ptr::null());
    assert_eq!(string_from_value(unicode.value), Some("\u{03bb}_2".into()));
    assert!(super::super::reml_parse_result_release(unicode));

    let whitespace = super::super::reml_parse_eof();
    let ascii_profile = super::super::reml_parse_lex_profile_new(whitespace, ascii_singleton);
    assert!(!ascii_profile.is_null());
    let ascii_config =
        super::super::reml_parse_run_config_with_lex(std::ptr::null(), ascii_profile);
    assert!(!ascii_config.is_null());
    let ascii = run_prefix(identifier, "name_2!", ascii_config);
    assert_eq!(string_from_value(ascii.value), Some("name_2".into()));
    assert!(super::super::reml_parse_result_release(ascii));
    let non_ascii = run_text(identifier, "\u{03bb}", ascii_config);
    assert!(non_ascii.value.is_null());
    let non_ascii_error = super::super::parse_error_ref_from_ptr(non_ascii.diagnostics.cast())
        .expect("ascii profile diagnostic");
    assert_eq!(non_ascii_error.position.byte, 0);
    assert!(super::super::reml_parse_result_release(non_ascii));

    let space = super::super::reml_parse_space();
    let unicode_space = run_text(space, "\u{3000}", std::ptr::null());
    assert!(!unicode_space.value.is_null());
    assert!(super::super::reml_parse_result_release(unicode_space));
    let ascii_rejects_unicode_space = run_text(space, "\u{3000}", ascii_config);
    assert!(ascii_rejects_unicode_space.value.is_null());
    assert!(super::super::reml_parse_result_release(
        ascii_rejects_unicode_space
    ));
    let ascii_space = run_text(space, " ", ascii_config);
    assert!(!ascii_space.value.is_null());
    assert!(super::super::reml_parse_result_release(ascii_space));
    super::super::reml_parse_parser_release(space);

    let spaces0 = super::super::reml_std_parse_spaces0_v1();
    let empty_spaces = run_text(spaces0, "", std::ptr::null());
    assert!(!empty_spaces.value.is_null());
    assert!(super::super::reml_parse_result_release(empty_spaces));
    let trailing_x = super::super::reml_std_parse_string_v1(&string_arg("x"));
    let spaces_then_x = super::super::reml_parse_skip_l(spaces0, trailing_x);
    let non_space = run_text(spaces_then_x, "x", std::ptr::null());
    assert!(!non_space.value.is_null());
    assert!(super::super::reml_parse_result_release(non_space));
    let unicode_spaces = run_text(spaces_then_x, "\u{3000}x", std::ptr::null());
    assert!(!unicode_spaces.value.is_null());
    assert!(super::super::reml_parse_result_release(unicode_spaces));
    let trailing_unicode = super::super::reml_std_parse_string_v1(&string_arg("\u{3000}"));
    let ascii_spaces_then_unicode = super::super::reml_parse_skip_l(spaces0, trailing_unicode);
    let ascii_unicode = run_text(ascii_spaces_then_unicode, "\u{3000}", ascii_config);
    assert!(!ascii_unicode.value.is_null());
    assert!(super::super::reml_parse_result_release(ascii_unicode));
    super::super::reml_parse_parser_release(ascii_spaces_then_unicode);
    super::super::reml_parse_parser_release(spaces_then_x);
    super::super::reml_parse_parser_release(trailing_unicode);
    super::super::reml_parse_parser_release(trailing_x);
    super::super::reml_parse_parser_release(spaces0);

    let prefix = super::super::reml_std_parse_string_v1(&string_arg("ab"));
    let indent_eq = super::super::reml_std_parse_indent_eq_v1(3);
    let at_column_three = super::super::reml_parse_skip_l(prefix, indent_eq);
    let indent_ok = run_text(at_column_three, "ab", std::ptr::null());
    assert!(!indent_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(indent_ok));
    let indent_gt = super::super::reml_std_parse_indent_gt_v1(2);
    let after_prefix_gt = super::super::reml_parse_skip_l(prefix, indent_gt);
    let greater_ok = run_text(after_prefix_gt, "ab", std::ptr::null());
    assert!(!greater_ok.value.is_null());
    assert!(super::super::reml_parse_result_release(greater_ok));
    for invalid in [0, -1] {
        let invalid_eq = super::super::reml_std_parse_indent_eq_v1(invalid);
        let result = run_text(invalid_eq, "", std::ptr::null());
        assert!(result.value.is_null());
        let error = super::super::parse_error_ref_from_ptr(result.diagnostics.cast())
            .expect("invalid indent diagnostic");
        assert!(error.message.contains("1以上"));
        assert_eq!(error.position.byte, 0);
        assert!(super::super::reml_parse_result_release(result));
        super::super::reml_parse_parser_release(invalid_eq);
    }

    let hexadecimal = super::super::reml_std_parse_int_v1(16);
    let hexadecimal_ok = run_prefix(hexadecimal, "1aFz", std::ptr::null());
    assert_eq!(string_from_value(hexadecimal_ok.value), Some("1aF".into()));
    assert!(super::super::reml_parse_result_release(hexadecimal_ok));
    let decimal = super::super::reml_std_parse_int10_v1();
    let decimal_ok = run_prefix(decimal, "120x", std::ptr::null());
    assert_eq!(string_from_value(decimal_ok.value), Some("120".into()));
    assert!(super::super::reml_parse_result_release(decimal_ok));
    for parser in [decimal, hexadecimal] {
        for input in ["", "x", "\u{0661}"] {
            let rejected = run_text(parser, input, std::ptr::null());
            assert!(rejected.value.is_null(), "{input:?}");
            let error = super::super::parse_error_ref_from_ptr(rejected.diagnostics.cast())
                .expect("integer diagnostic");
            assert_eq!(error.position.byte, 0);
            assert!(super::super::reml_parse_result_release(rejected));
        }
    }
    for invalid_radix in [1, 37] {
        let invalid = super::super::reml_std_parse_int_v1(invalid_radix);
        let result = run_text(invalid, "10", std::ptr::null());
        assert!(result.value.is_null());
        let error = super::super::parse_error_ref_from_ptr(result.diagnostics.cast())
            .expect("invalid radix diagnostic");
        assert!(error.message.contains("2..=36"));
        assert_eq!(error.position.byte, 0);
        assert!(super::super::reml_parse_result_release(result));
        super::super::reml_parse_parser_release(invalid);
    }

    unsafe {
        super::super::reml_parse_run_config_release(ascii_config);
        super::super::reml_parse_lex_profile_release(ascii_profile);
    }
    super::super::reml_parse_parser_release(whitespace);
    for parser in [
        hspace,
        newline,
        horizontal_then_newline,
        identifier,
        prefix,
        indent_eq,
        at_column_three,
        indent_gt,
        after_prefix_gt,
        hexadecimal,
        decimal,
    ] {
        super::super::reml_parse_parser_release(parser);
    }
}
