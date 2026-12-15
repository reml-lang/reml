//! Compares all initial fields, configuration, fresh IDs, and shared input and whitespace ownership with the original.
use super::super::*;
fn before_initialization(input: Input, run_config: RunConfig) -> ParseState {
    let identifier_profile = IdentifierProfile::from_run_config(&run_config);
    let space = decode_lex_space(&run_config);
    let layout_profile = decode_layout_profile(&run_config);
    let profile_config = decode_profile_config(&run_config);
    let observer = profile_config
        .enabled
        .then(|| ParseObserver::new(true, profile_config.profile_output));
    let cst_enabled = decode_cst_mode(&run_config);
    let cst_builder = cst_enabled.then(|| CstBuilder::new(input.position()));
    let mut layout_stack = Vec::new();
    if matches!(layout_profile, Some(ref lp) if lp.offside) {
        layout_stack.push(0);
    }
    let recover_config = decode_recover_config(&run_config);
    ParseState {
        input,
        run_config,
        memo: MemoTable::new(),
        observer,
        diagnostics: Vec::new(),
        dsl_stack: Vec::new(),
        context_bridge: None,
        embedded_parent_dsl_stack: Vec::new(),
        embedded_lsp_registry: EmbeddedLspRegistry::new(),
        recovered: false,
        active_parsers: HashSet::new(),
        left_recursion_roots: Vec::new(),
        left_recursion_auto_roots: HashSet::new(),
        left_recursion_memo_keys: Vec::new(),
        left_recursion_memo_marks: Vec::new(),
        recover_config,
        recoveries: 0,
        recover_resync_bytes: 0,
        space,
        layout_profile,
        layout_pending: VecDeque::new(),
        layout_stack,
        identifier_profile,
        meta_registry: ParseMetaRegistry::default(),
        meta_rule_stack: Vec::new(),
        observed_tokens: Vec::new(),
        cst_builder,
        parser_invocations: 0,
        backtrack_count: 0,
        budget_error: None,
    }
}

struct Registered(u32);
impl Drop for Registered {
    fn drop(&mut self) {
        let old = TYPED_LEX_SPACES
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.0);
        drop(old);
    }
}
fn config(lex: usize, layout: usize, parse: usize, recover: usize, bits: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: bits & 1 != 0,
        profile: bits & 2 != 0,
        trace: bits & 1 != 0,
        require_eof: bits & 2 != 0,
        left_recursion: if bits & 1 != 0 {
            LeftRecursionStrategy::Off
        } else {
            LeftRecursionStrategy::Auto
        },
        merge_warnings: bits & 2 == 0,
        legacy_result: bits & 1 != 0,
        ..RunConfig::default()
    };
    let mut lexical = match lex {
        0 => None,
        1 => Some(json!({})),
        2 => Some(json!({"space_id":0,"profile":"ascii-compat","identifier_profile":"unicode"})),
        3 => Some(json!({"space_id":"wrong","identifier_profile":"ascii-compat"})),
        4 => Some(json!({"space_id":u64::MAX,"profile":"unicode"})),
        _ => Some(json!({"space_id":0x5900_0011_u32,"identifier_profile":false})),
    };
    if let Some(value) = &mut lexical {
        if layout != 0 {
            value.as_object_mut().unwrap().insert("layout_profile".into(),match layout{1=>json!({}),2=>json!({"offside":true,"indent_token":"始","dedent_token":"終","newline_token":"行","allow_mixed_tabs":true}),_=>json!({"offside":"wrong","indent_token":false,"dedent_token":3,"newline_token":null})});
        }
        cfg.extensions
            .insert("lex".into(), value.as_object().unwrap().clone());
    }
    if parse != 0 {
        cfg.extensions.insert(
            "parse".into(),
            match parse {
                1 => json!({"cst":true,"profile":false}),
                2 => json!({"cst":false,"profile":true}),
                3 => json!({"cst":true,"profile_output":"/private/tmp/cmr-profile-未出力.json"}),
                _ => json!({"cst":"wrong","profile":3,"profile_output":false}),
            }
            .as_object()
            .unwrap()
            .clone(),
        );
    }
    if recover != 0 {
        cfg.extensions.insert("recover".into(),match recover{1=>json!({"mode":"collect","sync_tokens":["",1,";",null,"終"],"max_diagnostics":0,"max_resync_bytes":u64::MAX,"max_recoveries":1,"notes":true}),2=>json!({"mode":"COLLECT","sync_tokens":";","max_diagnostics":u64::MAX,"max_resync_bytes":0,"max_recoveries":u64::MAX}),_=>json!({"mode":false,"sync_tokens":1,"max_diagnostics":-1,"max_resync_bytes":"wrong","max_recoveries":null,"notes":"wrong"})}.as_object().unwrap().clone());
    }
    cfg
}
fn observe(
    text: &str,
    at: usize,
    cfg: RunConfig,
    entry: usize,
    original: bool,
) -> (String, String, Vec<usize>) {
    let source: Arc<str> = Arc::from(text);
    let supplied = Arc::downgrade(&source);
    let marker = ParserId::fresh().as_u32();
    let fresh = cfg
        .extensions
        .get("lex")
        .is_some_and(|lex| lex.get("space_id").and_then(Value::as_u64).is_none());
    let expected = cfg.clone();
    let mut state = match (entry, original) {
        (0, true) => before_initialization(Input::from_arc_str(source.clone()).advance(at), cfg),
        (0, false) => {
            ParseState::new_with_input(Input::from_arc_str(source.clone()).advance(at), cfg)
        }
        (1, true) => before_initialization(Input::new(source.as_ref()), cfg),
        (1, false) => ParseState::new(source.as_ref(), cfg),
        (2, true) => before_initialization(Input::from_arc_str(source.clone()), cfg),
        (2, false) => ParseState::new_shared(source.clone(), cfg),
        _ => panic!("入口範囲"),
    };
    assert_eq!(state.run_config, expected);
    let allocated = ParserId::fresh().as_u32().wrapping_sub(marker);
    assert_eq!(allocated, if fresh { 2 } else { 1 });
    if let Some(space) = &state.space {
        if fresh {
            assert_eq!(space.id().as_u32().wrapping_sub(marker), 1);
        } else {
            assert_eq!(
                space.id().as_u32(),
                expected.extensions["lex"]["space_id"].as_u64().unwrap() as u32
            );
        }
    }
    assert_eq!(state.input().byte_offset(), if entry == 0 { at } else { 0 });
    if entry != 1 {
        assert!(Arc::ptr_eq(&state.input.source, &source));
    } else {
        assert!(!Arc::ptr_eq(&state.input.source, &source));
    }
    let input_weak = Arc::downgrade(&state.input.source);
    drop(source);
    assert_eq!(supplied.strong_count(), usize::from(entry != 1));
    let space_weak = state.space.as_ref().map(|p| Arc::downgrade(&p.f));
    let space_text = format!("space: {:?}", state.space);
    let before = format!("{state:?}");
    assert_eq!(before.matches(&space_text).count(), 1);
    let before = before.replace(&space_text, "space: <別途ID/refs確認>");
    let mut refs = vec![
        input_weak.strong_count(),
        space_weak.as_ref().map_or(0, std::sync::Weak::strong_count),
        allocated as usize,
    ];
    let reply = if let Some(space) = state.space() {
        let result = format!("{:?}", space.parse(&mut state));
        drop(space);
        result
    } else {
        "空白未設定".into()
    };
    let mut after = format!("{reply}:{state:?}");
    if let Some(space) = &state.space {
        after = after.replace(&format!("{:?}", space.id()), "<空白ID別途確認>");
    }
    refs.extend([
        input_weak.strong_count(),
        space_weak.as_ref().map_or(0, std::sync::Weak::strong_count),
    ]);
    drop(state);
    assert_eq!(input_weak.strong_count(), 0);
    refs.push(space_weak.as_ref().map_or(0, std::sync::Weak::strong_count));
    (before, after, refs)
}
#[test]
fn three_state_constructors_preserve_fields_configuration_whitespace_execution_and_ownership() {
    let parser = Parser::with_id(ParserId::from_raw(0x5900_0011), |state| {
        let input = state.input().clone();
        let rest = input.advance(
            input
                .remaining()
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0),
        );
        state.set_input(rest.clone());
        Reply::Ok {
            value: (),
            span: input.span_to(&rest),
            consumed: rest.byte_offset() != input.byte_offset(),
            committed: true,
            rest,
        }
    });
    register_typed_lex_space(parser);
    let _slot = Registered(0x5900_0011);
    let mut count = 0;
    for lex in 0..6 {
        for layout in 0..4 {
            for parse in 0..5 {
                for recover in 0..4 {
                    for bits in 0..4 {
                        let cfg = config(lex, layout, parse, recover, bits);
                        for (text, at) in [
                            ("", 0),
                            (" ax", 0),
                            (" \u{3000}β\nx", 0),
                            ("β\nx", 3),
                            ("\0x", 1),
                            ("終", 3),
                        ] {
                            for entry in 0..3 {
                                assert_eq!(observe(text,at,cfg.clone(),entry,true),observe(text,at,cfg.clone(),entry,false),"cfg={lex}/{layout}/{parse}/{recover}/{bits}/入口{entry}/入力{text:?}/{at}");
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 34560);
}
#[test]
fn state_construction_preserves_observation_cst_offside_base_and_zero_values() {
    for original in [true, false] {
        for profile in [false, true] {
            for cst in [false, true] {
                for offside in [false, true] {
                    let cfg = RunConfig {
                        profile,
                        ..RunConfig::default()
                    }
                    .with_extension("parse", |mut ext| {
                        ext.insert("cst".into(), json!(cst));
                        ext
                    })
                    .with_extension("lex", |mut ext| {
                        ext.insert("space_id".into(), json!(0x5900_0012_u32));
                        ext.insert("layout_profile".into(), json!({"offside":offside}));
                        ext
                    });
                    let source: Arc<str> = Arc::from("β\nx");
                    let input = Input::from_arc_str(source.clone()).advance(3);
                    let state = if original {
                        before_initialization(input, cfg)
                    } else {
                        ParseState::new_with_input(input, cfg)
                    };
                    assert_eq!(
                        state.input.position(),
                        InputPosition {
                            byte: 3,
                            line: 2,
                            column: 1
                        }
                    );
                    assert!(Arc::ptr_eq(&source, &state.input.source));
                    assert_eq!(state.observer.is_some(), profile);
                    assert_eq!(state.cst_builder.is_some(), cst);
                    assert_eq!(state.layout_stack, if offside { vec![0] } else { vec![] });
                    assert_eq!(
                        (
                            state.parser_invocations,
                            state.backtrack_count,
                            state.recoveries,
                            state.recover_resync_bytes
                        ),
                        (0, 0, 0, 0)
                    );
                    assert!(!state.recovered);
                    assert!(state.memo.is_empty());
                    assert!(state.diagnostics.is_empty());
                    assert!(state.dsl_stack.is_empty());
                    assert!(state.context_bridge.is_none());
                    assert!(state.embedded_parent_dsl_stack.is_empty());
                    assert!(state.active_parsers.is_empty());
                    assert!(state.left_recursion_roots.is_empty());
                    assert!(state.left_recursion_auto_roots.is_empty());
                    assert!(state.left_recursion_memo_keys.is_empty());
                    assert!(state.left_recursion_memo_marks.is_empty());
                    assert!(state.layout_pending.is_empty());
                    assert!(state.meta_rule_stack.is_empty());
                    assert!(state.observed_tokens.is_empty());
                    assert!(state.budget_error.is_none());
                    assert_eq!(
                        std::any::type_name::<ParseState>(),
                        "reml_runtime::parse::combinator::ParseState"
                    );
                }
            }
        }
    }
}
