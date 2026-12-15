//! Compares first-only diagnostics, priority, saturation, extraction, and observation order with the five original methods.
use super::super::*;
impl ParseState {
    fn before_record_backtrack(&mut self) {
        self.backtrack_count = self.backtrack_count.saturating_add(1);
        if let Some(limit) = self.before_resource_limit("max_backtracks") {
            if self.backtrack_count > limit {
                self.before_set_budget_error(
                    "parser.budget.backtracks",
                    format!("parser backtracks exceed configured limit ({limit})"),
                );
            }
        }
        if let Some(observer) = self.observer.as_mut() {
            observer.record_backtrack();
        }
    }
    fn before_resource_limit(&self, key: &str) -> Option<usize> {
        self.run_config
            .extensions
            .get("limits")
            .and_then(|limits| limits.get(key))
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
    }
    fn before_set_budget_error(&mut self, code: &'static str, message: String) {
        if self.budget_error.is_none() {
            self.budget_error = Some(
                ParseError::new(message, self.input.position())
                    .with_code(code)
                    .with_extension("parser.resource", Value::String(code.into())),
            );
        }
    }
    fn before_enter_resource_scope(&mut self) -> Option<ParseError> {
        self.parser_invocations = self.parser_invocations.saturating_add(1);
        if self.parser_invocations == 1 {
            if let Some(limit) = self.before_resource_limit("max_input_bytes") {
                if self.input.remaining().len() > limit {
                    self.before_set_budget_error(
                        "parser.budget.input_bytes",
                        format!("parser input exceeds configured limit ({limit})"),
                    );
                }
            }
        }
        if let Some(limit) = self.before_resource_limit("max_ast_nodes") {
            if self.parser_invocations > limit {
                self.before_set_budget_error(
                    "parser.budget.ast_nodes",
                    format!("parser node count exceeds configured limit ({limit})"),
                );
            }
        }
        if let Some(limit) = self.before_resource_limit("max_depth") {
            if self.active_parsers.len() >= limit {
                self.before_set_budget_error(
                    "parser.budget.depth",
                    format!("parser depth exceeds configured limit ({limit})"),
                );
            }
        }
        self.budget_error.clone()
    }
    fn before_take_budget_error(&mut self) -> Option<ParseError> {
        self.budget_error.take()
    }
}

fn configs() -> Vec<RunConfig> {
    let mut result = vec![
        RunConfig::default(),
        RunConfig::default().with_extension("limits", |ext| ext),
    ];
    for input in [0, 1, 2, u64::MAX] {
        for nodes in [0, 1, 2, u64::MAX] {
            for depth in [0, 1, 2, u64::MAX] {
                for back in [0, 1, 2, u64::MAX] {
                    result.push(RunConfig::default().with_extension("limits", |mut ext| {
                        for (k, v) in [
                            ("max_input_bytes", input),
                            ("max_ast_nodes", nodes),
                            ("max_depth", depth),
                            ("max_backtracks", back),
                        ] {
                            ext.insert(k.into(), json!(v));
                        }
                        ext
                    }));
                }
            }
        }
    }
    for value in [json!(-1), json!(2.5), json!("2"), json!(null), json!(false)] {
        result.push(RunConfig::default().with_extension("limits", |mut ext| {
            for key in [
                "max_input_bytes",
                "max_ast_nodes",
                "max_depth",
                "max_backtracks",
                "max_memo_entries",
            ] {
                ext.insert(key.into(), value.clone());
            }
            ext
        }));
    }
    result
}
fn observe(
    cfg: RunConfig,
    text: &str,
    at: usize,
    initial: (usize, usize, usize, bool),
    original: bool,
) -> String {
    let (mut invocations, backtracks, active, prior) = initial;
    let mut state = ParseState::new(text, cfg);
    state.set_input(state.input().advance(at));
    state.parser_invocations = invocations;
    state.backtrack_count = backtracks;
    for n in 0..active {
        state
            .active_parsers
            .insert((ParserId::from_raw(0x5b00_0000 + n as u32), n));
    }
    state.enter_dsl("外側");
    state.push_diagnostic(ParseError::new("既存診断", state.input().position()));
    let input = state.input().clone();
    let count = Arc::strong_count(&input.source);
    if prior {
        state.budget_error = Some(
            ParseError::new("先行budget", state.input().position())
                .with_code("固定先行")
                .with_note("保持note")
                .with_extension("元", json!({"保持":true})),
        );
    }
    let mut events = Vec::new();
    for action in [0, 1, 2, 3, 4, 0, 4, 1, 0, 2] {
        let value = match action {
            0 => {
                let error = if original {
                    state.before_enter_resource_scope()
                } else {
                    state.enter_resource_scope()
                };
                invocations = invocations.saturating_add(1);
                assert_eq!(state.parser_invocations, invocations);
                format!("enter:{error:?}")
            }
            1 => {
                if original {
                    state.before_record_backtrack();
                } else {
                    state.record_backtrack();
                }
                format!("back:{:?}", state.observer)
            }
            2 => {
                let error = if original {
                    state.before_take_budget_error()
                } else {
                    state.take_budget_error()
                };
                format!("take:{error:?}")
            }
            3 => {
                if original {
                    state.before_set_budget_error("手動", "手動診断".into());
                } else {
                    state.set_budget_error("手動", "手動診断".into());
                }
                state.set_input(input.advance(input.remaining().len()));
                "set→末尾".into()
            }
            _ => format!(
                "limits:{:?}",
                [
                    "max_input_bytes",
                    "max_ast_nodes",
                    "max_depth",
                    "max_backtracks",
                    "max_memo_entries",
                    "unknown"
                ]
                .map(|key| if original {
                    state.before_resource_limit(key)
                } else {
                    state.resource_limit(key)
                })
            ),
        };
        assert_eq!(state.diagnostics.len(), 1);
        assert_eq!(state.dsl_stack, ["外側"]);
        assert_eq!(state.active_parsers.len(), active);
        assert!(state.memo.is_empty());
        assert!(!state.recovered);
        assert_eq!(state.recoveries, 0);
        assert_eq!(state.recover_resync_bytes, 0);
        assert!(state.layout_pending.is_empty());
        assert!(state.observed_tokens.is_empty());
        assert_eq!(Arc::strong_count(&input.source), count);
        events.push(format!(
            "{value}:{}:{}:{:?}:{:?}:{:?}:{:?}",
            state.parser_invocations,
            state.backtrack_count,
            state.budget_error,
            state.observer,
            state.input().position(),
            state.cst_builder
        ));
    }
    format!("{events:?}")
}
#[test]
fn resource_methods_preserve_check_order_initial_input_condition_bounds_and_ownership() {
    let mut count = 0;
    for cfg in configs() {
        for invocations in [0, 1, usize::MAX - 1, usize::MAX] {
            for backtracks in [0, 1, usize::MAX - 1, usize::MAX] {
                for active in 0..3 {
                    for prior in [false, true] {
                        for enabled in [false, true] {
                            for (text, at) in [("", 0), ("βabc", 0), ("β\nabc", 3), ("\0x", 1)] {
                                let mut cfg = cfg.clone();
                                cfg.profile = enabled;
                                cfg = cfg.with_extension("parse", |mut ext| {
                                    ext.insert("cst".into(), json!(enabled));
                                    ext
                                });
                                let case = (invocations, backtracks, active, prior);
                                assert_eq!(
                                    observe(cfg.clone(), text, at, case, true),
                                    observe(cfg, text, at, case, false),
                                    "{text:?}/{at}/{case:?}"
                                );
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 201984);
}
#[test]
fn public_parse_prioritizes_initial_input_and_preserves_ast_depth_and_saturation() {
    for packrat in [false, true] {
        for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
            for case in 0..4 {
                let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let copied = calls.clone();
                let parser = Parser::with_id(ParserId::from_raw(0x5b00_0030), move |state| {
                    copied.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Reply::Ok {
                        value: 7_i32,
                        span: empty_span(state.input()),
                        consumed: false,
                        committed: false,
                        rest: state.input().clone(),
                    }
                });
                let cfg = RunConfig {
                    packrat,
                    left_recursion: strategy,
                    profile: true,
                    ..RunConfig::default()
                }
                .with_extension("limits", |mut ext| {
                    ext.insert(
                        "max_input_bytes".into(),
                        json!(if case == 0 { 0 } else { 2 }),
                    );
                    ext.insert("max_ast_nodes".into(), json!(if case <= 1 { 0 } else { 2 }));
                    ext.insert("max_depth".into(), json!(if case <= 2 { 0 } else { 2 }));
                    ext
                });
                let mut state = ParseState::new("β", cfg);
                state.enter_dsl("外側");
                match parser.parse(&mut state) {
                    Reply::Err {
                        error,
                        consumed,
                        committed,
                    } => {
                        assert!(case < 3);
                        assert_eq!(
                            error.code,
                            Some(
                                [
                                    "parser.budget.input_bytes",
                                    "parser.budget.ast_nodes",
                                    "parser.budget.depth"
                                ][case]
                            )
                        );
                        assert_eq!((consumed, committed), (false, true));
                        assert_eq!(error.position.byte, 0);
                        assert!(error.source_dsl.is_none());
                        assert_eq!(
                            error.extensions["parser.resource"],
                            json!(error.code.unwrap())
                        );
                    }
                    Reply::Ok { value, .. } => {
                        assert_eq!(case, 3);
                        assert_eq!(value, 7);
                    }
                }
                assert_eq!(
                    calls.load(std::sync::atomic::Ordering::SeqCst),
                    usize::from(case == 3)
                );
                assert_eq!(state.parser_invocations, 1);
                assert_eq!(state.input().byte_offset(), 0);
            }
        }
        let mut state = ParseState::new(
            "",
            RunConfig {
                profile: true,
                ..RunConfig::default()
            },
        );
        state.backtrack_count = usize::MAX;
        state.record_backtrack();
        assert_eq!(state.backtrack_count, usize::MAX);
        assert_eq!(state.observer.as_ref().unwrap().profile.backtracks, 1);
    }
}
