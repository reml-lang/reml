//! Compares choice construction with the original implementation independently of parser dispatch.
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

fn before<T>(parsers: Vec<Parser<T>>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    parsers
        .into_iter()
        .reduce(|acc, p| acc.or(p))
        .unwrap_or_else(|| fail("選択肢がありません"))
}
type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Value {
    serial: usize,
    index: usize,
    panic_at: usize,
    events: Events,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let n = {
            let mut e = self.events.lock().unwrap();
            e.0 += 1;
            let n = e.0;
            e.1.push(format!("clone:{}->{n}", self.serial));
            n
        };
        assert_ne!(n, self.panic_at, "値clone panic");
        Self {
            serial: n,
            index: self.index,
            panic_at: self.panic_at,
            events: self.events.clone(),
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .1
            .push(format!("drop-value:{}:{}", self.index, self.serial));
    }
}
struct Probe {
    index: usize,
    events: Events,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .1
            .push(format!("drop-child:{}", self.index));
    }
}
fn observe(
    text: &str,
    len: usize,
    success: usize,
    mode: usize,
    panic_at: usize,
    cfg: RunConfig,
    original: bool,
) -> (String, Vec<String>) {
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let mut children = Vec::new();
    let mut weak = Vec::new();
    for index in 0..len {
        let probe = Probe {
            index,
            events: events.clone(),
        };
        let value = Value {
            serial: 0,
            index,
            panic_at,
            events: events.clone(),
        };
        let parser = Parser::with_id(
            ParserId::from_raw(0x5000_0000 + index as u32),
            move |state| {
                probe
                    .events
                    .lock()
                    .unwrap()
                    .1
                    .push(format!("parse:{index}:{:?}", state.input().position()));
                let start = state.input().clone();
                let bytes = start
                    .remaining()
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(0);
                let rest = start.advance(bytes);
                state.set_input(rest.clone());
                if index == success {
                    Reply::Ok {
                        value: value.clone(),
                        span: start.span_to(&rest),
                        consumed: bytes > 0,
                        committed: mode == 3,
                        rest,
                    }
                } else {
                    Reply::Err {
                        error: ParseError::new(format!("子{index}拒否"), start.position()),
                        consumed: mode & 1 != 0,
                        committed: mode & 2 != 0,
                    }
                }
            },
        );
        weak.push(Arc::downgrade(&parser.f));
        children.push(parser);
    }
    let base = ParserId::fresh().as_u32();
    let parser = if original {
        before(children)
    } else {
        choice(children)
    };
    let after = ParserId::fresh().as_u32();
    let fresh = if len == 0 { 1 } else { len - 1 };
    assert_eq!(after.wrapping_sub(base) - 1, fresh as u32);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), parser.id());
    drop(cloned);
    let normalize = |id: ParserId| {
        let n = id.as_u32();
        if n >= 0x4000_0000 {
            n
        } else {
            n.wrapping_sub(base)
        }
    };
    let root = normalize(parser.id());
    let mut state = ParseState::new(text, cfg);
    let mut observations = Vec::new();
    for _ in 0..2 {
        let shown = match catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state))) {
            Ok(Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }) => {
                let out = format!(
                    "ok:{}:{}:{span:?}:{consumed}:{committed}:{rest:?}",
                    value.index, value.serial
                );
                drop(value);
                out
            }
            Ok(Reply::Err {
                error,
                consumed,
                committed,
            }) => format!("err:{error:?}:{consumed}:{committed}"),
            Err(_) => "panic".into(),
        };
        observations.push(shown);
        state.set_input(Input::new(text));
    }
    let mut keys: Vec<_> = state
        .memo
        .keys()
        .map(|(id, at)| (normalize(*id), *at))
        .collect();
    keys.sort();
    let refs: Vec<_> = weak.iter().map(std::sync::Weak::strong_count).collect();
    let shown = format!(
        "{observations:?}:{root}:{fresh}:{keys:?}:{refs:?}:{:?}:{:?}:{:?}:{:?}:{:?}",
        state.input(),
        state.observer,
        state.diagnostics,
        state.cst_builder,
        state.observed_tokens
    );
    let begin = events.lock().unwrap().1.len();
    drop(state);
    let end = events.lock().unwrap().1.len();
    drop(parser);
    assert!(weak.iter().all(|w| w.strong_count() == 0));
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().1.clone();
    let mut memo = log[begin..end].to_vec();
    assert!(memo.iter().all(|s| s.starts_with("drop-value:")));
    memo.sort();
    let mut ordered = log[..begin].to_vec();
    ordered.push(format!("memo-drop:{memo:?}"));
    ordered.extend_from_slice(&log[end..]);
    (shown, ordered)
}
#[test]
fn choice_preserves_left_fold_empty_rejection_single_id_and_ownership() {
    let mut count = 0;
    for text in ["", "x", "β\n"] {
        for len in 0..4 {
            for success in 0..4 {
                for mode in 0..4 {
                    for panic_at in [0, 1, 2] {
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
                                        observe(
                                            text,
                                            len,
                                            success,
                                            mode,
                                            panic_at,
                                            cfg.clone(),
                                            true
                                        ),
                                        observe(text, len, success, mode, panic_at, cfg, false),
                                        "{text:?}/{len}/{success}/{mode}/{panic_at}"
                                    );
                                    count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 4608);
}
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
