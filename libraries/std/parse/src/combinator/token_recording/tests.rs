//! Compares token registration, CST and semantic recording, clones, and drops with the original.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicUsize;
fn before_token<T>(kind: impl AsRef<str>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let kind = kind.as_ref().to_string();
    let id = ParserId::fresh();
    Parser::with_id(id, move |state| {
        state.register_meta(id, ParserMetaKind::Token, kind.clone(), Some(kind.clone()));
        let start_input = state.input().clone();
        match parser.parse(state) {
            Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            } => {
                state.set_input(rest.clone());
                if state.cst_enabled() && start_input.byte_offset() < rest.byte_offset() {
                    if let Some(text) = slice_input_text(&start_input, &rest) {
                        before_cst(state, TextString::from(kind.clone()), text, span.clone());
                    }
                }
                before_semantic(state, kind.clone(), span.clone());
                Reply::Ok {
                    value,
                    span,
                    consumed,
                    committed,
                    rest,
                }
            }
            Reply::Err {
                error,
                consumed,
                committed,
            } => Reply::Err {
                error,
                consumed,
                committed,
            },
        }
    })
}

fn before_semantic(state: &mut ParseState, kind: impl Into<String>, span: Span) {
    state.observed_tokens.push(ObservedToken {
        kind: kind.into(),
        span,
    });
}

fn before_cst(state: &mut ParseState, kind: TextString, text: TextString, span: Span) {
    if let Some(builder) = state.cst_builder.as_mut() {
        builder.push_token(CstToken { kind, text, span });
    }
}
type Getter = Arc<dyn Fn(bool) -> Vec<usize> + Send + Sync>;
type Stats = Arc<Mutex<Option<Getter>>>;
type Events = Arc<Mutex<Vec<String>>>;
struct Value {
    number: i32,
    serial: usize,
    events: Events,
    clones: Arc<AtomicUsize>,
    panic_at: usize,
    stats: Stats,
    packrat: bool,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = self.clones.fetch_add(1, Ordering::SeqCst) + 1;
        self.events.lock().unwrap().push(format!(
            "clone:{}->{serial}:refs={:?}",
            self.serial,
            stats(&self.stats, true)
        ));
        if serial == self.panic_at {
            panic!("fixture value clone panic");
        }
        Self {
            number: self.number,
            serial,
            events: Arc::clone(&self.events),
            clones: Arc::clone(&self.clones),
            panic_at: self.panic_at,
            stats: Arc::clone(&self.stats),
            packrat: self.packrat,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events.lock().unwrap().push(format!(
            "drop:{}:refs={:?}",
            self.serial,
            stats(&self.stats, !self.packrat)
        ));
    }
}
struct Probe {
    name: &'static str,
    events: Events,
}
impl Probe {
    fn record(&self, message: impl Into<String>) {
        self.events.lock().unwrap().push(message.into());
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.record(format!("drop-parser:{}", self.name));
    }
}

fn stats(getter: &Stats, source: bool) -> Vec<usize> {
    let getter = getter.lock().unwrap().clone();
    getter.map(|f| f(source)).unwrap_or_default()
}
struct Separator(Value);
impl Clone for Separator {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
type Fixture = (Parser<Value>, Parser<Separator>, Arc<AtomicUsize>);
fn fixture(
    mode: usize,
    panic_at: usize,
    packrat: bool,
    events: &Events,
    getter: &Stats,
) -> Fixture {
    let clones = Arc::new(AtomicUsize::new(0));
    let base = Value {
        number: 0,
        serial: 0,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
        stats: Arc::clone(getter),
        packrat,
    };
    let probe = Probe {
        name: "term",
        events: Arc::clone(events),
    };
    let term = Parser::with_id(ParserId::from_raw(0x4000_0010), move |state| {
        probe.record(format!("parse:term:{}", state.input().byte_offset()));
        let start = state.input().clone();
        let later = start.byte_offset() > 0;
        if mode == 7 || mode == 12 || (later && (mode == 9 || mode == 10 || mode == 14)) {
            let rest = start.advance(1);
            state.set_input(rest);
            return Reply::Err {
                error: ParseError::new("要素の拒否", start.position()),
                consumed: mode != 10 && mode != 12,
                committed: mode != 14,
            };
        }
        if let Some(digit) = start
            .remaining()
            .chars()
            .next()
            .and_then(|ch| ch.to_digit(10))
        {
            let mut value = base.clone();
            value.number = digit as i32;
            let bytes = if mode == 6 || (later && mode == 8) {
                0
            } else {
                1
            };
            let rest = start.advance(bytes);
            state.set_input(rest.clone());
            if later && mode == 3 {
                panic!("後続要素のpanic");
            }
            Reply::Ok {
                value,
                span: start.span_to(&rest),
                consumed: bytes > 0,
                committed: mode == 15,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("要素", start.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    let probe = Probe {
        name: "sep",
        events: Arc::clone(events),
    };
    let base = Separator(Value {
        number: 99,
        serial: 100000,
        events: Arc::clone(events),
        clones: Arc::clone(&clones),
        panic_at,
        stats: Arc::clone(getter),
        packrat,
    });
    let sep = Parser::with_id(ParserId::from_raw(0x4000_0020), move |state| {
        probe.record(format!("parse:sep:{}", state.input().byte_offset()));
        let start = state.input().clone();
        if mode == 5 {
            return Reply::Ok {
                value: base.clone(),
                span: empty_span(&start),
                consumed: false,
                committed: false,
                rest: start,
            };
        }
        if start.remaining().starts_with(',') {
            if mode == 4 {
                return Reply::Err {
                    error: ParseError::new("区切り", start.position()),
                    consumed: false,
                    committed: false,
                };
            }
            let rest = start.advance(1);
            state.set_input(rest.clone());
            if mode == 2 {
                panic!("区切りのpanic");
            }
            if mode == 1 || mode == 11 || mode == 13 {
                return Reply::Err {
                    error: ParseError::new("区切りの拒否", start.position()),
                    consumed: mode != 11,
                    committed: mode != 13,
                };
            }
            Reply::Ok {
                value: base.clone(),
                span: start.span_to(&rest),
                consumed: true,
                committed: mode == 15,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("区切り", start.position()),
                consumed: false,
                committed: false,
            }
        }
    });
    (term, sep, clones)
}
fn observe(
    text: &str,
    case: (usize, usize, bool, bool, LeftRecursionStrategy),
    before: bool,
) -> (String, Vec<String>) {
    let (mode, panic_at, packrat, cst, strategy) = case;
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let source: Arc<str> = Arc::from(text);
    let getter: Stats = Arc::new(Mutex::new(None));
    let (term, op, clones) = fixture(mode, panic_at, packrat, &events, &getter);
    let tw = Arc::downgrade(&term.f);
    let ow = Arc::downgrade(&op.f);
    let sw = Arc::downgrade(&source);
    *getter.lock().unwrap() = Some(Arc::new(move |include_source| {
        vec![
            if include_source { sw.strong_count() } else { 0 },
            tw.strong_count(),
            ow.strong_count(),
        ]
    }));
    let base = ParserId::fresh().as_u32();
    let parser = if before {
        before_token("値token", term.clone())
    } else {
        token("値token", term.clone())
    };
    let after = ParserId::fresh().as_u32();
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
    let mut state = ParseState::new_shared(Arc::clone(&source), cfg);
    let mut replies = Vec::new();
    for _ in 0..2 {
        let reply = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
        let shown = match reply {
            Ok(Reply::Ok {
                value,
                span,
                consumed,
                committed,
                rest,
            }) => format!(
                "ok:{:?}:{span:?}:{consumed}:{committed}:{rest:?}:refs={}",
                value.number,
                Arc::strong_count(&source)
            ),
            Ok(Reply::Err {
                error,
                consumed,
                committed,
            }) => format!("err:{error:?}:{consumed}:{committed}"),
            Err(payload) => format!(
                "panic:{}",
                payload
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied())
                    .unwrap_or("other")
            ),
        };
        replies.push(shown);
        state.set_input(Input::from_arc_str(Arc::clone(&source)));
    }
    let mut keys: Vec<_> = state
        .memo
        .keys()
        .map(|k| {
            let id = k.0.as_u32();
            (
                if id >= 0x4000_0000 {
                    (true, id)
                } else {
                    (false, id.wrapping_sub(base))
                },
                k.1,
            )
        })
        .collect();
    keys.sort();
    let metadata: Vec<_> = state
        .meta_registry
        .values()
        .map(|m| {
            (
                m.id.as_u32().wrapping_sub(base),
                m.kind,
                m.name.clone(),
                m.doc.clone(),
                m.children
                    .iter()
                    .map(|id| id.as_u32().wrapping_sub(base))
                    .collect::<Vec<_>>(),
                m.token_kind.clone(),
            )
        })
        .collect();
    let metadata = format!("{metadata:?}");
    let observed = format!("{:?}", state.observed_tokens);
    let builder = format!("{:?}", state.cst_builder);
    let tree = state.take_cst();
    let projection=format!("{replies:?}:{metadata}:{observed}:{builder}:fresh={}:root={}:termrefs={}:oprefs={}:{:?}:{:?}:{:?}:{keys:?}:{tree:?}:{}:{}:clones={}:source_refs={}",after.wrapping_sub(base)-1,parser.id().as_u32().wrapping_sub(base),Arc::strong_count(&term.f),Arc::strong_count(&op.f),state.input(),state.observer,state.diagnostics,state.parser_invocations,state.backtrack_count,clones.load(Ordering::SeqCst),Arc::strong_count(&source));
    let memo_phase_start = events.lock().unwrap().len();
    drop(state);
    let memo_phase_end = events.lock().unwrap().len();
    assert_eq!(Arc::strong_count(&source), 1);
    drop(term);
    drop(op);
    drop(parser);
    let owners = Arc::strong_count(&events);
    let log = events.lock().unwrap().clone();
    // HashMap teardown with RandomState has no guaranteed order, even in the original implementation. Preserve the values and their counts.
    let mut memo_drops = log[memo_phase_start..memo_phase_end].to_vec();
    assert!(memo_drops.iter().all(|event| event.starts_with("drop:")));
    memo_drops.sort();
    let mut comparison = log[..memo_phase_start].to_vec();
    comparison.push(format!("memo-drop:{memo_drops:?}"));
    comparison.extend_from_slice(&log[memo_phase_end..]);
    (format!("{projection}:owners={owners}"), comparison)
}

#[test]
fn token_registration_and_cst_and_semantic_recording_match_original() {
    let inputs = [
        "", "1", "12,", "123,", "1234,", "1,", ",1", "1,x", "x", "12", "1+2", "1,2tail", "1,2,",
        ",", "β", "1,,2",
    ];
    let mut cases = 0;
    for text in inputs {
        for mode in [0, 3, 6, 7, 8, 9, 12, 15] {
            for panic_at in [0, 1, 2, 3, 6, 12, 20] {
                for packrat in [false, true] {
                    for cst in [false, true] {
                        for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                            let case = (mode, panic_at, packrat, cst, strategy);
                            assert_eq!(
                                observe(text, case, true),
                                observe(text, case, false),
                                "text={text:?} case={case:?}"
                            );
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 7168);
}

struct TokenName {
    panic: bool,
    events: Events,
}
impl AsRef<str> for TokenName {
    fn as_ref(&self) -> &str {
        self.events.lock().unwrap().push("kind-as-ref".into());
        assert!(!self.panic, "種別変換panic");
        "種別β"
    }
}
impl Drop for TokenName {
    fn drop(&mut self) {
        self.events.lock().unwrap().push("kind-drop".into());
    }
}
fn conversion(original: bool, panic: bool) -> Vec<String> {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let probe = Probe {
        name: "conversion-child",
        events: events.clone(),
    };
    let child = Parser::with_id(ParserId::from_raw(0x4000_0030), move |state| {
        probe.record("child-parse");
        Reply::<()>::Err {
            error: ParseError::new("子の拒否", state.input().position()),
            consumed: true,
            committed: true,
        }
    });
    let weak = Arc::downgrade(&child.f);
    let name = TokenName {
        panic,
        events: events.clone(),
    };
    let base = ParserId::fresh().as_u32();
    let result = catch_unwind(AssertUnwindSafe(|| {
        if original {
            before_token(name, child)
        } else {
            token(name, child)
        }
    }));
    let after = ParserId::fresh().as_u32();
    assert_eq!(after.wrapping_sub(base), if panic { 1 } else { 2 });
    match result {
        Ok(parser) => {
            assert!(!panic);
            assert_eq!(parser.id().as_u32().wrapping_sub(base), 1);
            assert_eq!(*events.lock().unwrap(), vec!["kind-as-ref", "kind-drop"]);
            let cloned = parser.clone();
            assert_eq!(cloned.id(), parser.id());
            drop(cloned);
            let mut state = ParseState::new(
                "β",
                RunConfig {
                    packrat: false,
                    left_recursion: LeftRecursionStrategy::Auto,
                    ..RunConfig::default()
                },
            );
            for _ in 0..2 {
                match parser.parse(&mut state) {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } => {
                        assert_eq!(error.message, "子の拒否");
                        assert!(error.expected_tokens.is_empty());
                        assert!(consumed && committed);
                    }
                    Reply::Ok { .. } => panic!("子拒否を成功へ変更"),
                }
                let meta = state.meta_registry.get(parser.id()).unwrap();
                assert_eq!(meta.kind, ParserMetaKind::Token);
                assert_eq!(meta.name, "種別β");
                assert_eq!(meta.token_kind.as_deref(), Some("種別β"));
                assert!(state.observed_tokens.is_empty());
            }
            drop(state);
            drop(parser);
        }
        Err(_) => assert!(panic),
    }
    assert_eq!(weak.strong_count(), 0);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().clone();
    assert_eq!(log.iter().filter(|s| *s == "kind-as-ref").count(), 1);
    assert_eq!(log.iter().filter(|s| *s == "kind-drop").count(), 1);
    assert_eq!(
        log.iter()
            .filter(|s| *s == "drop-parser:conversion-child")
            .count(),
        1
    );
    log
}
#[test]
fn token_kind_conversion_and_failure_preserve_fresh_ids_ownership_and_registration() {
    for panic in [false, true] {
        assert_eq!(conversion(true, panic), conversion(false, panic));
    }
}
struct SemanticKind {
    panic: bool,
    events: Events,
}
impl From<SemanticKind> for String {
    fn from(kind: SemanticKind) -> Self {
        kind.events.lock().unwrap().push("into-semantic".into());
        assert!(!kind.panic, "semantic変換panic");
        "semanticβ".into()
    }
}
impl Drop for SemanticKind {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push("semantic-kind-drop".into());
    }
}
fn helper_observation(original: bool, cst: bool, panic: bool) -> (String, Vec<String>) {
    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let mut cfg = RunConfig::default();
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":cst}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new("β x", cfg);
    let span = state.input().span_to(&state.input().advance(2));
    state.observed_tokens.push(ObservedToken {
        kind: "seed".into(),
        span: span.clone(),
    });
    if let Some(builder) = state.cst_builder.as_mut() {
        builder.push_trivia(
            Trivia {
                kind: TriviaKind::Comment,
                text: TextString::from("seed"),
                span: span.clone(),
            },
            false,
        );
    }
    let initial_observed = format!("{:?}", state.observed_tokens);
    let kind = SemanticKind {
        panic,
        events: events.clone(),
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        if original {
            before_semantic(&mut state, kind, span.clone())
        } else {
            state.record_semantic_token(kind, span.clone())
        }
    }));
    assert_eq!(result.is_err(), panic);
    if panic {
        assert_eq!(format!("{:?}", state.observed_tokens), initial_observed);
    } else {
        assert_eq!(state.observed_tokens.len(), 2);
        assert_eq!(state.observed_tokens[1].kind, "semanticβ");
        assert_eq!(state.observed_tokens[1].span, span);
    }
    for (kind, text) in [("", ""), ("tokenβ", "β"), ("other", "x")] {
        if original {
            before_cst(
                &mut state,
                TextString::from(kind),
                TextString::from(text),
                span.clone(),
            );
        } else {
            state.record_cst_token(TextString::from(kind), TextString::from(text), span.clone());
        }
    }
    let shown = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}",
        state.input(),
        state.observed_tokens,
        state.cst_builder,
        state.meta_registry,
        state.diagnostics
    );
    drop(state);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().clone();
    assert_eq!(log, vec!["into-semantic", "semantic-kind-drop"]);
    (shown, log)
}
#[test]
fn shared_token_recording_borrows_fields_and_preserves_semantic_cst_and_conversion_panic() {
    for cst in [false, true] {
        for panic in [false, true] {
            assert_eq!(
                helper_observation(true, cst, panic),
                helper_observation(false, cst, panic)
            );
        }
    }
    let mut count = 0;
    for cst in [false, true] {
        for (start, end, want) in [
            (0, 0, None),
            (0, 2, Some("β")),
            (0, 3, Some("β ")),
            (2, 3, Some(" ")),
            (3, 2, None),
            (0, 1, None),
            (0, 8, None),
        ] {
            let mut cfg = RunConfig::default();
            cfg.extensions.insert(
                "parse".into(),
                json!({"cst":cst}).as_object().unwrap().clone(),
            );
            let state = ParseState::new("β x", cfg);
            let mut a = state.input().clone();
            let mut b = a.clone();
            a.byte_offset = start;
            b.byte_offset = end;
            let expected = if cst { want } else { None };
            let got = super::cst_text(&state.cst_builder, &a, &b);
            assert_eq!(got.as_ref().map(TextString::as_str), expected);
            count += 1;
        }
    }
    assert_eq!(count, 14);
}
