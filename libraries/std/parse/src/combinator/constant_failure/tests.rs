//! Compares message conversion order and non-consuming failure with the original.
use super::super::*;
use std::sync::{Arc, Mutex};

fn before<T>(message: impl Into<String>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let msg = message.into();
    Parser::new(move |state| Reply::Err {
        error: ParseError::new(msg.clone(), state.input().position()),
        consumed: false,
        committed: false,
    })
}

struct Message {
    panic: bool,
    text: String,
    events: Arc<Mutex<Vec<&'static str>>>,
}
impl From<Message> for String {
    fn from(value: Message) -> Self {
        value.events.lock().unwrap().push("into");
        assert!(!value.panic, "message変換拒否");
        value.text.clone()
    }
}
impl Drop for Message {
    fn drop(&mut self) {
        self.events.lock().unwrap().push("drop-conversion");
    }
}
fn observe(
    text: &str,
    offset: usize,
    message: &str,
    cfg: RunConfig,
    original: bool,
) -> (Vec<String>, Vec<&'static str>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let value = Message {
        panic: false,
        text: message.to_string(),
        events: events.clone(),
    };
    let base = ParserId::fresh().as_u32();
    let parser: Parser<()> = if original { before(value) } else { fail(value) };
    let after = ParserId::fresh().as_u32();
    assert_eq!(parser.id().as_u32().wrapping_sub(base), 1);
    assert_eq!(after.wrapping_sub(base), 2);
    assert_eq!(*events.lock().unwrap(), vec!["into", "drop-conversion"]);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), parser.id());
    drop(cloned);
    let mut state = ParseState::new(text, cfg);
    let input = state.input().advance(offset);
    state.set_input(input);
    let mut observations = Vec::new();
    for _ in 0..2 {
        match parser.parse(&mut state) {
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                assert_eq!(error.message, message);
                assert_eq!(error.position, state.input().position());
                assert!(!consumed && !committed);
                observations.push(format!("{error:?}:{consumed}:{committed}"));
            }
            Reply::Ok { .. } => panic!("定数拒否の成功"),
        }
        assert_eq!(state.input().byte_offset(), offset);
        let diagnostics = state.take_diagnostics();
        let cst = state.take_cst();
        observations.push(format!(
            "{:?}:{diagnostics:?}:{cst:?}:{}",
            state.observer, state.recovered
        ));
    }
    drop(state);
    drop(parser);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().clone();
    (observations, log)
}
#[test]
fn constant_failure_preserves_conversion_capture_diagnostics_and_nonconsumption() {
    let mut count = 0;
    for (text, offsets) in [("", vec![0]), ("x", vec![0, 1]), ("β\n", vec![0, 2, 3])] {
        for offset in offsets {
            for message in ["", "拒否β", "x\0y"] {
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
                                observe(text, offset, message, cfg.clone(), true),
                                observe(text, offset, message, cfg, false)
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 144);
    for original in [true, false] {
        let events = Arc::new(Mutex::new(Vec::new()));
        let value = Message {
            panic: true,
            text: "変換拒否".to_string(),
            events: events.clone(),
        };
        let base = ParserId::fresh().as_u32();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if original {
                before::<()>(value)
            } else {
                fail::<()>(value)
            }
        }));
        assert!(result.is_err());
        let after = ParserId::fresh().as_u32();
        assert_eq!(after.wrapping_sub(base), 1);
        assert_eq!(*events.lock().unwrap(), vec!["into", "drop-conversion"]);
        assert_eq!(Arc::strong_count(&events), 1);
    }
}
