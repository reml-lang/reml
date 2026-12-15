//! Compares configuration decoding and ParseState construction with the original for invalid types, missing values, defaults, and field preservation.
use super::super::*;
fn before_decode_profile_config(run_config: &RunConfig) -> ParseProfileConfig {
    let mut config = ParseProfileConfig {
        enabled: run_config.profile,
        profile_output: None,
    };
    if let Some(parse) = run_config.extensions.get("parse") {
        if let Some(enabled) = parse.get("profile").and_then(|v| v.as_bool()) {
            config.enabled |= enabled;
        }
        if let Some(output) = parse.get("profile_output").and_then(|v| v.as_str()) {
            config.enabled = true;
            config.profile_output = Some(PathBuf::from(output));
        }
    }
    config
}

fn before_decode_cst_mode(run_config: &RunConfig) -> bool {
    run_config
        .extensions
        .get("parse")
        .and_then(|parse| parse.get("cst"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn before_enable_cst_config(run_config: &RunConfig) -> RunConfig {
    run_config.with_extension("parse", |mut ext| {
        ext.insert("cst".into(), Value::Bool(true));
        ext
    })
}

fn before_decode_layout_profile(run_config: &RunConfig) -> Option<LayoutProfile> {
    let lex = run_config.extensions.get("lex")?;
    let layout_value = lex.get("layout_profile")?;
    let mut profile = LayoutProfile::default();
    if let Some(obj) = layout_value.as_object() {
        if let Some(indent) = obj.get("indent_token").and_then(Value::as_str) {
            profile.indent_token = indent.to_string();
        }
        if let Some(dedent) = obj.get("dedent_token").and_then(Value::as_str) {
            profile.dedent_token = dedent.to_string();
        }
        if let Some(newline) = obj.get("newline_token").and_then(Value::as_str) {
            profile.newline_token = newline.to_string();
        }
        if let Some(offside) = obj.get("offside").and_then(Value::as_bool) {
            profile.offside = offside;
        }
        if let Some(mixed) = obj.get("allow_mixed_tabs").and_then(Value::as_bool) {
            profile.allow_mixed_tabs = mixed;
        }
        Some(profile)
    } else {
        None
    }
}
fn before_initialization(input: Input, run_config: RunConfig) -> ParseState {
    let identifier_profile = IdentifierProfile::from_run_config(&run_config);
    let space = decode_lex_space(&run_config);
    let layout_profile = before_decode_layout_profile(&run_config);
    let profile_config = before_decode_profile_config(&run_config);
    let observer = profile_config
        .enabled
        .then(|| ParseObserver::new(true, profile_config.profile_output));
    let cst_enabled = before_decode_cst_mode(&run_config);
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

fn caps(profile: &Option<LayoutProfile>) -> Option<(usize, usize, usize)> {
    profile.as_ref().map(|p| {
        (
            p.indent_token.capacity(),
            p.dedent_token.capacity(),
            p.newline_token.capacity(),
        )
    })
}
fn parse_values() -> Vec<Value> {
    vec![
        Value::Null,
        json!(false),
        json!(true),
        json!(0),
        json!(-1),
        json!(""),
        json!("β\0"),
        json!([]),
    ]
}
fn string_values() -> Vec<Value> {
    vec![
        Value::Null,
        json!(false),
        json!(true),
        json!(1),
        json!([]),
        json!({}),
        json!(""),
        json!(" \t"),
        json!("β\0"),
    ]
}
#[test]
fn profile_and_cst_codecs_preserve_priority_invalid_values_and_other_settings() {
    for base in [false, true] {
        for p in parse_values() {
            for output in string_values() {
                for cst in parse_values() {
                    for bits in 0..4 {
                        let mut cfg = RunConfig {
                            profile: base,
                            packrat: bits & 1 != 0,
                            require_eof: bits & 2 != 0,
                            trace: bits & 1 != 0,
                            merge_warnings: bits & 2 != 0,
                            legacy_result: bits & 1 != 0,
                            ..RunConfig::default()
                        };
                        cfg.extensions.insert("parse".into(),json!({"profile":p,"profile_output":output,"cst":cst,"spare":{"unknown":[0,"β"]}}).as_object().unwrap().clone());
                        cfg.extensions.insert(
                            "external".into(),
                            json!({"keep":"値"}).as_object().unwrap().clone(),
                        );
                        let snapshot = cfg.clone();
                        let old = before_decode_profile_config(&cfg);
                        let current = decode_profile_config(&cfg);
                        assert_eq!(
                            (old.enabled, &old.profile_output),
                            (current.enabled, &current.profile_output)
                        );
                        assert_eq!(
                            old.profile_output.as_ref().map(PathBuf::capacity),
                            current.profile_output.as_ref().map(PathBuf::capacity)
                        );
                        assert_eq!(before_decode_cst_mode(&cfg), decode_cst_mode(&cfg));
                        let expected = before_enable_cst_config(&cfg);
                        let actual = enable_cst_config(&cfg);
                        assert_eq!(expected, actual);
                        assert!(decode_cst_mode(&actual));
                        assert_eq!(cfg, snapshot);
                        assert_eq!(
                            actual.extensions["parse"]["spare"],
                            snapshot.extensions["parse"]["spare"]
                        );
                        assert_eq!(
                            actual.extensions["external"],
                            snapshot.extensions["external"]
                        );
                    }
                }
            }
        }
    }
    let cfg = RunConfig::default();
    assert!(!decode_profile_config(&cfg).enabled);
    assert!(decode_profile_config(&cfg).profile_output.is_none());
    assert!(!decode_cst_mode(&cfg));
    assert!(decode_cst_mode(&enable_cst_config(&cfg)));
    assert!(cfg.extensions.is_empty());
    for output in ["", "β\0"] {
        let mut cfg = RunConfig::default();
        cfg.extensions.insert(
            "parse".into(),
            json!({"profile":false,"profile_output":output})
                .as_object()
                .unwrap()
                .clone(),
        );
        let p = decode_profile_config(&cfg);
        assert!(p.enabled);
        assert_eq!(p.profile_output, Some(PathBuf::from(output)));
    }
    let mut cfg = RunConfig {
        profile: true,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"profile":false}).as_object().unwrap().clone(),
    );
    assert!(decode_profile_config(&cfg).enabled);
    let default = ParseProfileConfig::default();
    assert!(!default.enabled);
    assert!(default.profile_output.is_none());
    assert_eq!(
        std::any::type_name::<ParseProfileConfig>(),
        "reml_runtime::parse::combinator::ParseProfileConfig"
    );
}
#[test]
fn layout_codec_preserves_defaults_invalid_types_tokens_and_flags() {
    let tokens = string_values();
    let flags = vec![
        Value::Null,
        json!(false),
        json!(true),
        json!(0),
        json!("true"),
        json!([]),
        json!({}),
    ];
    for indent in &tokens {
        for dedent in &tokens {
            for newline in &tokens {
                for offside in &flags {
                    for mixed in &flags {
                        let mut cfg = RunConfig::default();
                        cfg.extensions.insert("lex".into(),json!({"layout_profile":{"indent_token":indent,"dedent_token":dedent,"newline_token":newline,"offside":offside,"allow_mixed_tabs":mixed,"spare":[0,"β"]}}).as_object().unwrap().clone());
                        let snapshot = cfg.clone();
                        let old = before_decode_layout_profile(&cfg);
                        let current = decode_layout_profile(&cfg);
                        assert_eq!(old, current);
                        assert_eq!(caps(&old), caps(&current));
                        assert_eq!(cfg, snapshot);
                    }
                }
            }
        }
    }
    let cfg = RunConfig::default();
    assert!(decode_layout_profile(&cfg).is_none());
    for malformed in [
        Value::Null,
        json!(false),
        json!(true),
        json!(0),
        json!(""),
        json!("β\0"),
        json!([]),
    ] {
        let mut cfg = RunConfig::default();
        cfg.extensions.insert(
            "lex".into(),
            json!({"layout_profile":malformed})
                .as_object()
                .unwrap()
                .clone(),
        );
        assert_eq!(
            decode_layout_profile(&cfg),
            before_decode_layout_profile(&cfg)
        );
        assert!(decode_layout_profile(&cfg).is_none());
    }
    let mut cfg = RunConfig::default();
    cfg.extensions
        .insert("lex".into(), json!({}).as_object().unwrap().clone());
    assert!(decode_layout_profile(&cfg).is_none());
    cfg.extensions
        .get_mut("lex")
        .unwrap()
        .insert("layout_profile".into(), json!({}));
    assert_eq!(decode_layout_profile(&cfg), Some(LayoutProfile::default()));
    cfg.extensions.get_mut("lex").unwrap().insert("layout_profile".into(),json!({"indent_token":"","dedent_token":"β\0","newline_token":" \t","offside":true,"allow_mixed_tabs":true}));
    let p = decode_layout_profile(&cfg).unwrap();
    assert_eq!(
        (
            p.indent_token,
            p.dedent_token,
            p.newline_token,
            p.offside,
            p.allow_mixed_tabs
        ),
        ("".into(), "β\0".into(), " \t".into(), true, true)
    );
    let p = LayoutProfile::default();
    assert_eq!(
        (
            p.indent_token,
            p.dedent_token,
            p.newline_token,
            p.offside,
            p.allow_mixed_tabs
        ),
        (
            "<indent>".into(),
            "<dedent>".into(),
            "<newline>".into(),
            false,
            false
        )
    );
    assert_eq!(
        std::any::type_name::<LayoutProfile>(),
        "reml_runtime::parse::combinator::LayoutProfile"
    );
}
#[test]
fn configuration_codec_preserves_state_source_layout_observation_and_cst_across_constructors() {
    for layout in 0..16 {
        for parse in 0..16 {
            for bits in 0..4 {
                for input in ["", "β\n尾\0", "\r\n a"] {
                    let mut cfg = RunConfig {
                        packrat: bits & 1 != 0,
                        profile: bits & 2 != 0,
                        ..RunConfig::default()
                    };
                    let lp = match layout % 4 {
                        0 => Value::Null,
                        1 => json!({}),
                        2 => {
                            json!({"offside":layout&4!=0,"allow_mixed_tabs":layout&8!=0,"indent_token":"","dedent_token":"β\0","newline_token":"\r\n"})
                        }
                        _ => json!("型不正"),
                    };
                    cfg.extensions.insert(
                        "lex".into(),
                        json!({"space_id":0x5f20_0001_u32,"layout_profile":lp})
                            .as_object()
                            .unwrap()
                            .clone(),
                    );
                    cfg.extensions.insert("parse".into(),json!({"profile":parse&1!=0,"profile_output":if parse&2!=0{json!("β\0")}else{Value::Null},"cst":parse&4!=0,"spare":parse&8!=0}).as_object().unwrap().clone());
                    let shared: Arc<str> = Arc::from(input);
                    let view = Input::from_arc_str(shared.clone());
                    let old = before_initialization(view.clone(), cfg.clone());
                    let current = ParseState::new_with_input(view.clone(), cfg.clone());
                    assert_eq!(format!("{old:?}"), format!("{current:?}"));
                    assert!(Arc::ptr_eq(&current.input.source, &view.source));
                    let from_string = ParseState::new(input, cfg.clone());
                    let from_shared = ParseState::new_shared(shared.clone(), cfg);
                    assert_eq!(format!("{old:?}"), format!("{from_string:?}"));
                    assert_eq!(format!("{old:?}"), format!("{from_shared:?}"));
                    assert!(Arc::ptr_eq(&from_shared.input.source, &shared));
                }
            }
        }
    }
}
