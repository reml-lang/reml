//! Compares synchronization search, restoration, and ownership with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn run(text: &str, child: Parser<()>) -> (Reply<()>, usize) {
    let mut state = ParseState::new(
        text,
        RunConfig {
            packrat: false,
            left_recursion: LeftRecursionStrategy::Auto,
            ..RunConfig::default()
        },
    );
    let reply = sync_to(child).parse(&mut state);
    (reply, state.input().byte_offset())
}
#[test]
fn public_sync_preserves_start_offset_across_success_empty_committed_failure_and_no_match() {
    let child = Parser::with_id(ParserId::from_raw(0x4000_0031), |state| {
        let input = state.input().clone();
        if input.byte_offset() == 2 {
            Reply::Ok {
                value: (),
                span: empty_span(&input),
                consumed: false,
                committed: true,
                rest: input,
            }
        } else {
            state.set_input(input.advance(2));
            Reply::Err {
                error: ParseError::new("戻す拒否", input.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    match run("βx", child) {
        (
            Reply::Ok {
                span,
                consumed,
                committed,
                rest,
                ..
            },
            2,
        ) => {
            assert_eq!(span.start.byte, 0);
            assert_eq!(span.end.byte, 2);
            assert!(consumed && !committed);
            assert_eq!(rest.remaining(), "x");
        }
        other => panic!("{other:?}"),
    }
    match run("x", cut_here()) {
        (
            Reply::Err {
                error,
                consumed,
                committed,
            },
            0,
        ) => {
            assert_eq!(error.message, "sync_to が空成功しました");
            assert_eq!(error.position.byte, 0);
            assert!(!consumed && !committed);
        }
        other => panic!("{other:?}"),
    }
    for (consumed, committed) in [(true, false), (false, true), (true, true)] {
        let child = Parser::with_id(ParserId::from_raw(0x4000_0032), move |state| {
            let at = state.input().position();
            let next = state.input().advance(1);
            state.set_input(next);
            Reply::Err {
                error: ParseError::new("不可逆拒否", at),
                consumed,
                committed,
            }
        });
        match run("x", child) {
            (
                Reply::Err {
                    error,
                    consumed: c,
                    committed: k,
                },
                0,
            ) => {
                assert_eq!(error.message, "不可逆拒否");
                assert_eq!((c, k), (consumed, committed));
            }
            other => panic!("{other:?}"),
        }
    }
    match run("β\n", fail("子拒否")) {
        (
            Reply::Err {
                error,
                consumed,
                committed,
            },
            0,
        ) => {
            assert_eq!(error.message, "sync_to が同期点を見つけられませんでした");
            assert_eq!(error.position.byte, 3);
            assert!(!consumed && !committed);
        }
        other => panic!("{other:?}"),
    }
}
