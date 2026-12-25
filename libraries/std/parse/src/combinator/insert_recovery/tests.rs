//! Compares the original implementation and public wrapper for unused until, conversion, recovery, and ownership.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
type Events = Arc<Mutex<(usize, Vec<String>)>>;

struct Token {
    text: String,
    panic: bool,
    events: Events,
}
impl From<Token> for String {
    fn from(token: Token) -> Self {
        token.events.lock().unwrap().1.push("token-convert".into());
        assert!(!token.panic, "token変換panic");
        token.text.clone()
    }
}
impl Drop for Token {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push("token-drop".into());
    }
}
#[test]
fn public_insertion_recovery_preserves_nonconsumption_fixit_rejection_flags_and_saturation() {
    let cfg = RunConfig {
        packrat: false,
        profile: true,
        left_recursion: LeftRecursionStrategy::Auto,
        ..RunConfig::default()
    };
    let until = Parser::with_id(ParserId::from_raw(0x4000_0054), |_| {
        panic!("未使用untilのparse")
    });
    let child = Parser::with_id(ParserId::from_raw(0x4000_0055), |state| {
        let position = state.input().position();
        let rest = state.input().advance(2);
        state.set_input(rest);
        Reply::Err {
            error: ParseError::new("元", position).with_note("元note"),
            consumed: true,
            committed: true,
        }
    });
    let parser = recover_with_insert(child, until, "β", String::from("既定"));
    let mut state = ParseState::new("βx", cfg.clone());
    state.recover_config.mode = RecoverMode::Collect;
    state.recoveries = usize::MAX;
    state.dsl_stack.push("外側".into());
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            assert_eq!(value, "既定");
            assert_eq!(span.start.byte, 0);
            assert_eq!(span.start, span.end);
            assert!(!consumed && !committed);
            assert_eq!(rest.remaining(), "βx");
        }
        other => panic!("{other:?}"),
    }
    assert!(state.recovered);
    assert_eq!(state.recoveries, usize::MAX);
    assert_eq!(state.recover_resync_bytes, 0);
    assert_eq!(state.diagnostics.len(), 1);
    let diagnostic = &state.diagnostics[0];
    assert_eq!(diagnostic.source_dsl, Some("外側".into()));
    assert_eq!(
        diagnostic.fixits,
        vec![ParseFixIt::InsertToken { token: "β".into() }]
    );
    assert_eq!(diagnostic.notes, vec!["元note".to_string()]);
    let meta = diagnostic.recover.as_ref().unwrap();
    assert_eq!(meta.action, Some(RecoverAction::Insert));
    assert_eq!(meta.inserted, Some("β".into()));
    assert!(meta.sync.is_none());
    let parser =
        fail::<String>("元")
            .cut()
            .recover_with_insert(cut_here(), "x", String::from("既定"));
    let mut state = ParseState::new("x", cfg);
    state.recover_config.mode = RecoverMode::Off;
    match parser.parse(&mut state) {
        Reply::Err {
            error,
            consumed,
            committed,
        } => {
            assert_eq!(error.message, "元");
            assert!(!consumed && committed);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(state.input().byte_offset(), 0);
    assert!(!state.recovered);
    assert!(state.diagnostics.is_empty());
}
