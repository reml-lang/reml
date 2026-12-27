//! Tests text route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn canonical_and_compatibility_text_names_resolve_direct_routes() {
    for (path, symbol) in [
        ("std.text.append", "reml_std_text_append_v1"),
        ("std.text.builder.finish", "reml_std_text_builder_finish_v1"),
        ("std.text.builder.new", "reml_std_text_builder_new_v1"),
        (
            "std.text.builder.push_str",
            "reml_std_text_builder_push_str_v1",
        ),
        ("std.text.byte_len", "reml_std_text_byte_len_v1"),
        (
            "std.text.bytes.from_list",
            "reml_std_text_bytes_from_list_v1",
        ),
        (
            "std.text.char.is_alphabetic",
            "reml_std_text_char_is_alphabetic_v1",
        ),
        (
            "std.text.char.is_alphanumeric",
            "reml_std_text_char_is_alphanumeric_v1",
        ),
        ("std.text.char.is_digit", "reml_std_text_char_is_digit_v1"),
        (
            "std.text.char.is_numeric",
            "reml_std_text_char_is_numeric_v1",
        ),
        (
            "std.text.char.is_punctuation",
            "reml_std_text_char_is_punctuation_v1",
        ),
        ("std.text.char.is_symbol", "reml_std_text_char_is_symbol_v1"),
        (
            "std.text.char.is_whitespace",
            "reml_std_text_char_is_whitespace_v1",
        ),
        (
            "std.text.char.is_xid_continue",
            "reml_std_text_char_is_xid_continue_v1",
        ),
        (
            "std.text.char.is_xid_start",
            "reml_std_text_char_is_xid_start_v1",
        ),
        ("std.text.char.utf8_len", "reml_std_text_char_utf8_len_v1"),
        ("std.text.char_at", "reml_std_text_char_at_v1"),
        ("std.text.contains", "reml_std_text_contains_v1"),
        (
            "std.text.convert.format_bool",
            "reml_std_text_convert_format_bool_v1",
        ),
        (
            "std.text.convert.format_float",
            "reml_std_text_convert_format_float_v1",
        ),
        (
            "std.text.convert.format_int",
            "reml_std_text_convert_format_int_v1",
        ),
        (
            "std.text.convert.parse_bool",
            "reml_std_text_convert_parse_bool_v1",
        ),
        (
            "std.text.convert.parse_float",
            "reml_std_text_convert_parse_float_v1",
        ),
        (
            "std.text.convert.parse_int",
            "reml_std_text_convert_parse_int_v1",
        ),
        ("std.text.display_width", "reml_std_text_display_width_v1"),
        ("std.text.doc.extract", "reml_std_text_doc_extract_v1"),
        (
            "std.text.doc.render_html",
            "reml_std_text_doc_render_html_v1",
        ),
        (
            "std.text.doc.render_markdown",
            "reml_std_text_doc_render_markdown_v1",
        ),
        (
            "std.text.doc.run_doctest",
            "reml_std_text_doc_run_doctest_v1",
        ),
        ("std.text.empty", "reml_std_text_empty_v1"),
        ("std.text.ends_with", "reml_std_text_ends_with_v1"),
        ("std.text.find", "reml_std_text_find_v1"),
        ("std.text.from_char", "reml_std_text_from_char_v1"),
        ("std.text.from_int", "reml_std_text_from_int_v1"),
        ("std.text.generate", "reml_std_text_generate_v1"),
        ("std.text.is_empty", "reml_std_text_is_empty_v1"),
        ("std.text.join", "reml_std_text_join_v1"),
        ("std.text.len", "reml_std_text_len_v1"),
        ("std.text.lines", "reml_std_text_lines_v1"),
        (
            "std.text.log_grapheme_stats",
            "reml_std_text_log_grapheme_stats_v1",
        ),
        ("std.text.unicode.chars", "reml_std_text_unicode_chars_v1"),
        (
            "std.text.unicode.graphemes",
            "reml_std_text_unicode_graphemes_v1",
        ),
        ("std.text.utf8.decode", "reml_std_text_utf8_decode_v1"),
        (
            "std.text.utf8.decode_lossy",
            "reml_std_text_utf8_decode_lossy_v1",
        ),
        ("std.text.utf8.decoder", "reml_std_text_utf8_decoder_v1"),
        (
            "std.text.utf8.decoder_lossy",
            "reml_std_text_utf8_decoder_lossy_v1",
        ),
        ("std.text.utf8.encode", "reml_std_text_utf8_encode_v1"),
        ("std.text.utf8.feed", "reml_std_text_utf8_feed_v1"),
        ("std.text.utf8.finish", "reml_std_text_utf8_finish_v1"),
        ("std.text.string.chars", "reml_std_text_string_chars"),
        ("std.text.string.is_empty", "std_u002Etext_u002Eis_empty"),
        ("std.text.split", "reml_std_text_split_v1"),
        ("std.text.split_once", "reml_std_text_split_once_v1"),
        ("std.text.string.split", "reml_std_text_string_split"),
        ("std.text.trim", "reml_std_text_trim_v1"),
        ("std.text.string.trim", "reml_std_text_trim"),
        (
            "std.text.string.to_lowercase",
            "reml_std_text_string_to_lowercase_v1",
        ),
        (
            "std.text.string.to_uppercase",
            "reml_std_text_string_to_uppercase_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
}

#[test]
fn eight_pretty_printing_routes_resolve_from_generated_projection() {
    let expected = [
        ("std.text.pretty.concat", "reml_std_text_pretty_concat_v1"),
        ("std.text.pretty.cst_doc", "reml_std_text_pretty_cst_doc_v1"),
        (
            "std.text.pretty.cst_printer",
            "reml_std_text_pretty_cst_printer_v1",
        ),
        ("std.text.pretty.group", "reml_std_text_pretty_group_v1"),
        ("std.text.pretty.line", "reml_std_text_pretty_line_v1"),
        ("std.text.pretty.nest", "reml_std_text_pretty_nest_v1"),
        ("std.text.pretty.render", "reml_std_text_pretty_render_v1"),
        (
            "std.text.pretty.softline",
            "reml_std_text_pretty_softline_v1",
        ),
    ];
    for (path, symbol) in expected {
        let id = StdApiId::from_canonical_path(path);
        let route = generated_v3_text::ROUTES
            .iter()
            .find(|route| route.id == id.0)
            .expect(path);
        assert_eq!(route.route, "direct_native", "{path}");
        assert_eq!(route.symbol, Some(symbol), "{path}");
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn eight_text_test_only_routes_in_slice_six_resolve_from_generated_projection() {
    let expected = [
        ("std.text.pretty.text", "reml_std_text_pretty_text_v1"),
        ("std.text.regex.run", "reml_std_text_regex_run_v1"),
        ("std.text.replace", "reml_std_text_replace_v1"),
        (
            "std.text.slice_by_byte",
            "reml_std_text_slice_by_byte_checked_v2",
        ),
        (
            "std.text.slice_from_byte",
            "reml_std_text_slice_from_byte_checked_v2",
        ),
        (
            "std.text.split_whitespace",
            "reml_std_text_split_whitespace_v1",
        ),
        ("std.text.starts_with", "reml_std_text_starts_with_v1"),
        ("std.text.string.all", "reml_std_text_string_all_v1"),
    ];
    for (path, symbol) in expected {
        let id = StdApiId::from_canonical_path(path);
        let route = generated_v3_text::ROUTES
            .iter()
            .find(|route| route.id == id.0)
            .expect(path);
        assert_eq!(route.route, "direct_native", "{path}");
        assert_eq!(route.symbol, Some(symbol), "{path}");
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn eight_text_test_only_routes_in_slice_seven_resolve_from_generated_projection() {
    let expected = [
        ("std.text.string.char_at", "reml_std_text_string_char_at_v1"),
        (
            "std.text.string.char_len",
            "reml_std_text_string_char_len_v1",
        ),
        ("std.text.string.repeat", "reml_std_text_string_repeat_v1"),
        (
            "std.text.string.slice_by_scalar",
            "reml_std_text_string_slice_v1",
        ),
        (
            "std.text.string.slice_from_scalar",
            "reml_std_text_string_slice_from_v1",
        ),
        (
            "std.text.string.to_lowercase",
            "reml_std_text_string_to_lowercase_v1",
        ),
        (
            "std.text.string.to_uppercase",
            "reml_std_text_string_to_uppercase_v1",
        ),
        (
            "std.text.template.filter_registry.empty",
            "reml_std_text_template_filter_registry_empty_v1",
        ),
    ];
    for (path, symbol) in expected {
        let id = StdApiId::from_canonical_path(path);
        let route = generated_v3_text::ROUTES
            .iter()
            .find(|route| route.id == id.0)
            .expect(path);
        assert_eq!(route.route, "direct_native", "{path}");
        assert_eq!(route.symbol, Some(symbol), "{path}");
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn unicode_text_routes_resolve_from_generated_projection() {
    let expected = [
        (
            "std.text.unicode.eq_bytes",
            "reml_std_text_unicode_eq_bytes_v1",
        ),
        (
            "std.text.unicode.eq_canonical",
            "reml_std_text_unicode_eq_canonical_v1",
        ),
        (
            "std.text.unicode.eq_codepoint",
            "reml_std_text_unicode_eq_codepoint_v1",
        ),
        (
            "std.text.unicode.find_canonical",
            "reml_std_text_unicode_find_canonical_v1",
        ),
        (
            "std.text.unicode.grapheme.display_width",
            "reml_std_text_unicode_grapheme_display_width_v1",
        ),
        (
            "std.text.unicode.grapheme.graphemes",
            "reml_std_text_unicode_grapheme_graphemes_v1",
        ),
        (
            "std.text.unicode.normalize",
            "reml_std_text_unicode_normalize_v1",
        ),
        (
            "std.text.unicode.prepare_identifier",
            "reml_std_text_unicode_prepare_identifier_v1",
        ),
        (
            "std.text.unicode.to_casefold",
            "reml_std_text_unicode_to_casefold_v1",
        ),
    ];
    for (path, symbol) in expected {
        let id = StdApiId::from_canonical_path(path);
        let route = generated_v3_text::ROUTES
            .iter()
            .find(|route| route.id == id.0)
            .expect(path);
        assert_eq!(route.route, "direct_native", "{path}");
        assert_eq!(route.symbol, Some(symbol), "{path}");
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn two_system_audit_context_and_policy_routes_resolve_exact_direct_symbols() {
    for (path, symbol) in [
        (
            "std.system.audit.apply_policy",
            "reml_std_system_audit_apply_policy",
        ),
        (
            "std.system.audit.with_context",
            "reml_std_system_audit_with_context",
        ),
    ] {
        let route = generated_v3_system::ROUTES
            .iter()
            .find(|route| route.canonical_path == path)
            .expect("system audit context/policy route");
        assert_eq!(route.route, "direct_native");
        assert_eq!(route.symbol, Some(symbol));
        assert_eq!(resolve_direct_symbol(StdApiId(route.id)), Some(symbol));
    }
}

#[test]
fn text_routes_classify_native_and_unsupported_operations() {
    let routes = generated_v3_text::ROUTES;
    assert_eq!(routes.len(), 109);
    assert_eq!(
        routes
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        101
    );
    assert_eq!(
        routes
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        0
    );
    assert_eq!(
        routes
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        8
    );
    for path in [
        "std.text.as_bytes",
        "std.text.bytes.decode_utf8",
        "std.text.bytes.from_slice",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(resolve_direct_symbol(id).is_none(), "{path}");
    }
    let path = "std.text.regex.compile";
    let id = StdApiId::from_canonical_path(path);
    assert!(resolve_direct_symbol(id).is_none(), "{path}");
}
