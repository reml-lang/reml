use super::*;
fn tokens(kinds: &[TokenKind]) -> Vec<Token> {
    kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| Token::new(*kind, Span::new((i * 3) as u32, (i * 3 + 2) as u32)))
        .collect()
}

#[test]
fn unicode_escapes_reject_excess_digits_before_numeric_decoding() {
    use crate::token::{LiteralMetadata, StringKind};
    for digits in ["0000041", "FFFFFFFFFFFFFFFF", "110000", "D800"] {
        let character = format!("'\\u{{{digits}}}'");
        let mut input = tokens(&[TokenKind::CharLiteral]);
        input[0].lexeme = Some(character);
        assert_eq!(detect_invalid_char_literal_diagnostics(&input).len(), 1);

        input[0].kind = TokenKind::StringLiteral;
        input[0].lexeme = Some(format!("\"x\\u{{{digits}}}\""));
        input[0].literal = Some(LiteralMetadata::String {
            kind: StringKind::Normal,
        });
        assert_eq!(detect_invalid_string_unicode_escapes(&input).len(), 1);

        input[0].literal = Some(LiteralMetadata::String {
            kind: StringKind::Raw,
        });
        assert!(detect_invalid_string_unicode_escapes(&input).is_empty());
    }
}
