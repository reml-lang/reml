//! Compares documentation and state with the original method, wrapper, and registry update.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

fn before_doc<T: Clone + Send + Sync + 'static>(
    parser: Parser<T>,
    doc: impl AsRef<str>,
) -> Parser<T> {
    let doc = normalize_doc(doc.as_ref());
    Parser::with_id(parser.id, move |state| {
        let result = parser.parse(state);
        before_update(state, parser.id, doc.clone());
        result
    })
}

fn before_wrapper<T>(parser: Parser<T>, doc: impl AsRef<str>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_doc(parser, doc)
}

fn before_update(state: &mut ParseState, id: ParserId, doc: String) {
    state.meta_registry.update_doc(id, doc);
}

type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Doc {
    text: String,
    panic: bool,
    events: Events,
}
impl AsRef<str> for Doc {
    fn as_ref(&self) -> &str {
        self.events.lock().unwrap().1.push("doc-ref".into());
        assert!(!self.panic, "doc変換panic");
        &self.text
    }
}
impl Drop for Doc {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push("doc-drop".into());
    }
}
struct Value {
    serial: usize,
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
            .push(format!("drop-value:{}", self.serial));
    }
}
struct Probe(Events);
impl Drop for Probe {
    fn drop(&mut self) {
        self.0.lock().unwrap().1.push("child-drop".into());
    }
}
fn observe(
    text: &str,
    doc: &str,
    case: (usize, usize, usize),
    cfg: RunConfig,
    wrapper: bool,
    original: bool,
) -> (Vec<String>, Vec<String>) {
    let (mode, seed, panic_at) = case;
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let probe = Probe(events.clone());
    let base = Value {
        serial: 0,
        panic_at,
        events: events.clone(),
    };
    let id = ParserId::from_raw(0x5000_0000);
    let child = Parser::with_id(id, move |state| {
        probe.0.lock().unwrap().1.push(format!(
            "child:{:?}:{:?}",
            state.input().position(),
            state.meta_registry
        ));
        if mode == 3 {
            panic!("登録前の子panic");
        }
        if mode != 4 {
            state
                .meta_registry
                .register(id, ParserMetaKind::Rule, "child", None);
        }
        if mode == 5 {
            panic!("登録後の子panic");
        }
        if mode == 6 {
            state.meta_registry.update_doc(id, "子doc".into());
        }
        if mode == 7 {
            state.meta_registry = ParseMetaRegistry::default();
        }
        let start = state.input().clone();
        let bytes = if mode == 2 {
            0
        } else {
            start
                .remaining()
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0)
        };
        let rest = start.advance(bytes);
        state.set_input(rest.clone());
        if mode == 1 || mode == 7 {
            Reply::Err {
                error: ParseError::new("子拒否", start.position()),
                consumed: bytes > 0,
                committed: mode == 1,
            }
        } else {
            Reply::Ok {
                value: base.clone(),
                span: start.span_to(&rest),
                consumed: bytes > 0,
                committed: mode == 6,
                rest,
            }
        }
    });
    let base_id = ParserId::fresh().as_u32();
    let named = Doc {
        text: doc.into(),
        panic: false,
        events: events.clone(),
    };
    let parser = match (original, wrapper) {
        (true, false) => before_doc(child.clone(), named),
        (true, true) => before_wrapper(child.clone(), named),
        (false, false) => child.clone().with_doc(named),
        (false, true) => with_doc(child.clone(), named),
    };
    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(base_id), 1);
    assert_eq!(parser.id(), id);
    assert_eq!(events.lock().unwrap().1, vec!["doc-ref", "doc-drop"]);
    let clone = parser.clone();
    assert_eq!(clone.id(), id);
    drop(clone);
    let mut state = ParseState::new(text, cfg);
    if seed > 0 {
        state.meta_registry.register(
            id,
            if seed == 1 {
                ParserMetaKind::Rule
            } else {
                ParserMetaKind::Token
            },
            "既存",
            Some("元kind".into()),
        );
        state.meta_registry.update_doc(id, "元doc".into());
        let parent = ParserId::from_raw(0x6000_0000);
        state
            .meta_registry
            .register(parent, ParserMetaKind::Rule, "親", None);
        state.meta_registry.add_child(id, parent);
        state.meta_rule_stack.push(parent);
    }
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
        observations.push(format!(
            "{shown}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}",
            state.input(),
            state.meta_registry,
            state.meta_rule_stack,
            state.observed_tokens,
            state.cst_builder,
            state.observer,
            state.diagnostics,
            Arc::strong_count(&child.f),
            Arc::strong_count(&parser.f)
        ));
    }
    drop(state);
    drop(parser);
    drop(child);
    assert_eq!(Arc::strong_count(&events), 1);
    let log = events.lock().unwrap().1.clone();
    (observations, log)
}
#[test]
fn documented_parsers_preserve_id_registration_clone_and_drop_order() {
    let mut count = 0;
    for text in ["", "x", "β\n", "12"] {
        for doc in ["", "一  \r\n二\t\n", "β\0 "] {
            for mode in 0..8 {
                for seed in 0..3 {
                    for panic_at in [0, 1, 2] {
                        for packrat in [false, true] {
                            for cst in [false, true] {
                                for left_recursion in
                                    [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                                {
                                    for wrapper in [false, true] {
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
                                        let case = (mode, seed, panic_at);
                                        assert_eq!(
                                            observe(text, doc, case, cfg.clone(), wrapper, true),
                                            observe(text, doc, case, cfg, wrapper, false),
                                            "{text:?}/{doc:?}/{case:?}/{wrapper}"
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
    assert_eq!(count, 13824);
}
#[test]
fn documentation_conversion_preserves_id_ownership_and_updates_after_failure() {
    for wrapper in [false, true] {
        let mut previous = None;
        for original in [false, true] {
            let events: Events = Arc::new(Mutex::new((0, Vec::new())));
            let probe = Probe(events.clone());
            let id = ParserId::from_raw(0x5000_0000);
            let child = Parser::with_id(id, move |state| {
                probe.0.lock().unwrap().1.push("child".into());
                state
                    .meta_registry
                    .register(id, ParserMetaKind::Rule, "子", None);
                Reply::<()>::Err {
                    error: ParseError::new("子拒否", state.input().position()),
                    consumed: true,
                    committed: true,
                }
            });
            let weak = Arc::downgrade(&child.f);
            let base = ParserId::fresh().as_u32();
            let named = Doc {
                text: "panic".into(),
                panic: true,
                events: events.clone(),
            };
            let result = catch_unwind(AssertUnwindSafe(|| match (original, wrapper) {
                (true, false) => before_doc(child, named),
                (true, true) => before_wrapper(child, named),
                (false, false) => child.with_doc(named),
                (false, true) => with_doc(child, named),
            }));
            assert!(result.is_err());
            assert_eq!(ParserId::fresh().as_u32().wrapping_sub(base), 1);
            assert_eq!(weak.strong_count(), 0);
            assert_eq!(Arc::strong_count(&events), 1);
            let log = events.lock().unwrap().1.clone();
            assert_eq!(log.first().map(String::as_str), Some("doc-ref"));
            assert_eq!(log.iter().filter(|s| *s == "doc-drop").count(), 1);
            assert_eq!(log.iter().filter(|s| *s == "child-drop").count(), 1);
            assert_eq!(log.len(), 3);
            if let Some(old) = previous.as_ref() {
                assert_eq!(old, &log);
            } else {
                previous = Some(log);
            }
        }
    }
    for (doc, want) in [("", ""), ("一  \r\n二\t\n", "一\n二"), ("β\0 ", "β\0")] {
        for wrapper in [false, true] {
            for registered in [false, true] {
                let id = ParserId::from_raw(0x5000_0000);
                let child = Parser::with_id(id, move |state| {
                    if registered {
                        state
                            .meta_registry
                            .register(id, ParserMetaKind::Rule, "子", None);
                    }
                    Reply::<()>::Err {
                        error: ParseError::new("子拒否", state.input().position()),
                        consumed: true,
                        committed: true,
                    }
                });
                let parser = if wrapper {
                    with_doc(child, doc)
                } else {
                    child.with_doc(doc)
                };
                let mut state = ParseState::new(
                    "β",
                    RunConfig {
                        packrat: false,
                        left_recursion: LeftRecursionStrategy::Auto,
                        ..RunConfig::default()
                    },
                );
                match parser.parse(&mut state) {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } => {
                        assert_eq!(error.message, "子拒否");
                        assert!(consumed && committed);
                    }
                    Reply::Ok { .. } => panic!("子拒否を成功へ変換"),
                }
                let meta = state.meta_registry.get(id);
                assert_eq!(meta.is_some(), registered);
                if let Some(meta) = meta {
                    assert_eq!(meta.doc.as_deref(), Some(want));
                    assert_eq!(meta.name, "子");
                }
            }
        }
    }
}
#[test]
fn registry_doc_update_preserves_unregistered_noop_and_existing_fields() {
    for doc in ["", "β\n", "一\0二"] {
        for id in [11, 12, 13] {
            let mut a = ParseState::new("β", RunConfig::default());
            for existing in [11, 12] {
                let key = ParserId::from_raw(existing);
                a.meta_registry
                    .register(key, ParserMetaKind::Token, "元", Some("kind".into()));
                a.meta_registry.update_doc(key, "old".into());
                a.meta_registry.add_child(key, ParserId::from_raw(99));
            }
            let mut b = ParseState::new("β", RunConfig::default());
            b.meta_registry = a.meta_registry.clone();
            let id = ParserId::from_raw(id);
            before_update(&mut a, id, doc.into());
            b.update_meta_doc(id, doc.into());
            assert_eq!(
                format!("{:?}", a.meta_registry),
                format!("{:?}", b.meta_registry)
            );
            assert_eq!(a.meta_registry.values().count(), 2);
            assert_eq!(a.input().position(), b.input().position());
            assert_eq!(format!("{:?}", a.observer), format!("{:?}", b.observer));
        }
    }
}
