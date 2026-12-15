//! Compares the original implementation and public wrapper for unused until, conversion, recovery, and ownership.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    _until: Parser<()>,
    token: impl Into<String>,
    with: T,
) -> Parser<T> {
    let token = token.into();
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            ok @ Reply::Ok { .. } => ok,
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                state.set_input(start_input.clone());
                if state.recover_config.mode != RecoverMode::Collect
                    || state.recover_limits_exceeded()
                    || state
                        .recover_config
                        .max_diagnostics
                        .is_some_and(|limit| state.diagnostics.len() >= limit)
                {
                    return Reply::Err {
                        error,
                        consumed,
                        committed,
                    };
                }
                let recover =
                    RecoverMeta::collect(RecoverAction::Insert).with_inserted(token.clone());
                let diagnostic = error
                    .with_recover(recover)
                    .with_fixit(ParseFixIt::InsertToken {
                        token: token.clone(),
                    });
                state.push_diagnostic(diagnostic);
                state.record_recovery();
                state.recoveries = state.recoveries.saturating_add(1);
                state.recovered = true;
                Reply::Ok {
                    value: with.clone(),
                    span: empty_span(&start_input),
                    consumed: false,
                    committed: false,
                    rest: start_input,
                }
            }
        }
    })
}
fn before_wrapper<T: Clone + Send + Sync + 'static>(
    parser: Parser<T>,
    until: Parser<()>,
    token: impl Into<String>,
    with: T,
) -> Parser<T> {
    before(parser, until, token, with)
}
type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Value {
    serial: usize,
    panic_at: usize,
    events: Events,
    source: std::sync::Weak<str>,
    packrat: bool,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = {
            let mut log = self.events.lock().unwrap();
            log.0 += 1;
            let n = log.0;
            log.1.push(format!(
                "clone:{}->{n}:{}",
                self.serial,
                self.source.strong_count()
            ));
            n
        };
        assert_ne!(serial, self.panic_at, "回復値clone panic");
        Self {
            serial,
            panic_at: self.panic_at,
            events: self.events.clone(),
            source: self.source.clone(),
            packrat: self.packrat,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push(format!(
            "drop-value:{}:{}",
            self.serial,
            if self.packrat {
                0
            } else {
                self.source.strong_count()
            }
        ));
    }
}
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
fn policy(state: &mut ParseState, case: usize) {
    state.recover_config = RecoverConfig {
        mode: if case == 0 {
            RecoverMode::Off
        } else {
            RecoverMode::Collect
        },
        notes: case & 1 != 0,
        ..RecoverConfig::default()
    };
    match case {
        2 => state.recover_config.max_diagnostics = Some(0),
        3 => state.recover_config.max_recoveries = Some(0),
        4 => state.recover_config.max_resync_bytes = Some(0),
        5 => {
            state.recover_config.max_diagnostics = Some(1);
            state.recover_config.max_recoveries = Some(1);
            state.recover_config.max_resync_bytes = Some(1);
        }
        6 => {
            state.recover_config.max_diagnostics = Some(2);
            state.recover_config.max_recoveries = Some(2);
            state.recover_config.max_resync_bytes = Some(4);
            state.recover_config.sync_tokens = vec!["x".into(), "β".into(), "\n".into()];
            state.recoveries = 1;
            state.recover_resync_bytes = 1;
            state
                .diagnostics
                .push(ParseError::new("既存診断", state.input().position()));
        }
        7 => {
            state.recover_config.sync_tokens = vec!["先".into(), "x".into()];
            state.recoveries = usize::MAX;
            state.recover_resync_bytes = usize::MAX;
        }
        _ => {}
    }
    state.dsl_stack.push("外側DSL".into());
}
fn observe(
    text: &str,
    offset: usize,
    case: (usize, usize, usize),
    cfg: RunConfig,
    entry: (bool, bool),
    token_text: &str,
) -> (String, Vec<String>) {
    let (term_mode, policy_case, panic_at) = case;
    let (original, wrapper) = entry;
    let source: Arc<str> = Arc::from(text);
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let value = Value {
        serial: 0,
        panic_at,
        events: events.clone(),
        source: Arc::downgrade(&source),
        packrat: cfg.packrat,
    };
    let fallback = Value {
        serial: 100,
        panic_at,
        events: events.clone(),
        source: Arc::downgrade(&source),
        packrat: cfg.packrat,
    };
    let probe = Probe {
        name: "term",
        events: events.clone(),
    };
    let term = Parser::with_id(ParserId::from_raw(0x4000_0040), move |state| {
        probe.events.lock().unwrap().1.push(format!(
            "term:{}:{}:{}",
            state.input().byte_offset(),
            state.recoveries,
            state.recover_resync_bytes
        ));
        if term_mode == 5 {
            panic!("初回parse panic");
        }
        let input = state.input().clone();
        let step = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(step);
        state.set_input(rest.clone());
        state.meta_registry.register(
            ParserId::from_raw(0x4000_0040),
            ParserMetaKind::Rule,
            "初回",
            None,
        );
        if term_mode == 0 {
            return Reply::Ok {
                value: value.clone(),
                span: input.span_to(&rest),
                consumed: step > 0,
                committed: true,
                rest,
            };
        }
        if term_mode == 6 {
            state.recover_config.mode = RecoverMode::Collect;
            state.recover_config.notes = true;
            state.recoveries = state.recoveries.saturating_add(1);
        }
        let mut error = ParseError::new("初回拒否", input.position())
            .with_expected_tokens(["値".to_string()])
            .with_note("元note");
        if term_mode == 7 {
            error.source_dsl = Some("内側DSL".into());
            error = error
                .with_fixit(ParseFixIt::InsertToken {
                    token: "元".into()
                })
                .with_extension("元", json!({"flag":true}));
        }
        Reply::Err {
            error,
            consumed: term_mode == 2 || term_mode == 4,
            committed: term_mode == 3 || term_mode == 4,
        }
    });
    let probe = Probe {
        name: "unused",
        events: events.clone(),
    };
    let until = Parser::with_id(ParserId::from_raw(0x4000_0051), move |_state| {
        let _ = &probe;
        panic!("未使用untilを実行してはならない");
    });
    let term_weak = Arc::downgrade(&term.f);
    let sync_weak = Arc::downgrade(&until.f);
    let named = Token {
        text: token_text.into(),
        panic: false,
        events: events.clone(),
    };
    let marker = ParserId::fresh().as_u32();
    let parser = match (original, wrapper) {
        (true, false) => before(term, until, named, fallback),
        (true, true) => before_wrapper(term, until, named, fallback),
        (false, false) => term.recover_with_insert(until, named, fallback),
        (false, true) => recover_with_insert(term, until, named, fallback),
    };
    assert_eq!(sync_weak.strong_count(), 0);
    let root = parser.id();
    assert_eq!(root.as_u32().wrapping_sub(marker), 1);
    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 2);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), root);
    drop(cloned);
    let mut state = ParseState::new_shared(source.clone(), cfg);
    policy(&mut state, policy_case);
    let mut observations = Vec::new();
    for _ in 0..2 {
        state.set_input(Input::from_arc_str(source.clone()).advance(offset));
        let shown = match catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state))) {
            Ok(Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }) => {
                let s = format!(
                    "ok:{}:{span:?}:{consumed}:{committed}:{rest:?}",
                    value.serial
                );
                drop(value);
                s
            }
            Ok(Reply::Err {
                error,
                consumed,
                committed,
            }) => format!("err:{error:?}:{consumed}:{committed}"),
            Err(_) => "panic".into(),
        };
        let mut keys: Vec<_> = state
            .memo
            .keys()
            .map(|(id, at)| (if *id == root { 0 } else { id.as_u32() }, *at))
            .collect();
        keys.sort();
        observations.push(format!(
            "{shown}:{keys:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{}:{}:{}:{}",
            state.input(),
            state.recover_config,
            state.diagnostics,
            state.observer,
            state.meta_registry,
            state.cst_builder,
            state.recoveries,
            state.recover_resync_bytes,
            state.recovered,
            state.parser_invocations,
            state.backtrack_count,
            source.as_ref()
        ));
        observations.push(format!(
            "refs:{}:{}:{}:{}:observed={:?}:stack={:?}",
            Arc::strong_count(&source),
            term_weak.strong_count(),
            sync_weak.strong_count(),
            Arc::strong_count(&parser.f),
            state.observed_tokens,
            state.dsl_stack
        ));
    }
    let start = events.lock().unwrap().1.len();
    drop(state);
    let end = events.lock().unwrap().1.len();
    drop(parser);
    assert_eq!(Arc::strong_count(&source), 1);
    assert_eq!(term_weak.strong_count(), 0);
    assert_eq!(sync_weak.strong_count(), 0);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().1.clone();
    let mut teardown = log[start..end].to_vec();
    assert!(teardown.iter().all(|s| s.starts_with("drop-value:")));
    teardown.sort();
    let mut ordered = log[..start].to_vec();
    ordered.push(format!("memo-drop:{teardown:?}"));
    ordered.extend_from_slice(&log[end..]);
    (format!("{observations:?}"), ordered)
}
#[test]
fn insertion_recovery_preserves_unused_until_conversion_value_clones_and_ownership() {
    let mut count = 0;
    for (text, offset) in [
        ("", 0),
        ("ax", 0),
        ("β\nx", 0),
        ("βx", 2),
        ("\0x", 0),
        ("xrest", 0),
    ] {
        for term in 0..8 {
            for token_text in ["", "x", "β\n\0"] {
                for policy in 0..8 {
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
                                    let case = (term, policy, panic_at);
                                    for wrapper in [false, true] {
                                        assert_eq!(
                                            observe(
                                                text,
                                                offset,
                                                case,
                                                cfg.clone(),
                                                (true, wrapper),
                                                token_text
                                            ),
                                            observe(
                                                text,
                                                offset,
                                                case,
                                                cfg.clone(),
                                                (false, wrapper),
                                                token_text
                                            ),
                                            "{text:?}/{offset}/{case:?}/{wrapper}/{token_text:?}"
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
    }
    assert_eq!(count, 55296);
}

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
fn insertion_conversion_panic_preserves_drop_order_and_fresh_id_count() {
    for wrapper in [false, true] {
        let run = |original| {
            let source: Arc<str> = Arc::from("x");
            let events: Events = Arc::new(Mutex::new((0, Vec::new())));
            let probe = Probe {
                name: "term",
                events: events.clone(),
            };
            let term = Parser::with_id(ParserId::from_raw(0x4000_0052), move |_| {
                let _ = &probe;
                Reply::Err {
                    error: ParseError::new("子", Input::new("").position()),
                    consumed: false,
                    committed: false,
                }
            });
            let probe = Probe {
                name: "unused",
                events: events.clone(),
            };
            let until = Parser::with_id(ParserId::from_raw(0x4000_0053), move |_| {
                let _ = &probe;
                panic!("未使用untilのparse");
            });
            let value = Value {
                serial: 100,
                panic_at: 0,
                events: events.clone(),
                source: Arc::downgrade(&source),
                packrat: false,
            };
            let token = Token {
                text: "変換".into(),
                panic: true,
                events: events.clone(),
            };
            let marker = ParserId::fresh().as_u32();
            assert!(catch_unwind(AssertUnwindSafe(|| match (original, wrapper) {
                (true, false) => before(term, until, token, value),
                (true, true) => before_wrapper(term, until, token, value),
                (false, false) => term.recover_with_insert(until, token, value),
                (false, true) => recover_with_insert(term, until, token, value),
            }))
            .is_err());
            assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 1);
            assert_eq!(Arc::strong_count(&events), 1);
            let log = events.lock().unwrap().1.clone();
            log
        };
        assert_eq!(run(true), run(false));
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
