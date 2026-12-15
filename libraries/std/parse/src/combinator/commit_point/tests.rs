//! Compares zero-width commit and input ownership with the original implementation.
use super::super::*;
use std::sync::Arc;

fn before() -> Parser<()> {
    Parser::new(|state| Reply::Ok {
        value: (),
        span: empty_span(state.input()),
        consumed: false,
        committed: true,
        rest: state.input().clone(),
    })
}

fn observe(text: &str, offset: usize, cfg: RunConfig, original: bool) -> Vec<String> {
    let source: Arc<str> = Arc::from(text);
    let base = ParserId::fresh().as_u32();
    let parser = if original { before() } else { cut_here() };
    let after = ParserId::fresh().as_u32();
    assert_eq!(parser.id().as_u32().wrapping_sub(base), 1);
    assert_eq!(after.wrapping_sub(base), 2);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), parser.id());
    drop(cloned);
    let mut state = ParseState::new_shared(source.clone(), cfg);
    let input = state.input().advance(offset);
    state.set_input(input);
    let mut observations = Vec::new();
    for _ in 0..2 {
        match parser.parse(&mut state) {
            Reply::Ok {
                value: (),
                span,
                consumed,
                committed,
                rest,
            } => {
                assert!(!consumed && committed);
                assert_eq!(span.start, state.input().position());
                assert_eq!(span.end, span.start);
                assert_eq!(rest.byte_offset(), offset);
                observations.push(format!("ok:{span:?}:{consumed}:{committed}:{rest:?}"));
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                assert!(!consumed && !committed);
                assert_eq!(error.position, state.input().position());
                observations.push(format!("err:{error:?}:{consumed}:{committed}"));
            }
        }
        assert_eq!(state.input().byte_offset(), offset);
        let diagnostics = state.take_diagnostics();
        let cst = state.take_cst();
        observations.push(format!(
            "{:?}:{diagnostics:?}:{cst:?}:{}:{}",
            state.observer,
            state.recovered,
            Arc::strong_count(&source)
        ));
    }
    drop(state);
    drop(parser);
    assert_eq!(Arc::strong_count(&source), 1);
    observations
}
#[test]
fn zero_width_commit_preserves_span_nonconsumption_commit_and_ownership() {
    let mut count = 0;
    for (text, offsets) in [
        ("", vec![0]),
        ("x", vec![0, 1]),
        ("β\n", vec![0, 2, 3]),
        ("\0", vec![0, 1]),
    ] {
        for offset in offsets {
            for packrat in [false, true] {
                for cst in [false, true] {
                    for left_recursion in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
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
                            observe(text, offset, cfg.clone(), true),
                            observe(text, offset, cfg, false)
                        );
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, 64);
}
