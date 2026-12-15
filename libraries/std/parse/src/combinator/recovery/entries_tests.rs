//! Compares payload construction, public calls, conversion, and value ownership for five recovery entry points.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_payload<T: Clone + Send + Sync + 'static>(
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
                            if state.recover_limits_exceeded() {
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

                            let sync = state.match_sync_token(&cursor, &rest);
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
fn before_insert<T: Clone + Send + Sync + 'static>(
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
fn before_recover<T>(term: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_payload(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Skip),
        None,
    )
}
fn before_wrapper_recover<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_recover(parser, until, with)
}
fn before_recover_with_default<T>(term: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_payload(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Default),
        None,
    )
}
fn before_wrapper_recover_with_default<T>(
    parser: Parser<T>,
    until: Parser<()>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_recover_with_default(parser, until, with)
}
fn before_recover_until<T>(term: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_payload(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Skip),
        None,
    )
}
fn before_wrapper_recover_until<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_recover_until(parser, until, with)
}
fn before_recover_with_context<T>(
    term: Parser<T>,
    until: Parser<()>,
    message: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_payload(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Context).with_context(message),
        None,
    )
}
fn before_wrapper_recover_with_context<T>(
    parser: Parser<T>,
    until: Parser<()>,
    message: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_recover_with_context(parser, until, message, with)
}
fn before_recover_missing<T>(
    term: Parser<T>,
    until: Parser<()>,
    token: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_insert(term, until, token, with)
}
fn before_wrapper_recover_missing<T>(
    parser: Parser<T>,
    until: Parser<()>,
    token: impl Into<String>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_recover_missing(parser, until, token, with)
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
    entry: (bool, bool, usize),
) -> (String, Vec<String>) {
    let (term_mode, sync_mode, policy_case, panic_at) = case;
    let (original, wrapper, kind) = entry;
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
    let named = Token {
        text: "β\n\0".into(),
        panic: false,
        events: events.clone(),
    };
    let marker = ParserId::fresh().as_u32();
    let parser = construct(term, until, named, fallback, original, wrapper, kind);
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
fn recovery_entries_preserve_payloads_both_paths_and_child_and_value_ownership() {
    let mut count = 0;
    for (text, offset) in [("", 0), ("β\nx", 2)] {
        for term in [0, 1, 4, 5] {
            for sync in [0, 1, 3] {
                for policy in [0, 1, 2, 4, 7] {
                    for panic_at in [0, 1] {
                        for packrat in [false, true] {
                            for cst in [false, true] {
                                for kind in 0..5 {
                                    for wrapper in [false, true] {
                                        let mut cfg = RunConfig {
                                            packrat,
                                            profile: true,
                                            left_recursion: LeftRecursionStrategy::Auto,
                                            ..RunConfig::default()
                                        };
                                        cfg.extensions.insert(
                                            "parse".into(),
                                            json!({"cst":cst}).as_object().unwrap().clone(),
                                        );
                                        let case = (term, sync, policy, panic_at);
                                        assert_eq!(
                                            observe(
                                                text,
                                                offset,
                                                case,
                                                cfg.clone(),
                                                (true, wrapper, kind)
                                            ),
                                            observe(
                                                text,
                                                offset,
                                                case,
                                                cfg,
                                                (false, wrapper, kind)
                                            ),
                                            "{text:?}/{case:?}/{wrapper}/{kind}"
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
    assert_eq!(count, 9600);
}

struct Token {
    text: String,
    panic: bool,
    events: Events,
}
impl From<Token> for String {
    fn from(token: Token) -> Self {
        token.events.lock().unwrap().1.push("変換".into());
        assert!(!token.panic, "変換panic");
        token.text.clone()
    }
}
impl Drop for Token {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push("変換値drop".into());
    }
}
fn construct<T: Clone + Send + Sync + 'static>(
    term: Parser<T>,
    until: Parser<()>,
    named: Token,
    with: T,
    original: bool,
    wrapper: bool,
    kind: usize,
) -> Parser<T> {
    match (original, wrapper, kind) {
        (true, false, 0) => before_recover(term, until, with),
        (true, true, 0) => before_wrapper_recover(term, until, with),
        (false, false, 0) => term.recover(until, with),
        (false, true, 0) => recover(term, until, with),
        (true, false, 1) => before_recover_with_default(term, until, with),
        (true, true, 1) => before_wrapper_recover_with_default(term, until, with),
        (false, false, 1) => term.recover_with_default(until, with),
        (false, true, 1) => recover_with_default(term, until, with),
        (true, false, 2) => before_recover_until(term, until, with),
        (true, true, 2) => before_wrapper_recover_until(term, until, with),
        (false, false, 2) => term.recover_until(until, with),
        (false, true, 2) => recover_until(term, until, with),
        (true, false, 3) => before_recover_with_context(term, until, named, with),
        (true, true, 3) => before_wrapper_recover_with_context(term, until, named, with),
        (false, false, 3) => term.recover_with_context(until, named, with),
        (false, true, 3) => recover_with_context(term, until, named, with),
        (true, false, 4) => before_recover_missing(term, until, named, with),
        (true, true, 4) => before_wrapper_recover_missing(term, until, named, with),
        (false, false, 4) => term.recover_missing(until, named, with),
        (false, true, 4) => recover_missing(term, until, named, with),
        _ => panic!("未知入口"),
    }
}
#[test]
fn recovery_conversion_panics_preserve_release_order_and_fresh_id_count() {
    for kind in [3, 4] {
        for wrapper in [false, true] {
            let run = |original| {
                let source: Arc<str> = Arc::from("x");
                let events: Events = Arc::new(Mutex::new((0, Vec::new())));
                let probe = Probe {
                    name: "term",
                    events: events.clone(),
                };
                let term = Parser::with_id(ParserId::from_raw(0x4000_0060), move |_| {
                    let _ = &probe;
                    Reply::Err {
                        error: ParseError::new("子", Input::new("").position()),
                        consumed: false,
                        committed: false,
                    }
                });
                let probe = Probe {
                    name: "until",
                    events: events.clone(),
                };
                let until = Parser::with_id(ParserId::from_raw(0x4000_0061), move |_| {
                    let _ = &probe;
                    panic!("未実行子")
                });
                let with = Value {
                    serial: 100,
                    panic_at: 0,
                    events: events.clone(),
                    source: Arc::downgrade(&source),
                    packrat: false,
                };
                let named = Token {
                    text: "変換".into(),
                    panic: true,
                    events: events.clone(),
                };
                let marker = ParserId::fresh().as_u32();
                assert!(catch_unwind(AssertUnwindSafe(|| construct(
                    term, until, named, with, original, wrapper, kind
                )))
                .is_err());
                assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), 1);
                assert_eq!(Arc::strong_count(&events), 1);
                let log = events.lock().unwrap().1.clone();
                log
            };
            assert_eq!(run(true), run(false));
        }
    }
}
