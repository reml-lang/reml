//! Compares choice construction with the original implementation independently of parser dispatch.
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};
#[test]
fn public_choice_preserves_empty_single_and_short_circuit_contracts() {
    let cfg = RunConfig {
        packrat: false,
        left_recursion: LeftRecursionStrategy::Auto,
        ..RunConfig::default()
    };
    let p = choice::<()>(vec![]);
    let mut state = ParseState::new("β", cfg.clone());
    match p.parse(&mut state) {
        Reply::Err {
            error,
            consumed,
            committed,
        } => {
            assert_eq!(error.message, "選択肢がありません");
            assert_eq!(error.position.byte, 0);
            assert!(!consumed && !committed);
        }
        Reply::Ok { .. } => panic!("空列の成功"),
    }
    let child = Parser::with_id(ParserId::from_raw(0x5000_0000), |state| Reply::Ok {
        value: (),
        span: empty_span(state.input()),
        consumed: false,
        committed: false,
        rest: state.input().clone(),
    });
    let id = child.id();
    assert_eq!(choice(vec![child]).id(), id);
    for reject_committed in [false, true] {
        let events = Arc::new(Mutex::new(Vec::new()));
        let mut children = Vec::new();
        for i in 0..3 {
            let events = events.clone();
            children.push(Parser::with_id(
                ParserId::from_raw(0x5000_0000 + i),
                move |state| {
                    events.lock().unwrap().push(i);
                    if i == 0 {
                        Reply::Err {
                            error: ParseError::new("拒否", state.input().position()),
                            consumed: false,
                            committed: reject_committed,
                        }
                    } else {
                        Reply::Ok {
                            value: i,
                            span: empty_span(state.input()),
                            consumed: false,
                            committed: false,
                            rest: state.input().clone(),
                        }
                    }
                },
            ));
        }
        let p = choice(children);
        let mut state = ParseState::new("x", cfg.clone());
        let reply = p.parse(&mut state);
        assert_eq!(
            *events.lock().unwrap(),
            if reject_committed {
                vec![0]
            } else {
                vec![0, 1]
            }
        );
        match reply {
            Reply::Err { committed, .. } => assert!(reject_committed && committed),
            Reply::Ok { value, .. } => {
                assert!(!reject_committed);
                assert_eq!(value, 1);
            }
        }
    }
}
