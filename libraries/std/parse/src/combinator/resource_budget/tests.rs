//! Compares first-only diagnostics, priority, saturation, extraction, and observation order with the five original methods.
use super::super::*;
#[test]
fn public_parse_prioritizes_initial_input_and_preserves_ast_depth_and_saturation() {
    for packrat in [false, true] {
        for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
            for case in 0..4 {
                let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let copied = calls.clone();
                let parser = Parser::with_id(ParserId::from_raw(0x5b00_0030), move |state| {
                    copied.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Reply::Ok {
                        value: 7_i32,
                        span: empty_span(state.input()),
                        consumed: false,
                        committed: false,
                        rest: state.input().clone(),
                    }
                });
                let cfg = RunConfig {
                    packrat,
                    left_recursion: strategy,
                    profile: true,
                    ..RunConfig::default()
                }
                .with_extension("limits", |mut ext| {
                    ext.insert(
                        "max_input_bytes".into(),
                        json!(if case == 0 { 0 } else { 2 }),
                    );
                    ext.insert("max_ast_nodes".into(), json!(if case <= 1 { 0 } else { 2 }));
                    ext.insert("max_depth".into(), json!(if case <= 2 { 0 } else { 2 }));
                    ext
                });
                let mut state = ParseState::new("β", cfg);
                state.enter_dsl("外側");
                match parser.parse(&mut state) {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } => {
                        assert!(case < 3);
                        assert_eq!(
                            error.code,
                            Some(
                                [
                                    "parser.budget.input_bytes",
                                    "parser.budget.ast_nodes",
                                    "parser.budget.depth"
                                ][case]
                            )
                        );
                        assert_eq!((consumed, committed), (false, true));
                        assert_eq!(error.position.byte, 0);
                        assert!(error.source_dsl.is_none());
                        assert_eq!(
                            error.extensions["parser.resource"],
                            json!(error.code.unwrap())
                        );
                    }
                    Reply::Ok { value, .. } => {
                        assert_eq!(case, 3);
                        assert_eq!(value, 7);
                    }
                }
                assert_eq!(
                    calls.load(std::sync::atomic::Ordering::SeqCst),
                    usize::from(case == 3)
                );
                assert_eq!(state.parser_invocations, 1);
                assert_eq!(state.input().byte_offset(), 0);
            }
        }
        let mut state = ParseState::new(
            "",
            RunConfig {
                profile: true,
                ..RunConfig::default()
            },
        );
        state.backtrack_count = usize::MAX;
        state.record_backtrack();
        assert_eq!(state.backtrack_count, usize::MAX);
        assert_eq!(state.observer.as_ref().unwrap().profile.backtracks, 1);
    }
}
