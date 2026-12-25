//! Compares depth, progress, side effects, and ownership with the original synchronization and panic recovery paths.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Probe {
    name: &'static str,
    events: Events,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .1
            .push(format!("drop-parser:{}", self.name));
    }
}

fn delimiter(name: &'static str, id: u32, ch: char, mode: usize, events: Events) -> Parser<()> {
    let probe = Probe { name, events };
    Parser::with_id(ParserId::from_raw(id), move |state| {
        probe.events.lock().unwrap().1.push(format!(
            "{name}:{}:{}:{}:{}",
            state.input().byte_offset(),
            state.recoveries,
            state.recover_resync_bytes,
            state.diagnostics.len()
        ));
        let input = state.input().clone();
        let matched = input.remaining().starts_with(ch);
        let bytes = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(if mode == 1 || mode == 2 { 0 } else { bytes });
        state.set_input(rest.clone());
        if matched || mode == 1 || mode == 2 {
            if mode == 6 {
                panic!("子delimiter panic");
            }
            if mode == 4 || mode == 5 {
                return Reply::Err {
                    error: ParseError::new(name, input.position()).with_note("子note"),
                    consumed: mode == 4,
                    committed: mode == 5,
                };
            }
            if mode == 7 {
                state.set_input(input.advance(input.remaining().len()));
                state.push_diagnostic(ParseError::new("子副作用", input.position()));
                state.meta_registry.register(
                    ParserId::from_raw(id),
                    ParserMetaKind::Token,
                    name,
                    None,
                );
                let span = input.span_to(&rest);
                state.record_semantic_token(name, span.clone());
                state.record_cst_token(name.into(), input.remaining()[..bytes].into(), span);
            }
            return Reply::Ok {
                value: (),
                span: input.span_to(&rest),
                consumed: mode != 1 && mode != 3,
                committed: true,
                rest,
            };
        }
        Reply::Err {
            error: ParseError::new(name, input.position()),
            consumed: false,
            committed: false,
        }
    })
}
fn configured(packrat: bool, cst: bool, strategy: LeftRecursionStrategy) -> RunConfig {
    let mut cfg = RunConfig {
        packrat,
        profile: true,
        left_recursion: strategy,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    cfg
}
#[test]
fn block_sync_preserves_zero_depth_saturation_nonconsumption_and_rewind() {
    for depth in [0, 1, 2, usize::MAX] {
        let mut old = depth;
        let before = if old == 0 {
            true
        } else {
            old = old.saturating_sub(1);
            old == 0
        };
        let mut now = depth;
        assert_eq!(before, super::closes(&mut now));
        assert_eq!(old, now);
    }
    let start = Input::new("abcd").advance(2);
    for (consumed, at, expected) in [
        (false, 0, false),
        (false, 2, false),
        (false, 4, false),
        (true, 0, true),
        (true, 2, false),
        (true, 4, true),
    ] {
        let rest = Input::new("abcd").advance(at);
        assert_eq!(expected, super::progressed(&start, &rest, consumed));
    }
    let cfg = configured(false, false, LeftRecursionStrategy::Auto);
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let parser = panic_block_sync(
        delimiter("open", 0x4000_0080, '(', 0, events.clone()),
        delimiter("close", 0x4000_0081, ')', 0, events),
    );
    let mut state = ParseState::new("((β\n))tail", cfg);
    match parser.parse(&mut state) {
        Reply::Ok {
            span,
            consumed,
            committed,
            rest,
            ..
        } => {
            assert!(consumed && !committed);
            assert_eq!(span.start.byte, 0);
            assert_eq!(span.end.byte, 7);
            assert_eq!(rest.remaining(), "tail");
            assert_eq!(state.input().byte_offset(), 7);
        }
        other => panic!("{other:?}"),
    }
}
