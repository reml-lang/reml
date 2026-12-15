//! Groups the preserved contract tests by the behavior they cover and retains their bodies, expectations, and shared helpers.

use super::*;

#[test]
fn input_views_share_source_and_advance_positions_independently() {
    let input = Input::new("a\nβ");
    let clone = input.clone();
    let advanced = clone.advance(2);

    assert!(Arc::ptr_eq(&input.source, &advanced.source));
    assert_eq!(input.remaining(), "a\nβ");
    assert_eq!(
        input.position(),
        InputPosition {
            byte: 0,
            line: 1,
            column: 1
        }
    );
    assert_eq!(advanced.remaining(), "β");
    assert_eq!(
        advanced.position(),
        InputPosition {
            byte: 2,
            line: 2,
            column: 1
        }
    );
}

#[test]
fn position_and_preceded_preserve_consumption_and_returned_values() {
    let mut state = ParseState::new("ab", RunConfig::default());
    match position().parse(&mut state) {
        Reply::Ok {
            value,
            consumed,
            rest,
            ..
        } => {
            assert_eq!(value.start, value.end);
            assert_eq!(value.start.byte, 0);
            assert!(!consumed);
            assert_eq!(rest.remaining(), "ab");
            assert_eq!(state.input().remaining(), "ab");
        }
        Reply::Err { error, .. } => panic!("unexpected position failure: {error:?}"),
    }

    let prefix = symbol(None::<Parser<()>>, "a").map(|_| 1_i64);
    let body = symbol(None::<Parser<()>>, "b").map(|_| 2_i64);
    let result = run(&preceded(prefix, body), "ab", &RunConfig::default());
    assert_eq!(result.value, Some(2));
    assert_eq!(result.span.expect("preceded span").end.byte, 2);
}
