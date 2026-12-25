//! Checks the canonical State field accessors against the original code and public ownership expectations.
use super::*;
use std::sync::atomic::AtomicUsize;
fn position(byte: usize) -> InputPosition {
    InputPosition {
        byte,
        line: 1,
        column: byte + 1,
    }
}
fn span(start: usize, end: usize) -> Span {
    Span::new(position(start), position(end))
}
struct CountDrop(Arc<AtomicUsize>);
impl Drop for CountDrop {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
fn callback_ownership(state: &mut ParseState) {
    let calls = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let marker = CountDrop(drops.clone());
    let counted = calls.clone();
    let handler: super::super::embedded::ContextBridgeHandler = Arc::new(move || {
        let _ = &marker;
        counted.fetch_add(1, Ordering::SeqCst);
    });
    let weak = Arc::downgrade(&handler);
    state.set_context_bridge(Some(ContextBridge::Custom(handler)));
    assert_eq!(weak.strong_count(), 1);
    if let Some(ContextBridge::Custom(handler)) = state.context_bridge() {
        assert_eq!(Arc::strong_count(handler), 1);
        handler();
    } else {
        panic!("Custom期待");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    state.set_context_bridge(None);
    assert_eq!(weak.strong_count(), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}
fn space_ownership(state: &mut ParseState) {
    let drops = Arc::new(AtomicUsize::new(0));
    let marker = CountDrop(drops.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let parser = Parser::with_id(ParserId::from_raw(0x5fd0_0005), move |state| {
        let _ = &marker;
        counted.fetch_add(1, Ordering::SeqCst);
        Reply::Ok {
            value: (),
            span: empty_span(state.input()),
            consumed: false,
            committed: false,
            rest: state.input().clone(),
        }
    });
    let weak = Arc::downgrade(&parser.f);
    state.set_space(Some(parser));
    assert_eq!(weak.strong_count(), 1);
    let cloned = state.space().unwrap();
    assert_eq!(cloned.id().as_u32(), 0x5fd0_0005);
    assert_eq!(weak.strong_count(), 2);
    state.set_space(None);
    assert_eq!(weak.strong_count(), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert!(matches!(cloned.parse(state), Reply::Ok { .. }));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    drop(cloned);
    assert_eq!(weak.strong_count(), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}
struct Converted {
    label: &'static str,
    value: String,
    events: Arc<Mutex<Vec<String>>>,
}
impl From<Converted> for String {
    fn from(mut value: Converted) -> String {
        value
            .events
            .lock()
            .unwrap()
            .push(format!("into-{}", value.label));
        std::mem::take(&mut value.value)
    }
}
impl Drop for Converted {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop-{}", self.label));
    }
}
#[test]
fn public_state_fields_preserve_source_and_callback_lifetimes_clones_graph_and_conversion_order() {
    let mut state = ParseState::new("old", RunConfig::default());
    let old = Arc::downgrade(&state.input.source);
    let replacement = Input::new("β\n尾\0");
    let source = Arc::downgrade(&replacement.source);
    state.set_input(replacement);
    assert_eq!(old.strong_count(), 0);
    assert_eq!(source.strong_count(), 1);
    assert_eq!(state.input().remaining(), "β\n尾\0");
    callback_ownership(&mut state);
    space_ownership(&mut state);
    let mut keys = Vec::with_capacity(32);
    keys.push("β\0".into());
    let pointer = keys.as_ptr();
    state.set_context_bridge(Some(ContextBridge::Inherit(keys)));
    match state.context_bridge().unwrap() {
        ContextBridge::Inherit(keys) => {
            assert_eq!(keys.as_ptr(), pointer);
            assert_eq!(keys.capacity(), 32);
        }
        _ => panic!("Inherit期待"),
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let dsl = Converted {
        label: "dsl",
        value: "β\0".into(),
        events: events.clone(),
    };
    let root = Converted {
        label: "root",
        value: "".into(),
        events: events.clone(),
    };
    let mut graph = Vec::with_capacity(32);
    graph.push("root".into());
    graph.push("β\0".into());
    let pointer = graph.as_ptr();
    state.register_embedded_lsp_route(span(0, 4), dsl, root, graph, crate::lsp::LspServer::new());
    assert_eq!(
        *events.lock().unwrap(),
        vec!["into-dsl", "drop-dsl", "into-root", "drop-root"]
    );
    let registry = state.take_embedded_lsp_registry();
    let route = registry.resolve_route(position(2)).unwrap();
    assert_eq!(route.graph_path.as_ptr(), pointer);
    assert_eq!(route.graph_path.capacity(), 32);
    assert_eq!(route.dsl_id, "β\0");
    assert_eq!(route.root_id, "");
    assert_eq!(
        (
            route.generation,
            route.segment_id.as_ref(),
            route.host_bytes.as_ref()
        ),
        (0, None, None)
    );
    assert!(state
        .take_embedded_lsp_registry()
        .resolve_route(position(2))
        .is_none());
    drop(registry);
    drop(state);
    assert_eq!(source.strong_count(), 0);
}
