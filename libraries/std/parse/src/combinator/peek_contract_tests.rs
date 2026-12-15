//! Groups the preserved contract tests by the behavior they cover and retains their bodies, expectations, and shared helpers.

use super::*;

#[test]
fn lookahead_returns_success_value_and_restores_input_position() {
    let parser = symbol(None::<Parser<()>>, "n").map(|_| 7_i64).lookahead();
    let mut state = ParseState::new("next", RunConfig::default());
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            consumed,
            committed,
            rest,
            ..
        } => {
            assert_eq!(value, 7);
            assert!(!consumed);
            assert!(!committed);
            assert_eq!(rest.remaining(), "next");
            assert_eq!(state.input().remaining(), "next");
        }
        Reply::Err { error, .. } => panic!("unexpected failure: {error:?}"),
    }
}
