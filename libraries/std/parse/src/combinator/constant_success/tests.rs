//! Compares value cloning, panic, drops, and non-consuming replies with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

fn before<T>(value: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    Parser::new(move |state| Reply::Ok {
        value: value.clone(),
        span: empty_span(state.input()),
        consumed: false,
        committed: false,
        rest: state.input().clone(),
    })
}

type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Value {
    events: Events,
    panic_at: usize,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = {
            let mut events = self.events.lock().unwrap();
            events.0 += 1;
            let serial = events.0;
            events.1.push(format!("clone:{serial}"));
            serial
        };
        assert_ne!(serial, self.panic_at, "定数値Clone拒否");
        Self {
            events: self.events.clone(),
            panic_at: self.panic_at,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push("drop".to_string());
    }
}

fn observe(
    text: &str,
    offset: usize,
    panic_at: usize,
    cfg: RunConfig,
    original: bool,
) -> (Vec<String>, Vec<String>) {
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let value = Value {
        events: events.clone(),
        panic_at,
    };
    let base = ParserId::fresh().as_u32();
    let parser = if original { before(value) } else { ok(value) };
    let after = ParserId::fresh().as_u32();
    assert_eq!(parser.id().as_u32().wrapping_sub(base), 1);
    assert_eq!(after.wrapping_sub(base), 2);
    let cloned = parser.clone();
    assert_eq!(parser.id(), cloned.id());
    drop(cloned);
    assert_eq!(events.lock().unwrap().0, 0);
    let mut state = ParseState::new(text, cfg);
    let input = state.input().advance(offset);
    state.set_input(input);
    let mut observations = Vec::new();
    for _ in 0..2 {
        match catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state))) {
            Ok(reply) => match reply {
                Reply::Ok {
                    value,
                    span,
                    consumed,
                    committed,
                    rest,
                } => {
                    assert!(!consumed && !committed);
                    assert_eq!(span.start, state.input().position());
                    assert_eq!(span.end, span.start);
                    assert_eq!(rest.byte_offset(), offset);
                    observations.push(format!("{span:?}:{consumed}:{committed}:{rest:?}"));
                    drop(value);
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => observations.push(format!("err:{error:?}:{consumed}:{committed}")),
            },
            Err(_) => observations.push("panic".to_string()),
        }
        assert_eq!(state.input().byte_offset(), offset);
        let diagnostics = state.take_diagnostics();
        let cst = state.take_cst();
        observations.push(format!(
            "{:?}:{diagnostics:?}:{cst:?}:{:?}",
            state.observer, state.recovered
        ));
    }
    drop(state);
    drop(parser);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().1.clone();
    (observations, log)
}

#[test]
fn constant_success_clones_value_without_consumption_and_releases_it_on_panic() {
    let mut cases = 0;
    for (text, offsets) in [("", vec![0]), ("x", vec![0, 1]), ("β\n", vec![0, 2, 3])] {
        for offset in offsets {
            for panic_at in [0, 1, 2, 3] {
                for packrat in [false, true] {
                    for cst in [false, true] {
                        for left_recursion in
                            [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                        {
                            let mut cfg = RunConfig {
                                packrat,
                                profile: true,
                                left_recursion,
                                ..RunConfig::default()
                            };
                            cfg.extensions.insert(
                                "parse".into(),
                                serde_json::json!({"cst":cst}).as_object().unwrap().clone(),
                            );
                            assert_eq!(
                                observe(text, offset, panic_at, cfg.clone(), true),
                                observe(text, offset, panic_at, cfg, false)
                            );
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 192);
    for parser in [ok(()), rule("定数成功の空白ID", ok(()))] {
        assert_eq!(parser.space_id(), parser.id());
        assert_eq!(parser.clone().space_id(), parser.space_id());
    }
}
