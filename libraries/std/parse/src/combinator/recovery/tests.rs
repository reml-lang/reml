//! Compares recovery control, input, diagnostics, and ownership with the original implementations.
use super::super::*;
use super::{limits, sync_token};
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    with: T,
    meta: RecoverMeta,
    fixit: Option<ParseFixIt>,
) -> Parser<T> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        match term.parse(state) {
            ok @ Reply::Ok { .. } => ok,
            Reply::Err {
                error,
                consumed,
                committed,
            } => {
                if state.recover_config.mode != RecoverMode::Collect {
                    state.set_input(start_input);
                    return Reply::Err {
                        error,
                        consumed,
                        committed,
                    };
                }

                state.set_input(start_input.clone());
                let mut cursor = start_input.clone();
                loop {
                    state.set_input(cursor.clone());
                    match until.parse(state) {
                        Reply::Ok {
                            rest,
                            consumed: until_consumed,
                            ..
                        } => {
                            if !until_consumed {
                                let err = ParseError::new(
                                    "recover until が空成功しました",
                                    cursor.position(),
                                );
                                state.set_input(start_input);
                                return Reply::Err {
                                    error: err,
                                    consumed: false,
                                    committed: false,
                                };
                            }
                            if before_limits(state) {
                                state.set_input(start_input);
                                return Reply::Err {
                                    error,
                                    consumed,
                                    committed,
                                };
                            }
                            if let Some(limit) = state.recover_config.max_diagnostics {
                                if state.diagnostics.len() >= limit {
                                    state.set_input(start_input);
                                    return Reply::Err {
                                        error,
                                        consumed,
                                        committed,
                                    };
                                }
                            }

                            let sync = before_sync_token(state, &cursor, &rest);
                            let recover_meta = meta.clone().with_sync(sync);
                            let mut diagnostic = error.clone().with_recover(recover_meta.clone());
                            if let Some(fixit) = fixit.clone() {
                                diagnostic = diagnostic.with_fixit(fixit);
                            }
                            if state.recover_config.notes {
                                if let Some(context) = recover_meta.context.as_ref() {
                                    diagnostic = diagnostic.with_note(context.clone());
                                }
                            }
                            state.push_diagnostic(diagnostic);
                            state.set_input(rest.clone());
                            state.record_recovery();
                            state.recoveries = state.recoveries.saturating_add(1);
                            state.recovered = true;
                            let span = span_from_inputs(&start_input, &rest);
                            return Reply::Ok {
                                value: with.clone(),
                                span,
                                consumed: true,
                                committed: false,
                                rest,
                            };
                        }
                        Reply::Err {
                            consumed: until_consumed,
                            committed: until_committed,
                            error: until_err,
                        } => {
                            if until_consumed || until_committed {
                                state.set_input(start_input);
                                return Reply::Err {
                                    error: until_err,
                                    consumed: true,
                                    committed: until_committed,
                                };
                            }
                        }
                    }

                    if cursor.is_empty() {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed,
                        };
                    }

                    if let Some((idx, ch)) = cursor.remaining().char_indices().next() {
                        let step = ch.len_utf8().max(1);
                        let advance = idx + step;
                        state.recover_resync_bytes =
                            state.recover_resync_bytes.saturating_add(advance);
                        if let Some(limit) = state.recover_config.max_resync_bytes {
                            if state.recover_resync_bytes >= limit {
                                state.set_input(start_input);
                                return Reply::Err {
                                    error,
                                    consumed,
                                    committed,
                                };
                            }
                        }
                        cursor = cursor.advance(advance);
                    } else {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed,
                        };
                    }
                }
            }
        }
    })
}
fn before_limits(state: &ParseState) -> bool {
    if let Some(limit) = state.recover_config.max_recoveries {
        if state.recoveries >= limit {
            return true;
        }
    }
    if let Some(limit) = state.recover_config.max_resync_bytes {
        if state.recover_resync_bytes >= limit {
            return true;
        }
    }
    false
}
fn before_sync_token(state: &ParseState, start: &Input, end: &Input) -> Option<String> {
    let consumed_bytes = end.byte_offset().saturating_sub(start.byte_offset());
    let consumed = start.remaining().get(..consumed_bytes)?;
    if state.recover_config.sync_tokens.is_empty() {
        return Some(consumed.to_string());
    }
    if state
        .recover_config
        .sync_tokens
        .iter()
        .any(|token| token == consumed)
    {
        return Some(consumed.to_string());
    }
    state
        .recover_config
        .sync_tokens
        .iter()
        .find(|token| consumed.starts_with(token.as_str()))
        .cloned()
        .or_else(|| Some(consumed.to_string()))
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
    case: (usize, usize, usize, usize),
    cfg: RunConfig,
    original: bool,
) -> (String, Vec<String>) {
    let (term_mode, sync_mode, policy_case, panic_at) = case;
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
        name: "sync",
        events: events.clone(),
    };
    let until = Parser::with_id(ParserId::from_raw(0x4000_0041), move |state| {
        probe.events.lock().unwrap().1.push(format!(
            "sync:{}:{}:{}:{}",
            state.input().byte_offset(),
            state.recoveries,
            state.recover_resync_bytes,
            state.diagnostics.len()
        ));
        let input = state.input().clone();
        let step = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(step);
        state.set_input(rest.clone());
        if input.remaining().starts_with('x')
            || sync_mode == 2
            || (sync_mode == 1 && input.byte_offset() > offset)
        {
            if sync_mode == 5 {
                panic!("同期parse panic");
            }
            if sync_mode == 3 || sync_mode == 4 {
                return Reply::Err {
                    error: ParseError::new("同期不可逆", input.position()).with_note("同期note"),
                    consumed: sync_mode == 3,
                    committed: sync_mode == 4,
                };
            }
            if sync_mode != 6 {
                if sync_mode == 7 {
                    state.recover_config.max_diagnostics = Some(1);
                    state.recoveries = state.recoveries.saturating_add(1);
                }
                let rest = if sync_mode == 1 || sync_mode == 2 {
                    input.clone()
                } else {
                    rest
                };
                return Reply::Ok {
                    value: (),
                    span: input.span_to(&rest),
                    consumed: sync_mode != 1,
                    committed: true,
                    rest,
                };
            }
        }
        Reply::Err {
            error: ParseError::new("同期拒否", input.position()),
            consumed: false,
            committed: false,
        }
    });
    let term_weak = Arc::downgrade(&term.f);
    let sync_weak = Arc::downgrade(&until.f);
    let meta = RecoverMeta::collect(match policy_case % 4 {
        0 => RecoverAction::Skip,
        1 => RecoverAction::Default,
        2 => RecoverAction::Insert,
        _ => RecoverAction::Context,
    })
    .with_context("回復文脈")
    .with_inserted("補う");
    let fixit = if policy_case & 1 == 0 {
        None
    } else {
        Some(ParseFixIt::InsertToken {
            token: "追加".into(),
        })
    };
    let marker = ParserId::fresh().as_u32();
    let parser = if original {
        before(term, until, fallback, meta, fixit)
    } else {
        term.recover_with_payload(until, fallback, meta, fixit)
    };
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
fn recovery_preserves_initial_parse_sync_limits_diagnostics_value_clones_and_ownership() {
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
            for sync in 0..8 {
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
                                    let case = (term, sync, policy, panic_at);
                                    assert_eq!(
                                        observe(text, offset, case, cfg.clone(), true),
                                        observe(text, offset, case, cfg, false),
                                        "{text:?}/{offset}/{case:?}"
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
    assert_eq!(count, 73728);
}
#[test]
fn recovery_limits_preserve_legacy_boundaries_and_check_order() {
    let mut count = 0;
    for max_recoveries in [None, Some(0), Some(1), Some(usize::MAX)] {
        for max_resync_bytes in [None, Some(0), Some(1), Some(usize::MAX)] {
            for recoveries in [0, 1, usize::MAX] {
                for bytes in [0, 1, usize::MAX] {
                    let mut state = ParseState::new("", RunConfig::default());
                    state.recover_config.max_recoveries = max_recoveries;
                    state.recover_config.max_resync_bytes = max_resync_bytes;
                    state.recoveries = recoveries;
                    state.recover_resync_bytes = bytes;
                    assert_eq!(before_limits(&state), state.recover_limits_exceeded());
                    assert_eq!(
                        before_limits(&state),
                        limits(&state.recover_config, recoveries, bytes)
                    );
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 144);
}
#[test]
fn sync_token_lookup_preserves_legacy_character_boundaries_order_and_fallback() {
    let mut count = 0;
    for text in ["", "x", "xy", "βx", "β\nx"] {
        for tokens in [
            vec![],
            vec!["x".to_string()],
            vec!["xy".into(), "x".into()],
            vec!["x".into(), "xy".into()],
            vec!["β".into(), "βx".into()],
            vec!["".into(), "x".into()],
        ] {
            let mut state = ParseState::new(text, RunConfig::default());
            state.recover_config.sync_tokens = tokens;
            for begin in text
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(text.len()))
            {
                for end in text
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(text.len()))
                {
                    let start = Input::new(text).advance(begin);
                    let rest = Input::new(text).advance(end);
                    assert_eq!(
                        before_sync_token(&state, &start, &rest),
                        state.match_sync_token(&start, &rest)
                    );
                    assert_eq!(
                        before_sync_token(&state, &start, &rest),
                        sync_token(&state.recover_config.sync_tokens, &start, &rest)
                    );
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 234);
}
#[test]
fn public_recovery_preserves_sync_consumption_restoration_diagnostics_payload_and_saturation() {
    let cfg = RunConfig {
        packrat: false,
        profile: true,
        left_recursion: LeftRecursionStrategy::Auto,
        ..RunConfig::default()
    };
    let until = Parser::with_id(ParserId::from_raw(0x4000_0042), |state| Reply::Ok {
        value: (),
        span: empty_span(state.input()),
        consumed: true,
        committed: true,
        rest: state.input().clone(),
    });
    let parser = fail::<String>("初回").recover_with_payload(
        until,
        "既定".into(),
        RecoverMeta::collect(RecoverAction::Context).with_context("文脈"),
        Some(ParseFixIt::InsertToken {
            token: "欠落".into(),
        }),
    );
    let mut state = ParseState::new("βx", cfg.clone());
    state.recover_config.mode = RecoverMode::Collect;
    state.recover_config.notes = true;
    state.recoveries = usize::MAX;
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
            assert_eq!(span.end.byte, 0);
            assert!(consumed && !committed);
            assert_eq!(rest.byte_offset(), 0);
        }
        other => panic!("{other:?}"),
    }
    assert!(state.recovered);
    assert_eq!(state.recoveries, usize::MAX);
    assert_eq!(state.diagnostics.len(), 1);
    assert_eq!(state.diagnostics[0].notes, vec!["文脈".to_string()]);
    assert_eq!(
        state.diagnostics[0].fixits,
        vec![ParseFixIt::InsertToken {
            token: "欠落".into()
        }]
    );
    assert_eq!(
        state.diagnostics[0].recover.as_ref().unwrap().sync,
        Some("".into())
    );
    let parser = fail::<String>("初回").recover(cut_here(), "既定".into());
    let mut state = ParseState::new("x", cfg);
    state.recover_config.mode = RecoverMode::Collect;
    match parser.parse(&mut state) {
        Reply::Err {
            error,
            consumed,
            committed,
        } => {
            assert_eq!(error.message, "recover until が空成功しました");
            assert!(!consumed && !committed);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(state.input().byte_offset(), 0);
    assert!(state.diagnostics.is_empty());
    assert!(!state.recovered);
}
