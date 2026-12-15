//! Compares synchronization search, restoration, and ownership with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before(sync: Parser<()>) -> Parser<()> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut cursor = start_input.clone();
        loop {
            state.set_input(cursor.clone());
            match sync.parse(state) {
                Reply::Ok {
                    rest, consumed: _, ..
                } => {
                    let progressed = start_input.byte_offset() != rest.byte_offset();
                    if !progressed {
                        let err = ParseError::new("sync_to が空成功しました", cursor.position());
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    let span = span_from_inputs(&start_input, &rest);
                    state.set_input(rest.clone());
                    return Reply::Ok {
                        value: (),
                        span,
                        consumed: true,
                        committed: false,
                        rest,
                    };
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => {
                    if consumed || committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed,
                        };
                    }
                }
            }

            if cursor.is_empty() {
                let err = ParseError::new(
                    "sync_to が同期点を見つけられませんでした",
                    cursor.position(),
                );
                state.set_input(start_input);
                return Reply::Err {
                    error: err,
                    consumed: false,
                    committed: false,
                };
            }

            if let Some((idx, ch)) = cursor.remaining().char_indices().next() {
                let step = ch.len_utf8().max(1);
                cursor = cursor.advance(idx + step);
            } else {
                let err = ParseError::new(
                    "sync_to が同期点を見つけられませんでした",
                    cursor.position(),
                );
                state.set_input(start_input);
                return Reply::Err {
                    error: err,
                    consumed: false,
                    committed: false,
                };
            }
        }
    })
}
type Events = Arc<Mutex<Vec<String>>>;
struct Probe {
    events: Events,
    source: std::sync::Weak<str>,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop-child:{}", self.source.strong_count()));
    }
}
fn observe(
    text: &str,
    offset: usize,
    mode: usize,
    target: usize,
    cfg: RunConfig,
    original: bool,
) -> (Vec<String>, Vec<String>) {
    let source: Arc<str> = Arc::from(text);
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let probe = Probe {
        events: events.clone(),
        source: Arc::downgrade(&source),
    };
    let child = Parser::with_id(ParserId::from_raw(0x4000_0030), move |state| {
        let start = state.input().clone();
        let at = start.byte_offset();
        probe
            .events
            .lock()
            .unwrap()
            .push(format!("call:{at}:{}", probe.source.strong_count()));
        let bytes = start
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = start.advance(bytes);
        state.set_input(rest.clone());
        if at >= target {
            match mode / 4 {
                0 | 1 | 2 | 5 => {
                    let rest = match mode / 4 {
                        1 => start.clone(),
                        2 => Input::from_arc_str(state.input().source.clone()).advance(offset),
                        _ => rest,
                    };
                    return Reply::Ok {
                        value: (),
                        span: start.span_to(&rest),
                        consumed: mode & 1 != 0,
                        committed: mode & 2 != 0,
                        rest,
                    };
                }
                4 => panic!("同期子panic"),
                _ => {}
            }
        }
        Reply::Err {
            error: ParseError::new("同期子拒否", start.position())
                .with_expected_tokens(["同期".to_string()]),
            consumed: mode & 1 != 0,
            committed: mode & 2 != 0,
        }
    });
    let marker = ParserId::fresh().as_u32();
    let parser = if original {
        before(child)
    } else {
        sync_to(child)
    };
    let root = parser.id();
    let after = ParserId::fresh().as_u32();
    assert_eq!(root.as_u32().wrapping_sub(marker), 1);
    assert_eq!(after.wrapping_sub(marker), 2);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), root);
    drop(cloned);
    let mut state = ParseState::new_shared(source.clone(), cfg);
    let mut observations = Vec::new();
    for _ in 0..2 {
        state.set_input(Input::from_arc_str(source.clone()).advance(offset));
        let result = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
        observations.push(match result {
            Ok(Reply::Ok {
                value: (),
                span,
                consumed,
                committed,
                rest,
            }) => format!("ok:{span:?}:{consumed}:{committed}:{rest:?}"),
            Ok(Reply::Err {
                error,
                consumed,
                committed,
            }) => format!("err:{error:?}:{consumed}:{committed}"),
            Err(_) => "panic".into(),
        });
        let mut keys: Vec<_> = state
            .memo
            .keys()
            .map(|(id, at)| (if *id == root { 0 } else { id.as_u32() }, *at))
            .collect();
        keys.sort();
        observations.push(format!(
            "{keys:?}:{:?}:{:?}:{:?}:{:?}:{}:{}",
            state.input,
            state.observer,
            state.diagnostics,
            state.cst_builder,
            Arc::strong_count(&source),
            state.recovered
        ));
    }
    drop(state);
    drop(parser);
    assert_eq!(Arc::strong_count(&source), 1);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().clone();
    (observations, log)
}
#[test]
fn sync_search_preserves_legacy_progress_restore_flags_panics_and_ownership() {
    let mut count = 0;
    for (text, offsets) in [
        ("", vec![0]),
        ("a", vec![0, 1]),
        ("ax", vec![0, 1, 2]),
        ("β\nx", vec![0, 2, 3, 4]),
        ("\0x", vec![0, 1, 2]),
        ("βx", vec![0, 2, 3]),
    ] {
        for offset in offsets {
            for mode in 0..24 {
                for target in [0, 1, 3, usize::MAX] {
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
                                    json!({"cst":cst}).as_object().unwrap().clone(),
                                );
                                assert_eq!(
                                    observe(text, offset, mode, target, cfg.clone(), true),
                                    observe(text, offset, mode, target, cfg, false),
                                    "{text:?}/{offset}/{mode}/{target}"
                                );
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 12288);
}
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
