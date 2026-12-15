//! Compares the original wrapper's entry, callback, exit, and remaining stack after panic.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Runs the parser with parent DSL metadata.
fn before_with_embedded<T>(parent_id: impl Into<String>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let parent_id = parent_id.into();
    Parser::new(move |state| {
        state.enter_embedded_parent_dsl(&parent_id);
        let reply = parser.parse(state);
        state.exit_embedded_parent_dsl();
        reply
    })
}

fn execute(
    before: bool,
    case: (usize, bool, bool, bool, bool, ParserId, ParserId, ParserId),
) -> (String, String, Vec<String>) {
    let (response, packrat, nested, base, eof, child_id, inner_id, outer_id) = case;
    let trace = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::clone(&trace);
    let child = Parser::with_id(child_id, move |state| {
        events
            .lock()
            .unwrap()
            .push(format!("{:?}", state.current_embedded_parent_dsl_path()));
        if response == 2 {
            panic!("固定parent callback panic");
        }
        if response == 1 {
            return Reply::Err {
                error: ParseError::new("固定拒否", state.input().position()),
                consumed: false,
                committed: true,
            };
        }
        let input = state.input().clone();
        Reply::Ok {
            value: 7usize,
            span: empty_span(&input),
            consumed: false,
            committed: false,
            rest: input,
        }
    });
    let wrap = |parent, parser| {
        if before {
            before_with_embedded(parent, parser)
        } else {
            with_embedded(parent, parser)
        }
    };
    let child = if nested {
        let mut inner = wrap("inner", child);
        inner.id = inner_id;
        inner
    } else {
        child
    };
    let mut parser = wrap("outer", child);
    parser.id = outer_id;
    let mut state = ParseState::new(
        "β",
        RunConfig {
            packrat,
            require_eof: eof,
            profile: true,
            left_recursion: crate::run_config::LeftRecursionStrategy::Off,
            ..RunConfig::default()
        },
    );
    if base {
        state.set_embedded_parent_dsl_path(vec!["base".into()]);
    }
    let result = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
    let description = match &result {
        Ok(r) => format!("{r:?}"),
        Err(_) => "panic".into(),
    };
    let projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{}",
        state.current_embedded_parent_dsl_path(),
        state.dsl_stack,
        state.input(),
        state.observer,
        state.memo.len()
    );
    drop(result);
    drop(state);
    drop(parser);
    let events = trace.lock().unwrap().clone();
    (description, projection, events)
}

#[test]
fn parent_wrapper_preserves_nested_stack_on_success_rejection_and_panic() {
    let mut cases = 0;
    for response in 0..3 {
        for packrat in [false, true] {
            for nested in [false, true] {
                for base in [false, true] {
                    for eof in [false, true] {
                        let child = ParserId::fresh();
                        let inner = ParserId::fresh();
                        let outer = ParserId::fresh();
                        assert_eq!(
                            execute(
                                false,
                                (response, packrat, nested, base, eof, child, inner, outer)
                            ),
                            execute(
                                true,
                                (response, packrat, nested, base, eof, child, inner, outer)
                            )
                        );
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 48);
}
