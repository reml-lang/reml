//! Compares lexer callback behavior for consumption, commitment, and input position with the original implementation.
use super::*;
fn state(source: &str) -> runtime_parse::ParseState {
    runtime_parse::ParseState::new(source, reml_runtime::run_config::RunConfig::default())
}
#[test]
fn whitespace_symbol_and_integer_preserve_reply_and_state() {
    let mut state = state(" \t99999999999999999999+");
    match integer_literal_parser().parse(&mut state) {
        runtime_parse::Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            assert_eq!(value.0, i32::MAX);
            assert_eq!(value.1.start.byte, 2);
            assert_eq!(span.end.byte, 22);
            assert!(consumed);
            assert!(!committed);
            assert_eq!(rest.remaining(), "+");
        }
        other => panic!("{other:?}"),
    }
    let mut state = self::state(" \t+");
    match symbol_with_ws("").parse(&mut state) {
        runtime_parse::Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            assert_eq!(value, "");
            assert_eq!(span.start.byte, 2);
            assert_eq!(span.end.byte, 2);
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(rest.remaining(), "+");
        }
        other => panic!("{other:?}"),
    }
}
#[test]
fn string_unicode_and_unterminated_input_preserve_consumption() {
    for (source, success) in [("\"日本\"", true), ("\"日本", false)] {
        let mut state = state(source);
        match lexpack_string(lexpack_space_parser()).parse(&mut state) {
            runtime_parse::Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                assert!(success);
                assert_eq!(value, source);
                assert_eq!(span.end.byte, source.len());
                assert!(consumed);
                assert!(!committed);
                assert!(rest.is_empty());
            }
            runtime_parse::Reply::Err {
                error,
                consumed,
                committed,
            } => {
                assert!(!success);
                assert_eq!(error.position.byte, 0);
                assert!(consumed);
                assert!(!committed);
            }
        }
    }
}
#[test]
fn comments_and_invalid_value_preserve_positions_and_expected_order() {
    let mut state = state("/* 未閉鎖");
    match lexpack_space_parser().parse(&mut state) {
        runtime_parse::Reply::Ok {
            consumed,
            committed,
            rest,
            ..
        } => {
            assert!(consumed);
            assert!(!committed);
            assert!(rest.is_empty());
        }
        other => panic!("{other:?}"),
    }
    let space = lexpack_space_parser();
    let parser = lexpack_value_parser(
        lexpack_identifier(space.clone()),
        lexpack_number(space.clone()),
        lexpack_string(space),
    );
    for source in ["", "@"] {
        let mut state = self::state(source);
        match parser.parse(&mut state) {
            runtime_parse::Reply::Err {
                error,
                consumed,
                committed,
            } => {
                assert_eq!(error.expected_tokens, ["identifier", "number", "string"]);
                assert_eq!(error.position.byte, 0);
                assert!(!consumed);
                assert!(!committed);
            }
            other => panic!("{other:?}"),
        }
    }
}
