//! Checks the canonical State field accessors against the original code and public ownership expectations.
use super::*;
use std::sync::atomic::AtomicUsize;
impl ParseState {
    fn before_input(&self) -> &Input {
        &self.input
    }
    fn before_set_input(&mut self, input: Input) {
        self.input = input;
    }
    fn before_set_context_bridge(&mut self, bridge: Option<ContextBridge>) {
        self.context_bridge = bridge;
    }
    fn before_register_embedded_lsp_route(
        &mut self,
        span: Span,
        dsl_id: impl Into<String>,
        root_id: impl Into<String>,
        graph_path: Vec<String>,
        server: crate::lsp::LspServer,
    ) {
        self.embedded_lsp_registry
            .register_graph_route(span, dsl_id, root_id, graph_path, server);
    }
    fn before_take_embedded_lsp_registry(&mut self) -> EmbeddedLspRegistry {
        std::mem::take(&mut self.embedded_lsp_registry)
    }
    fn before_context_bridge(&self) -> Option<&ContextBridge> {
        self.context_bridge.as_ref()
    }
    fn before_space(&self) -> Option<Parser<()>> {
        self.space.clone()
    }
    fn before_set_space(&mut self, space: Option<Parser<()>>) {
        self.space = space;
    }
    fn before_identifier_profile(&self) -> IdentifierProfile {
        self.identifier_profile
    }
    fn before_meta_registry(&self) -> &ParseMetaRegistry {
        &self.meta_registry
    }
    fn before_observed_tokens(&self) -> &[ObservedToken] {
        &self.observed_tokens
    }
    fn before_take_meta_registry(&mut self) -> ParseMetaRegistry {
        std::mem::take(&mut self.meta_registry)
    }
    fn before_take_observed_tokens(&mut self) -> Vec<ObservedToken> {
        std::mem::take(&mut self.observed_tokens)
    }
    fn before_cst_enabled(&self) -> bool {
        self.cst_builder.is_some()
    }
    fn before_packrat_enabled(&self) -> bool {
        self.run_config.packrat
    }
    fn before_memo_allowed(&self, _id: ParserId) -> bool {
        true
    }
    fn before_register_meta(
        &mut self,
        id: ParserId,
        kind: ParserMetaKind,
        name: String,
        token_kind: Option<String>,
    ) {
        self.meta_registry.register(id, kind, name, token_kind);
    }
}

fn configuration(bits: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: bits & 1 != 0,
        profile: bits & 2 != 0,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":bits&4!=0}).as_object().unwrap().clone(),
    );
    if bits & 8 != 0 {
        cfg.extensions.insert(
            "lex".into(),
            json!({"space_id":0x5fd0_0001_u32,"identifier_profile":"ascii-compat"})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    cfg
}
fn seed(state: &mut ParseState, kind: &str) {
    state
        .memo
        .insert((ParserId::from_raw(0x5fd0_0002), 0), Box::new(19usize));
    state
        .active_parsers
        .insert((ParserId::from_raw(0x5fd0_0003), 0));
    state.enter_dsl("検証");
    state.recovered = true;
    state.parser_invocations = 11;
    state.backtrack_count = 13;
    state.budget_error =
        Some(ParseError::new("先行", state.input().position()).with_code("protocol.fixture"));
    state.observed_tokens = Vec::with_capacity(32);
    state.observed_tokens.push(ObservedToken {
        kind: kind.into(),
        span: empty_span(state.input()),
    });
}
fn compare_views(before: &ParseState, current: &ParseState) {
    assert_eq!(before.before_input(), current.input());
    assert!(std::ptr::eq(current.input(), &current.input));
    assert_eq!(
        format!("{:?}", before.before_context_bridge()),
        format!("{:?}", current.context_bridge())
    );
    assert_eq!(
        before.before_identifier_profile(),
        current.identifier_profile()
    );
    assert_eq!(
        format!("{:?}", before.before_meta_registry()),
        format!("{:?}", current.meta_registry())
    );
    assert!(std::ptr::eq(
        current.meta_registry(),
        &current.meta_registry
    ));
    assert_eq!(
        format!("{:?}", before.before_observed_tokens()),
        format!("{:?}", current.observed_tokens())
    );
    assert_eq!(
        current.observed_tokens().as_ptr(),
        current.observed_tokens.as_ptr()
    );
    assert_eq!(before.before_cst_enabled(), current.cst_enabled());
    assert_eq!(before.before_packrat_enabled(), current.packrat_enabled());
    for id in [0, 1, u32::MAX] {
        assert_eq!(
            before.before_memo_allowed(ParserId::from_raw(id)),
            current.memo_allowed(ParserId::from_raw(id))
        );
        assert!(current.memo_allowed(ParserId::from_raw(id)));
    }
    let old = before.before_space();
    let new = current.space();
    assert_eq!(old.as_ref().map(Parser::id), new.as_ref().map(Parser::id));
    if let Some(new) = new {
        assert!(Arc::ptr_eq(&new.f, &current.space.as_ref().unwrap().f));
    }
    assert_eq!(format!("{before:?}"), format!("{current:?}"));
}
fn compare_meta(before: &mut ParseState, current: &mut ParseState, kind: &str) {
    for (id, meta_kind, name, token) in [
        (4, ParserMetaKind::Rule, "first", None),
        (2, ParserMetaKind::Token, "second", Some(kind.to_string())),
        (
            4,
            ParserMetaKind::Symbol,
            "replacement",
            Some("later".to_string()),
        ),
    ] {
        before.before_register_meta(
            ParserId::from_raw(id),
            meta_kind,
            name.into(),
            token.clone(),
        );
        current.register_meta(ParserId::from_raw(id), meta_kind, name.into(), token);
    }
    let meta = current.meta_registry().get(ParserId::from_raw(4)).unwrap();
    assert_eq!(meta.name, "first");
    assert_eq!(meta.kind, ParserMetaKind::Rule);
    assert_eq!(meta.token_kind.as_deref(), Some("later"));
    compare_views(before, current);
    let pointer = current.observed_tokens.as_ptr();
    let capacity = current.observed_tokens.capacity();
    let old = before.before_take_observed_tokens();
    let new = current.take_observed_tokens();
    assert_eq!(format!("{old:?}"), format!("{new:?}"));
    assert_eq!(new.as_ptr(), pointer);
    assert_eq!(new.capacity(), capacity);
    assert!(current.take_observed_tokens().is_empty());
    assert_eq!(current.observed_tokens.capacity(), 0);
    let old = before.before_take_meta_registry();
    let new = current.take_meta_registry();
    assert_eq!(format!("{old:?}"), format!("{new:?}"));
    assert_eq!(
        new.values().map(|m| m.id.as_u32()).collect::<Vec<_>>(),
        vec![2, 4]
    );
    assert_eq!(current.meta_registry().values().count(), 0);
    assert_eq!(current.take_meta_registry().values().count(), 0);
    compare_views(before, current);
}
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
fn compare_routes(before: &mut ParseState, current: &mut ParseState, kind: &str) {
    for (start, end, dsl, root, path) in [
        (0, 2, kind, "root", vec!["root".into(), kind.into()]),
        (2, 4, "child", "", vec![String::new(), "child".into()]),
    ] {
        before.before_register_embedded_lsp_route(
            span(start, end),
            dsl,
            root,
            path.clone(),
            crate::lsp::LspServer::new(),
        );
        current.register_embedded_lsp_route(
            span(start, end),
            dsl,
            root,
            path,
            crate::lsp::LspServer::new(),
        );
    }
    compare_views(before, current);
    let old = before.before_take_embedded_lsp_registry();
    let new = current.take_embedded_lsp_registry();
    assert_eq!(format!("{old:?}"), format!("{new:?}"));
    let route = new.resolve_route(position(3)).unwrap();
    assert_eq!(route.dsl_id, "child");
    assert_eq!(route.root_id, "");
    assert_eq!(route.graph_path, vec![String::new(), "child".into()]);
    assert!(current
        .take_embedded_lsp_registry()
        .resolve_route(position(1))
        .is_none());
    compare_views(before, current);
}
#[test]
fn seventeen_state_accessors_preserve_state_borrows_ownership_and_duplicate_registrations() {
    for bits in 0..16 {
        for text in ["", "β\n尾\0", " x", "\r\nβ"] {
            for kind in ["", "β\0", "token"] {
                for offset in [0, 2, 99] {
                    let cfg = configuration(bits);
                    let source = Input::new(text);
                    let mut before = ParseState::new_with_input(source.clone(), cfg.clone());
                    let mut current = ParseState::new_with_input(source.clone(), cfg);
                    seed(&mut before, kind);
                    seed(&mut current, kind);
                    let view = source.advance(offset);
                    before.before_set_input(view.clone());
                    current.set_input(view.clone());
                    assert!(Arc::ptr_eq(&current.input.source, &view.source));
                    before
                        .before_set_context_bridge(Some(ContextBridge::Inherit(vec![kind.into()])));
                    current.set_context_bridge(Some(ContextBridge::Inherit(vec![kind.into()])));
                    compare_views(&before, &current);
                    before.before_set_space(None);
                    current.set_space(None);
                    compare_views(&before, &current);
                    let parser =
                        Parser::with_id(ParserId::from_raw(0x5fd0_0004), |state| Reply::Ok {
                            value: (),
                            span: empty_span(state.input()),
                            consumed: false,
                            committed: false,
                            rest: state.input().clone(),
                        });
                    before.before_set_space(Some(parser.clone()));
                    current.set_space(Some(parser));
                    compare_views(&before, &current);
                    compare_meta(&mut before, &mut current, kind);
                    compare_routes(&mut before, &mut current, kind);
                    before.before_set_context_bridge(None);
                    current.set_context_bridge(None);
                    compare_views(&before, &current);
                }
            }
        }
    }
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
