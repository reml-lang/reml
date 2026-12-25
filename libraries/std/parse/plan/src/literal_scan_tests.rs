use super::*;

fn current_error(failure: LiteralFailure) -> (&'static str, &'static str, usize) {
    (failure.code, failure.expected, failure.offset)
}

#[test]
fn unicode_rejection_priority_and_owned_results_are_preserved() {
    for (body, expected) in [
        ("\\", "completed escape"),
        ("\\u1", "Unicode escape with opening brace"),
        ("\\u{", "valid Unicode escape"),
        ("\\u{}", "non-empty Unicode escape"),
        ("\\u{1234567}", "valid Unicode escape"),
        ("\\u{d800}", "Unicode scalar value"),
        ("\\u{110000}", "Unicode scalar value"),
        ("\\q", "known escape"),
    ] {
        assert_eq!(decode_escaped_literal_body(body), Err(expected));
    }
    let input = String::from("前\"🦀\\u{41}\"後");
    let (mut owned, end) = parse_string_literal_at(&input, "前".len(), &StringLiteralKind::Escaped)
        .unwrap_or_else(|_| panic!("有効な文字列"));
    assert_eq!(end, input.len() - "後".len());
    drop(input);
    owned.push('!');
    assert_eq!(owned, "🦀A!");
    assert_eq!(
        parse_char_literal_at("'\\\n'", 0).map_err(current_error),
        Err((
            "parse.literal.char_newline",
            "single-line character literal",
            2
        ))
    );
}
