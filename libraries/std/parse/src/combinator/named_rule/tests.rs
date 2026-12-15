//! Compares panic, inconsistent stacks, and metadata with the original rule construction and nesting.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

fn before<T>(name: impl AsRef<str>, parser: Parser<T>) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let name = name.as_ref().to_string();
    let id = parser_id_from_name(&name);
    Parser::with_id(id, move |state| {
        state.register_meta(id, ParserMetaKind::Rule, name.clone(), None);
        before_enter(state, id);
        let reply = parser.parse(state);
        before_exit(state, id);
        reply
    })
}

fn before_enter(state: &mut ParseState, id: ParserId) {
    if let Some(parent) = state.meta_rule_stack.last().copied() {
        if parent != id {
            state.meta_registry.add_child(parent, id);
        }
    }
    state.meta_rule_stack.push(id);
}

fn before_exit(state: &mut ParseState, id: ParserId) {
    if let Some(last) = state.meta_rule_stack.pop() {
        if last != id {
            state.meta_rule_stack.push(last);
            if let Some(pos) = state.meta_rule_stack.iter().rposition(|entry| *entry == id) {
                state.meta_rule_stack.remove(pos);
            }
        }
    }
}

type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Name {
    text: String,
    events: Events,
}
impl AsRef<str> for Name {
    fn as_ref(&self) -> &str {
        self.events.lock().unwrap().1.push("name-ref".into());
        &self.text
    }
}
impl Drop for Name {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push("name-drop".into());
    }
}
struct Value {
    events: Events,
    panic_at: usize,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        let serial = {
            let mut e = self.events.lock().unwrap();
            e.0 += 1;
            let n = e.0;
            e.1.push(format!("clone:{n}"));
            n
        };
        assert_ne!(serial, self.panic_at, "値Clone拒否");
        Self {
            events: self.events.clone(),
            panic_at: self.panic_at,
        }
    }
}
impl Drop for Value {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push("value-drop".into());
    }
}
fn observe(
    text: &str,
    name: &str,
    mode: usize,
    seed: usize,
    panic_at: usize,
    cfg: RunConfig,
    original: bool,
) -> (Vec<String>, Vec<String>) {
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let log = events.clone();
    let child = Parser::with_id(ParserId::from_raw(0x5000_0000), move |state| {
        log.lock().unwrap().1.push(format!(
            "child:{:?}:{:?}",
            state.meta_rule_stack, state.meta_registry
        ));
        if mode == 7 {
            panic!("子callback拒否");
        }
        if mode == 2 || mode == 6 {
            state.meta_rule_stack.push(ParserId::from_raw(0x7000_0000));
        }
        if mode == 3 {
            state.meta_rule_stack.pop();
        }
        let start = state.input().clone();
        let rest = if text_is_empty(&start) {
            start.clone()
        } else {
            start.advance(1)
        };
        state.set_input(rest.clone());
        if mode < 4 {
            Reply::Ok {
                value: Value {
                    events: log.clone(),
                    panic_at,
                },
                span: start.span_to(&rest),
                consumed: !start.is_empty(),
                committed: mode == 1,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("子拒否", start.position()),
                consumed: mode & 1 != 0,
                committed: mode & 2 != 0,
            }
        }
    });
    let expected = parser_id_from_name(name);
    let base = ParserId::fresh().as_u32();
    let tagged = Name {
        text: name.into(),
        events: events.clone(),
    };
    let parser = if original {
        before(tagged, child.clone())
    } else {
        rule(tagged, child.clone())
    };
    let after = ParserId::fresh().as_u32();
    assert_eq!(after.wrapping_sub(base), 1);
    assert_eq!(parser.id(), expected);
    assert_eq!(events.lock().unwrap().1, vec!["name-ref", "name-drop"]);
    let cloned = parser.clone();
    assert_eq!(cloned.id(), parser.id());
    drop(cloned);
    let mut state = ParseState::new(text, cfg);
    let parent = ParserId::from_raw(0x6000_0000);
    if seed == 1 {
        state
            .meta_registry
            .register(parent, ParserMetaKind::Rule, "親", None);
        state.meta_rule_stack.push(parent);
    }
    if seed == 2 {
        state
            .meta_registry
            .register(expected, ParserMetaKind::Token, "既存", Some("kind".into()));
        state.meta_registry.update_doc(expected, "doc".into());
        state.meta_rule_stack.push(expected);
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
                let out = format!("ok:{span:?}:{consumed}:{committed}:{rest:?}");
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
        let cst = state.take_cst();
        let diags = state.take_diagnostics();
        observations.push(format!(
            "{shown}:{:?}:{:?}:{:?}:{:?}:{cst:?}:{diags:?}:{}:{}",
            state.input(),
            state.meta_registry,
            state.meta_rule_stack,
            state.observer,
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
fn text_is_empty(input: &Input) -> bool {
    input.is_empty()
}
#[test]
fn named_rule_preserves_construction_nested_entry_exit_and_panic_state() {
    let mut cases = 0;
    for text in ["", "x", "β", "12"] {
        for name in ["", "同名", "β\n"] {
            for mode in 0..8 {
                for seed in 0..3 {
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
                                        serde_json::json!({"cst":cst}).as_object().unwrap().clone(),
                                    );
                                    assert_eq!(
                                        observe(
                                            text,
                                            name,
                                            mode,
                                            seed,
                                            panic_at,
                                            cfg.clone(),
                                            true
                                        ),
                                        observe(text, name, mode, seed, panic_at, cfg, false),
                                        "{text:?}/{name:?}/{mode}/{seed}/{panic_at}"
                                    );
                                    cases += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 6912);
}
#[test]
fn rule_metadata_field_access_preserves_legacy_mismatched_stack_behavior() {
    let ids = [
        ParserId::from_raw(11),
        ParserId::from_raw(12),
        ParserId::from_raw(13),
    ];
    let mut count = 0;
    for len in 0..=5 {
        for encoded in 0..3_usize.pow(len) {
            let mut n = encoded;
            let mut stack = Vec::new();
            for _ in 0..len {
                stack.push(ids[n % 3]);
                n /= 3;
            }
            for id in ids {
                let mut a = ParseState::new("", RunConfig::default());
                for entry in ids {
                    a.meta_registry
                        .register(entry, ParserMetaKind::Rule, "entry", None);
                }
                a.meta_rule_stack = stack.clone();
                let mut b = ParseState::new("", RunConfig::default());
                b.meta_registry = a.meta_registry.clone();
                b.meta_rule_stack = stack.clone();
                before_enter(&mut a, id);
                b.enter_rule_meta(id);
                assert_eq!(
                    format!("{:?}:{:?}", a.meta_registry, a.meta_rule_stack),
                    format!("{:?}:{:?}", b.meta_registry, b.meta_rule_stack)
                );
                before_exit(&mut a, id);
                b.exit_rule_meta(id);
                assert_eq!(
                    format!("{:?}:{:?}", a.meta_registry, a.meta_rule_stack),
                    format!("{:?}:{:?}", b.meta_registry, b.meta_rule_stack)
                );
                count += 1;
            }
        }
    }
    assert_eq!(count, 1092);
}
