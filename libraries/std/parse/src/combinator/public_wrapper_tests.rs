//! Runs public wrappers to check call order, values, rejection, spans, flags, input, and IDs.
use super::*;
type Calls = Arc<Mutex<Vec<(usize, usize)>>>;
fn child<T: Clone + Send + Sync + 'static>(
    role: usize,
    value: T,
    flags: [(bool, bool); 3],
    failure: usize,
    calls: Calls,
    space_counter: Option<Arc<std::sync::atomic::AtomicUsize>>,
) -> Parser<T> {
    Parser::with_id(
        ParserId::from_raw(0x4800_0000 + role as u32),
        move |state| {
            let role = if let Some(counter) = &space_counter {
                if counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    0
                } else {
                    2
                }
            } else {
                role
            };
            let input = state.input().clone();
            calls.lock().unwrap().push((role, input.byte_offset()));
            let bytes = input.remaining().chars().next().unwrap().len_utf8();
            let rest = input.advance(bytes);
            state.set_input(input.advance(input.remaining().len()));
            state.push_diagnostic(ParseError::new(format!("子{role}"), input.position()));
            if role == failure {
                Reply::Err {
                    error: ParseError::new(format!("拒否{role}"), input.position()),
                    consumed: flags[role].0,
                    committed: flags[role].1,
                }
            } else {
                Reply::Ok {
                    value: value.clone(),
                    span: input.span_to(&rest),
                    consumed: flags[role].0,
                    committed: flags[role].1,
                    rest,
                }
            }
        },
    )
}
fn cfg(packrat: bool, strategy: LeftRecursionStrategy) -> RunConfig {
    RunConfig {
        packrat,
        profile: true,
        left_recursion: strategy,
        ..RunConfig::default()
    }
}
fn composed(kind: &str) {
    let n = if matches!(kind, "preceded" | "terminated") {
        2
    } else {
        3
    };
    let mut count = 0;
    for bits in 0..(1usize << (2 * n)) {
        let flags =
            std::array::from_fn(|i| ((bits >> (2 * i)) & 1 != 0, (bits >> (2 * i + 1)) & 1 != 0));
        for failure in 0..=n {
            for (text, at) in [("abc", 0), ("βabc", 2)] {
                for packrat in [false, true] {
                    for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
                        let marker = ParserId::fresh().as_u32();
                        let parser = match kind {
                            "between" => between(
                                child(0, (), flags, failure, calls.clone(), None),
                                child(1, "中央".to_string(), flags, failure, calls.clone(), None),
                                child(2, (), flags, failure, calls.clone(), None),
                            ),
                            "delimited" => delimited(
                                child(0, 7_i32, flags, failure, calls.clone(), None),
                                child(1, "中央".to_string(), flags, failure, calls.clone(), None),
                                child(2, 9_usize, flags, failure, calls.clone(), None),
                            ),
                            "padded" => padded(
                                child(1, "中央".to_string(), flags, failure, calls.clone(), None),
                                child(
                                    0,
                                    (),
                                    flags,
                                    failure,
                                    calls.clone(),
                                    Some(Arc::new(std::sync::atomic::AtomicUsize::new(0))),
                                ),
                            ),
                            "preceded" => preceded(
                                child(0, 7_i32, flags, failure, calls.clone(), None),
                                child(1, "中央".to_string(), flags, failure, calls.clone(), None),
                            ),
                            "terminated" => terminated(
                                child(0, "中央".to_string(), flags, failure, calls.clone(), None),
                                child(1, 9_usize, flags, failure, calls.clone(), None),
                            ),
                            _ => panic!("未知公開入口"),
                        };
                        let fresh = n as u32 - 1;
                        assert_eq!(parser.id().as_u32().wrapping_sub(marker), fresh);
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), fresh + 1);
                        let mut state = ParseState::new(text, cfg(packrat, strategy));
                        state.set_input(state.input().advance(at));
                        let reply = parser.parse(&mut state);
                        let guarded = strategy == LeftRecursionStrategy::Off;
                        if guarded {
                            match reply {
                                Reply::Err {
                                    error,
                                    consumed,
                                    committed,
                                } => {
                                    assert_eq!(error.message, LEFT_RECURSION_MESSAGE);
                                    assert!(!consumed);
                                    assert_eq!(committed, strategy == LeftRecursionStrategy::Off);
                                }
                                _ => panic!("同ID委譲の既存拒否期待"),
                            };
                            assert!(calls.lock().unwrap().is_empty());
                            assert_eq!(state.input().byte_offset(), at);
                        } else {
                            let steps = if failure < n { failure + 1 } else { n };
                            assert_eq!(
                                *calls.lock().unwrap(),
                                (0..steps).map(|i| (i, at + i)).collect::<Vec<_>>()
                            );
                            assert_eq!(state.diagnostics.len(), steps);
                            let combined = flags[..steps]
                                .iter()
                                .fold((false, false), |old, new| (old.0 || new.0, old.1 || new.1));
                            if failure == n {
                                match reply {
                                    Reply::Ok {
                                        value,
                                        span,
                                        consumed,
                                        committed,
                                        rest,
                                    } => {
                                        assert_eq!(value, "中央");
                                        assert_eq!((span.start.byte, span.end.byte), (at, at + n));
                                        assert_eq!((consumed, committed), combined);
                                        assert_eq!(rest.byte_offset(), at + n);
                                        assert_eq!(state.input().byte_offset(), at + n);
                                    }
                                    _ => panic!("成功期待"),
                                }
                            } else {
                                match reply {
                                    Reply::Err {
                                        error,
                                        consumed,
                                        committed,
                                    } => {
                                        assert_eq!(error.message, format!("拒否{failure}"));
                                        assert_eq!(error.position.byte, at + failure);
                                        assert_eq!((consumed, committed), combined);
                                        assert_eq!(state.input().byte_offset(), at);
                                    }
                                    _ => panic!("子拒否期待"),
                                }
                            }
                        }
                        assert_eq!(state.backtrack_count, 0);
                        assert!(state.budget_error.is_none());
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, if n == 2 { 384 } else { 2048 });
}
#[test]
fn public_between_preserves_child_order_middle_value_and_boundary_rejection() {
    composed("between");
}
#[test]
fn public_preceded_discards_prefix_and_restores_input_on_failure() {
    composed("preceded");
}
#[test]
fn public_terminated_discards_suffix_and_restores_input_on_failure() {
    composed("terminated");
}
#[test]
fn public_delimited_preserves_mixed_child_order_middle_result_and_failure_restore() {
    composed("delimited");
}
#[test]
fn public_padded_uses_same_space_parser_on_both_sides_and_keeps_middle_value() {
    composed("padded");
}

fn unary(kind: &str) {
    let mut count = 0;
    for flags in [(false, false), (true, false), (false, true), (true, true)] {
        for failure in [false, true] {
            for packrat in [false, true] {
                for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                    for (text, at) in [("abc", 0), ("βabc", 2)] {
                        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
                        let term = child(
                            0,
                            "値".to_string(),
                            [flags; 3],
                            if failure { 0 } else { 1 },
                            calls.clone(),
                            None,
                        );
                        let marker = ParserId::fresh().as_u32();
                        let mut state = ParseState::new(text, cfg(packrat, strategy));
                        state.set_input(state.input().advance(at));
                        match kind {
                            "lookahead" => {
                                let parser = lookahead(term);
                                assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                                match parser.parse(&mut state) {
                                    Reply::Ok {
                                        value,
                                        span,
                                        consumed,
                                        committed,
                                        rest,
                                    } => {
                                        assert!(!failure);
                                        assert_eq!(value, "値");
                                        assert_eq!((span.start.byte, span.end.byte), (at, at + 1));
                                        assert_eq!((consumed, committed), (false, false));
                                        assert_eq!(rest.byte_offset(), at);
                                    }
                                    Reply::Err {
                                        error,
                                        consumed,
                                        committed,
                                    } => {
                                        assert!(failure);
                                        assert_eq!(error.message, "拒否0");
                                        assert_eq!((consumed, committed), (false, flags.1));
                                    }
                                }
                                assert_eq!(state.input().byte_offset(), at);
                            }
                            "not_followed_by" => {
                                let parser = not_followed_by(term);
                                assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                                match parser.parse(&mut state) {
                                    Reply::Ok {
                                        value,
                                        span,
                                        consumed,
                                        committed,
                                        rest,
                                    } => {
                                        let _: () = value;
                                        assert!(failure && !flags.0 && !flags.1);
                                        assert_eq!((span.start.byte, span.end.byte), (at, at));
                                        assert_eq!((consumed, committed), (false, false));
                                        assert_eq!(rest.byte_offset(), at);
                                    }
                                    Reply::Err {
                                        error,
                                        consumed,
                                        committed,
                                    } => {
                                        if failure {
                                            assert!(flags.0 || flags.1);
                                            assert_eq!(error.message, "拒否0");
                                            assert_eq!((consumed, committed), flags);
                                        } else {
                                            assert_eq!(
                                                error.message,
                                                "後続禁止のパターンにマッチしました"
                                            );
                                            assert_eq!((consumed, committed), (false, false));
                                        }
                                    }
                                }
                                assert_eq!(state.input().byte_offset(), at);
                            }
                            "spanned" => {
                                let parser = spanned(term);
                                assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                                match parser.parse(&mut state) {
                                    Reply::Ok {
                                        value: (value, copy),
                                        span,
                                        consumed,
                                        committed,
                                        rest,
                                    } => {
                                        assert!(!failure);
                                        assert_eq!(value, "値");
                                        assert_eq!(copy, span);
                                        assert_eq!((span.start.byte, span.end.byte), (at, at + 1));
                                        assert_eq!((consumed, committed), flags);
                                        assert_eq!(rest.byte_offset(), at + 1);
                                        assert_eq!(state.input().byte_offset(), at + 1);
                                    }
                                    Reply::Err {
                                        error,
                                        consumed,
                                        committed,
                                    } => {
                                        assert!(failure);
                                        assert_eq!(error.message, "拒否0");
                                        assert_eq!((consumed, committed), flags);
                                        assert_eq!(state.input().byte_offset(), text.len());
                                    }
                                }
                            }
                            _ => panic!("未知公開入口"),
                        }
                        assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
                        assert_eq!(*calls.lock().unwrap(), vec![(0, at)]);
                        assert_eq!(state.diagnostics.len(), 1);
                        assert!(state.budget_error.is_none());
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, 64);
}
#[test]
fn public_lookahead_preserves_span_without_consumption_and_restores_input() {
    unary("lookahead");
}
#[test]
fn public_not_followed_by_preserves_committed_failure_diagnostic_and_restore() {
    unary("not_followed_by");
}
#[test]
fn public_spanned_returns_matching_span_and_preserves_failure_input() {
    unary("spanned");
}
#[test]
fn public_position_returns_zero_width_span_shared_input_and_one_fresh_id() {
    let mut count = 0;
    for (text, at) in [
        ("", 0),
        ("abc", 0),
        ("βabc", 2),
        ("β\nx", 3),
        ("\0x", 1),
        ("終", 3),
    ] {
        for packrat in [false, true] {
            for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                let marker = ParserId::fresh().as_u32();
                let parser = position();
                assert_eq!(parser.id().as_u32().wrapping_sub(marker), 1);
                assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
                let mut state = ParseState::new(text, cfg(packrat, strategy));
                state.set_input(state.input().advance(at));
                let input = state.input().clone();
                let references = Arc::strong_count(&input.source);
                match parser.parse(&mut state) {
                    Reply::Ok {
                        value,
                        span,
                        consumed,
                        committed,
                        rest,
                    } => {
                        assert_eq!(value, span);
                        assert_eq!(span, empty_span(&input));
                        assert_eq!((consumed, committed), (false, false));
                        assert_eq!(rest, input);
                        assert!(Arc::ptr_eq(&rest.source, &input.source));
                    }
                    _ => panic!("位置成功期待"),
                };
                assert_eq!(state.input(), &input);
                assert!(state.diagnostics.is_empty());
                assert!(state.budget_error.is_none());
                assert_eq!(
                    Arc::strong_count(&input.source),
                    references + usize::from(packrat)
                );
                count += 1;
            }
        }
    }
    assert_eq!(count, 24);
}
