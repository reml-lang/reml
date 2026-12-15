//! Compares depth, progress, side effects, and ownership with the original synchronization and panic recovery paths.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn before_sync(open: Parser<()>, close: Parser<()>) -> Parser<()> {
    Parser::new(move |state| {
        let start_input = state.input().clone();
        let mut cursor = start_input.clone();
        let mut depth = 0usize;

        loop {
            state.set_input(cursor.clone());
            match open.parse(state) {
                Reply::Ok { rest, consumed, .. } => {
                    if !consumed || cursor.byte_offset() == rest.byte_offset() {
                        let err =
                            ParseError::new("panic_block が空成功しました", cursor.position());
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    depth = depth.saturating_add(1);
                    cursor = rest.clone();
                    continue;
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => {
                    if consumed || committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed,
                        };
                    }
                }
            }

            state.set_input(cursor.clone());
            match close.parse(state) {
                Reply::Ok { rest, consumed, .. } => {
                    if !consumed || cursor.byte_offset() == rest.byte_offset() {
                        let err =
                            ParseError::new("panic_block が空成功しました", cursor.position());
                        state.set_input(start_input);
                        return Reply::Err {
                            error: err,
                            consumed: false,
                            committed: false,
                        };
                    }
                    if depth == 0 {
                        let span = span_from_inputs(&start_input, &rest);
                        state.set_input(rest.clone());
                        return Reply::Ok {
                            value: (),
                            span,
                            consumed: true,
                            committed: false,
                            rest,
                        };
                    }
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let span = span_from_inputs(&start_input, &rest);
                        state.set_input(rest.clone());
                        return Reply::Ok {
                            value: (),
                            span,
                            consumed: true,
                            committed: false,
                            rest,
                        };
                    }
                    cursor = rest.clone();
                    continue;
                }
                Reply::Err {
                    error,
                    consumed,
                    committed,
                } => {
                    if consumed || committed {
                        state.set_input(start_input);
                        return Reply::Err {
                            error,
                            consumed,
                            committed,
                        };
                    }
                }
            }

            if cursor.is_empty() {
                let err = ParseError::new(
                    "panic_block が同期点を見つけられませんでした",
                    cursor.position(),
                );
                state.set_input(start_input);
                return Reply::Err {
                    error: err,
                    consumed: false,
                    committed: false,
                };
            }

            if let Some((idx, ch)) = cursor.remaining().char_indices().next() {
                let step = ch.len_utf8().max(1);
                cursor = cursor.advance(idx + step);
            } else {
                let err = ParseError::new(
                    "panic_block が同期点を見つけられませんでした",
                    cursor.position(),
                );
                state.set_input(start_input);
                return Reply::Err {
                    error: err,
                    consumed: false,
                    committed: false,
                };
            }
        }
    })
}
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
fn before_panic_until<T>(term: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_payload(
        term,
        until,
        with,
        RecoverMeta::collect(RecoverAction::Skip).with_context("panic"),
        None,
    )
}
fn before_wrapper_panic_until<T>(parser: Parser<T>, until: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_panic_until(parser, until, with)
}
fn before_panic_block<T>(term: Parser<T>, open: Parser<()>, close: Parser<()>, with: T) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    let sync = before_sync(open, close);
    before_payload(
        term,
        sync,
        with,
        RecoverMeta::collect(RecoverAction::Skip).with_context("panic_block"),
        None,
    )
}
fn before_wrapper_panic_block<T>(
    parser: Parser<T>,
    open: Parser<()>,
    close: Parser<()>,
    with: T,
) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    before_panic_block(parser, open, close, with)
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

fn delimiter(name: &'static str, id: u32, ch: char, mode: usize, events: Events) -> Parser<()> {
    let probe = Probe { name, events };
    Parser::with_id(ParserId::from_raw(id), move |state| {
        probe.events.lock().unwrap().1.push(format!(
            "{name}:{}:{}:{}:{}",
            state.input().byte_offset(),
            state.recoveries,
            state.recover_resync_bytes,
            state.diagnostics.len()
        ));
        let input = state.input().clone();
        let matched = input.remaining().starts_with(ch);
        let bytes = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(if mode == 1 || mode == 2 { 0 } else { bytes });
        state.set_input(rest.clone());
        if matched || mode == 1 || mode == 2 {
            if mode == 6 {
                panic!("子delimiter panic");
            }
            if mode == 4 || mode == 5 {
                return Reply::Err {
                    error: ParseError::new(name, input.position()).with_note("子note"),
                    consumed: mode == 4,
                    committed: mode == 5,
                };
            }
            if mode == 7 {
                state.set_input(input.advance(input.remaining().len()));
                state.push_diagnostic(ParseError::new("子副作用", input.position()));
                state.meta_registry.register(
                    ParserId::from_raw(id),
                    ParserMetaKind::Token,
                    name,
                    None,
                );
                let span = input.span_to(&rest);
                state.record_semantic_token(name, span.clone());
                state.record_cst_token(name.into(), input.remaining()[..bytes].into(), span);
            }
            return Reply::Ok {
                value: (),
                span: input.span_to(&rest),
                consumed: mode != 1 && mode != 3,
                committed: true,
                rest,
            };
        }
        Reply::Err {
            error: ParseError::new(name, input.position()),
            consumed: false,
            committed: false,
        }
    })
}
enum Constructed {
    Raw(Parser<()>),
    Recovered(Parser<Value>),
}
impl Constructed {
    fn id(&self) -> ParserId {
        match self {
            Self::Raw(p) => p.id(),
            Self::Recovered(p) => p.id(),
        }
    }
    fn refs(&self) -> usize {
        match self {
            Self::Raw(p) => Arc::strong_count(&p.f),
            Self::Recovered(p) => Arc::strong_count(&p.f),
        }
    }
    fn clone_check(&self) {
        match self {
            Self::Raw(p) => {
                let q = p.clone();
                assert_eq!(q.id(), p.id());
            }
            Self::Recovered(p) => {
                let q = p.clone();
                assert_eq!(q.id(), p.id());
            }
        }
    }
    fn parse(&self, state: &mut ParseState) -> String {
        match self {
            Self::Raw(p) => shown(p.parse(state), |_| "unit".into()),
            Self::Recovered(p) => shown(p.parse(state), |v| v.serial.to_string()),
        }
    }
}
fn shown<T>(reply: Reply<T>, value: impl FnOnce(T) -> String) -> String {
    match reply {
        Reply::Ok {
            value: v,
            span,
            consumed,
            committed,
            rest,
        } => format!("ok:{}:{span:?}:{consumed}:{committed}:{rest:?}", value(v)),
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!("err:{error:?}:{consumed}:{committed}"),
    }
}
fn construct(
    original: bool,
    kind: usize,
    term: Parser<Value>,
    open: Parser<()>,
    close: Parser<()>,
    fallback: Value,
) -> Constructed {
    match (original, kind) {
        (true, 0) => Constructed::Raw(before_sync(open, close)),
        (false, 0) => Constructed::Raw(panic_block_sync(open, close)),
        (true, 1) => Constructed::Recovered(before_panic_block(term, open, close, fallback)),
        (false, 1) => Constructed::Recovered(term.panic_block(open, close, fallback)),
        (true, 2) => {
            Constructed::Recovered(before_wrapper_panic_block(term, open, close, fallback))
        }
        (false, 2) => Constructed::Recovered(panic_block(term, open, close, fallback)),
        (true, 3) => Constructed::Recovered(before_panic_until(term, close, fallback)),
        (false, 3) => Constructed::Recovered(term.panic_until(close, fallback)),
        (true, 4) => Constructed::Recovered(before_wrapper_panic_until(term, close, fallback)),
        (false, 4) => Constructed::Recovered(panic_until(term, close, fallback)),
        _ => panic!("未知入口"),
    }
}
fn observe(
    text: &str,
    offset: usize,
    cfg: RunConfig,
    case: (usize, usize, usize, usize, usize, bool),
) -> (String, Vec<String>) {
    let (open_mode, close_mode, policy_case, panic_at, kind, original) = case;
    let modes = (open_mode, close_mode);
    let source: Arc<str> = Arc::from(text);
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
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
    let term = Parser::with_id(ParserId::from_raw(0x4000_0070), move |state| {
        probe
            .events
            .lock()
            .unwrap()
            .1
            .push(format!("term:{}", state.input().byte_offset()));
        let input = state.input().clone();
        state.set_input(
            input.advance(
                input
                    .remaining()
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(0),
            ),
        );
        Reply::Err {
            error: ParseError::new("初回", input.position()).with_note("元note"),
            consumed: true,
            committed: true,
        }
    });
    let open = delimiter("open", 0x4000_0071, '(', modes.0, events.clone());
    let close = delimiter("close", 0x4000_0072, ')', modes.1, events.clone());
    let term_weak = Arc::downgrade(&term.f);
    let open_weak = Arc::downgrade(&open.f);
    let close_weak = Arc::downgrade(&close.f);
    let marker = ParserId::fresh().as_u32();
    let parser = construct(original, kind, term, open, close, fallback);
    // Release owned values unused by the dispatcher before construction finishes.
    let root = parser.id();
    let fresh = if kind == 1 || kind == 2 { 2 } else { 1 };
    assert_eq!(root.as_u32().wrapping_sub(marker), fresh);
    assert_eq!(ParserId::fresh().as_u32().wrapping_sub(marker), fresh + 1);
    parser.clone_check();
    let mut state = ParseState::new_shared(source.clone(), cfg);
    policy(&mut state, policy_case);
    let mut observations = Vec::new();
    for _ in 0..2 {
        state.set_input(Input::from_arc_str(source.clone()).advance(offset));
        let result = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)))
            .unwrap_or_else(|_| "panic".into());
        let mut keys: Vec<_> = state
            .memo
            .keys()
            .map(|(id, at)| {
                let delta = id.as_u32().wrapping_sub(marker);
                (
                    if (1..=fresh).contains(&delta) {
                        delta
                    } else {
                        id.as_u32()
                    },
                    *at,
                )
            })
            .collect();
        keys.sort();
        observations.push(format!(
            "{result}:{keys:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{}:{}:{}:{}:{}:{}",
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
            "refs:{}:{}:{}:{}:{}:observed={:?}:stack={:?}",
            Arc::strong_count(&source),
            term_weak.strong_count(),
            open_weak.strong_count(),
            close_weak.strong_count(),
            parser.refs(),
            state.observed_tokens,
            state.dsl_stack
        ));
    }
    let start = events.lock().unwrap().1.len();
    drop(state);
    let end = events.lock().unwrap().1.len();
    drop(parser);
    // Normalize the original HashMap order only at memo teardown. Preserve child and value release order.
    let log = events.lock().unwrap().1.clone();
    let mut teardown = log[start..end].to_vec();
    assert!(teardown.iter().all(|v| v.starts_with("drop-value:")));
    teardown.sort();
    let mut ordered = log[..start].to_vec();
    ordered.push(format!("memo-drop:{teardown:?}"));
    ordered.extend_from_slice(&log[end..]);
    (format!("{observations:?}"), ordered)
}
fn configured(packrat: bool, cst: bool, strategy: LeftRecursionStrategy) -> RunConfig {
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
    cfg
}
#[test]
fn block_sync_preserves_open_close_nesting_progress_and_side_effect_order() {
    let mut count = 0;
    for (text, at) in [
        ("", 0),
        (")tail", 0),
        ("(())tail", 0),
        ("((β\n))tail", 0),
        ("(", 0),
        ("β)", 2),
        ("()())", 0),
        ("β\0)", 0),
    ] {
        for open in 0..8 {
            for close in 0..8 {
                for packrat in [false, true] {
                    for cst in [false, true] {
                        for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto] {
                            let cfg = configured(packrat, cst, strategy);
                            assert_eq!(
                                observe(text, at, cfg.clone(), (open, close, 7, 0, 0, true)),
                                observe(text, at, cfg, (open, close, 7, 0, 0, false)),
                                "{text:?}/{at}/{open}/{close}"
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 4096);
}
#[test]
fn panic_recovery_entries_preserve_metadata_diagnostics_limits_and_value_clones() {
    let mut count = 0;
    for (text, at) in [("", 0), ("((β\n))tail", 0), ("β)", 2)] {
        for open in [0, 1, 4, 7] {
            for close in [0, 2, 5, 7] {
                for policy in [0, 1, 5, 7] {
                    for panic_at in [0, 1] {
                        for packrat in [false, true] {
                            for cst in [false, true] {
                                for strategy in
                                    [LeftRecursionStrategy::Off, LeftRecursionStrategy::Auto]
                                {
                                    for kind in 1..5 {
                                        let cfg = configured(packrat, cst, strategy);
                                        assert_eq!(observe(text,at,cfg.clone(),(open,close,policy,panic_at,kind,true)),observe(text,at,cfg,(open,close,policy,panic_at,kind,false)),"{text:?}/{at}/{open}/{close}/{policy}/{panic_at}/{kind}");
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
    assert_eq!(count, 12288);
}
#[test]
fn block_sync_preserves_zero_depth_saturation_nonconsumption_and_rewind() {
    for depth in [0, 1, 2, usize::MAX] {
        let mut old = depth;
        let before = if old == 0 {
            true
        } else {
            old = old.saturating_sub(1);
            old == 0
        };
        let mut now = depth;
        assert_eq!(before, super::closes(&mut now));
        assert_eq!(old, now);
    }
    let start = Input::new("abcd").advance(2);
    for (consumed, at, expected) in [
        (false, 0, false),
        (false, 2, false),
        (false, 4, false),
        (true, 0, true),
        (true, 2, false),
        (true, 4, true),
    ] {
        let rest = Input::new("abcd").advance(at);
        assert_eq!(expected, super::progressed(&start, &rest, consumed));
    }
    let cfg = configured(false, false, LeftRecursionStrategy::Auto);
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let parser = panic_block_sync(
        delimiter("open", 0x4000_0080, '(', 0, events.clone()),
        delimiter("close", 0x4000_0081, ')', 0, events),
    );
    let mut state = ParseState::new("((β\n))tail", cfg);
    match parser.parse(&mut state) {
        Reply::Ok {
            span,
            consumed,
            committed,
            rest,
            ..
        } => {
            assert!(consumed && !committed);
            assert_eq!(span.start.byte, 0);
            assert_eq!(span.end.byte, 7);
            assert_eq!(rest.remaining(), "tail");
            assert_eq!(state.input().byte_offset(), 7);
        }
        other => panic!("{other:?}"),
    }
}
