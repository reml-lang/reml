//! Compares batch results, early exit, drops, and public I/O with the original two runners and two field accessors.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn before_run_with_state<T>(
    parser: &Parser<T>,
    state: &mut ParseState,
    cfg: &RunConfig,
) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let debug = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let reply = parser.parse(state);
    if let Some(error) = state.take_budget_error() {
        return ParseResult::from_error(error, cfg.legacy_result);
    }
    let mut result = match reply {
        Reply::Ok {
            value, span, rest, ..
        } => {
            if debug {
                eprintln!("[combinator::run_with_state] callback returned ok");
            }
            state.set_input(rest);
            if cfg.require_eof && !state.input().is_empty() {
                let error = ParseError::new("未消費の入力が残っています", state.input().position());
                ParseResult::from_error(error, cfg.legacy_result)
            } else {
                if debug {
                    eprintln!("[combinator::run_with_state] before from_value");
                }
                ParseResult::from_value(value, span)
            }
        }
        Reply::Err { error, .. } => ParseResult::from_error(error, cfg.legacy_result),
    };

    let diagnostics = state.take_diagnostics();
    if !diagnostics.is_empty() {
        result.extend_diagnostics(diagnostics);
    }
    result.recovered |= state.recovered;
    if let Some((profile, output)) = before_take_profile(state) {
        if let Some(path) = output {
            if let Err(err) = write_profile_report(&profile, &path) {
                eprintln!("parse profile 出力に失敗しました: {err}");
            }
        }
        result.profile = Some(profile);
    }
    result
}

fn before_run_with_state_cst<T>(
    parser: &Parser<T>,
    state: &mut ParseState,
    cfg: &RunConfig,
) -> ParseResult<CstOutput<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let debug_cst = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let reply = parser.parse(state);
    if let Some(error) = state.take_budget_error() {
        return ParseResult::from_error(error, cfg.legacy_result);
    }
    let mut result = match reply {
        Reply::Ok {
            value, span, rest, ..
        } => {
            if debug_cst {
                eprintln!("[combinator::run_with_state_cst] callback returned ok");
            }
            state.set_input(rest);
            if cfg.require_eof && !state.input().is_empty() {
                let error = ParseError::new("未消費の入力が残っています", state.input().position());
                ParseResult::from_error(error, cfg.legacy_result)
            } else {
                if debug_cst {
                    eprintln!("[combinator::run_with_state_cst] before take_cst");
                }
                let cst = before_take_cst(state).unwrap_or_else(CstNode::empty);
                if debug_cst {
                    eprintln!("[combinator::run_with_state_cst] after take_cst");
                    eprintln!("[combinator::run_with_state_cst] before from_value");
                }
                ParseResult::from_value(CstOutput { ast: value, cst }, span)
            }
        }
        Reply::Err { error, .. } => ParseResult::from_error(error, cfg.legacy_result),
    };

    let diagnostics = state.take_diagnostics();
    if !diagnostics.is_empty() {
        result.extend_diagnostics(diagnostics);
    }
    result.recovered |= state.recovered;
    if let Some((profile, output)) = before_take_profile(state) {
        if let Some(path) = output {
            if let Err(err) = write_profile_report(&profile, &path) {
                eprintln!("parse profile 出力に失敗しました: {err}");
            }
        }
        result.profile = Some(profile);
    }
    result
}

fn before_take_cst(state: &mut ParseState) -> Option<CstNode> {
    let end = state.input.position();
    state.cst_builder.take().map(|builder| builder.finish(end))
}

fn before_take_profile(state: &mut ParseState) -> Option<(ParserProfile, Option<PathBuf>)> {
    let memo_entries = state.memo.len();
    state
        .observer
        .take()
        .and_then(|observer| observer.finalize(memo_entries))
}

type Events = Arc<Mutex<(usize, Vec<String>)>>;
struct Tracked {
    serial: usize,
    panic_at: usize,
    events: Events,
    source: std::sync::Weak<str>,
}
impl std::fmt::Debug for Tracked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Tracked").field(&self.serial).finish()
    }
}
impl Clone for Tracked {
    fn clone(&self) -> Self {
        let serial = {
            let mut log = self.events.lock().unwrap();
            log.0 += 1;
            let serial = log.0;
            log.1.push(format!(
                "clone:{}->{serial}:{}",
                self.serial,
                self.source.strong_count()
            ));
            serial
        };
        assert_ne!(serial, self.panic_at, "値clone境界");
        Self {
            serial,
            panic_at: self.panic_at,
            events: self.events.clone(),
            source: self.source.clone(),
        }
    }
}
impl Drop for Tracked {
    fn drop(&mut self) {
        self.events.lock().unwrap().1.push(format!(
            "drop:{}:{}",
            self.serial,
            self.source.strong_count()
        ));
    }
}
struct Probe(Events);
impl Drop for Probe {
    fn drop(&mut self) {
        self.0.lock().unwrap().1.push("drop-parser".into());
    }
}
fn config(flags: usize) -> RunConfig {
    let mut cfg = RunConfig {
        require_eof: flags & 1 != 0,
        legacy_result: flags & 2 != 0,
        packrat: flags & 4 != 0,
        profile: flags & 8 != 0,
        left_recursion: if flags & 32 == 0 {
            LeftRecursionStrategy::Auto
        } else {
            LeftRecursionStrategy::Off
        },
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":flags&16!=0}).as_object().unwrap().clone(),
    );
    cfg
}
fn snapshot(state: &mut ParseState) -> String {
    let memo = std::mem::take(&mut state.memo);
    let extensions = std::mem::take(&mut state.run_config.extensions);
    let shown = format!("{state:?}");
    state.memo = memo;
    state.run_config.extensions = extensions;
    let extensions = state
        .run_config
        .extensions
        .iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut keys = state.memo.keys().copied().collect::<Vec<_>>();
    keys.sort();
    let entries = keys
        .into_iter()
        .map(|key| {
            let value = &state.memo[&key];
            if let Some(reply) = value.downcast_ref::<Reply<Tracked>>() {
                format!("{key:?}:{reply:?}")
            } else {
                format!("{key:?}:{:?}", value.downcast_ref::<String>())
            }
        })
        .collect::<Vec<_>>();
    format!(
        "{shown}|memo={entries:?}|extensions={extensions:?}|refs={}",
        Arc::strong_count(&state.input.source)
    )
}
fn compare_one(
    before: bool,
    cst: bool,
    flags: usize,
    mode: usize,
    input_index: usize,
) -> (String, Vec<String>) {
    let (source, start) = match input_index {
        0 => ("", 0),
        1 => ("β\n尾\0", 0),
        2 => ("β\n尾\0", 2),
        _ => ("β\n尾\0", 7),
    };
    let source: Arc<str> = Arc::from(source);
    let weak = Arc::downgrade(&source);
    let events: Events = Arc::new(Mutex::new((0, Vec::new())));
    let value = Tracked {
        serial: 0,
        panic_at: if mode == 9 {
            1
        } else if mode == 10 {
            2
        } else {
            usize::MAX
        },
        events: events.clone(),
        source: weak.clone(),
    };
    let probe = Probe(events.clone());
    let parser = Parser::with_id(ParserId::from_raw(0x5c00_0001), move |state| {
        probe.0.lock().unwrap().1.push(format!(
            "child:{}:{}:{}",
            state.input().byte_offset(),
            state.parser_invocations,
            Arc::strong_count(&state.input.source)
        ));
        let input = state.input().clone();
        let first = input
            .remaining()
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(0);
        let rest = input.advance(if mode == 1 {
            input.remaining().len()
        } else if mode == 11 {
            0
        } else {
            first
        });
        state.set_input(if (2..=5).contains(&mode) || mode == 7 {
            input.advance(input.remaining().len())
        } else {
            rest.clone()
        });
        state.push_diagnostic(ParseError::new("子診断", input.position()).with_code("batch.child"));
        state.record_backtrack();
        state.recovered |= mode & 1 != 0;
        if let Some(builder) = state.cst_builder.as_mut() {
            builder.push_token(CstToken {
                kind: TextString::from("識別"),
                text: TextString::from("値"),
                span: input.span_to(&rest),
            });
        }
        if mode == 6 || mode == 7 {
            state.set_budget_error("parser.budget.child", "子予算".into());
        }
        assert_ne!(mode, 8, "子parse境界");
        if (2..=5).contains(&mode) || mode == 7 {
            Reply::Err {
                error: ParseError::new("子失敗", input.position()).with_code("batch.failure"),
                consumed: mode & 1 != 0,
                committed: mode & 2 != 0,
            }
        } else {
            Reply::Ok {
                value: value.clone(),
                span: input.span_to(&rest),
                consumed: true,
                committed: true,
                rest,
            }
        }
    });
    let cfg = config(flags);
    let mut state_cfg = cfg.clone();
    state_cfg.require_eof = !cfg.require_eof;
    state_cfg.legacy_result = !cfg.legacy_result;
    if mode == 13 {
        state_cfg.extensions.insert(
            "limits".into(),
            json!({"max_ast_nodes":0}).as_object().unwrap().clone(),
        );
    }
    let mut state =
        ParseState::new_with_input(Input::from_arc_str(source).advance(start), state_cfg);
    state.enter_dsl("親");
    state.enter_dsl("子");
    state.enter_embedded_parent_dsl("外");
    state.recovered = input_index & 1 != 0;
    state.layout_pending.push_back("保持".into());
    state.layout_stack.push(7);
    state.memo.insert(
        (ParserId::from_raw(0x5c00_0002), 0),
        Box::new(String::from("既存")),
    );
    if flags & 1 == 0 {
        state.push_diagnostic(
            ParseError::new("先行", state.input().position()).with_code("batch.prior"),
        );
    }
    if mode == 12 {
        state.set_budget_error("parser.budget.prior", "先行予算".into());
    }
    if let Some(observer) = state.observer.as_mut() {
        observer.enabled = input_index != 2;
        observer.profile = ParserProfile {
            packrat_hits: 3,
            packrat_misses: 4,
            backtracks: 5,
            recoveries: 6,
            left_recursion_guard_hits: 7,
            memo_entries: 8,
        };
    }
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if cst {
            if before {
                let result = before_run_with_state_cst(&parser, &mut state, &cfg);
                let shown = format!("{result:?}|{}", snapshot(&mut state));
                drop(result);
                shown
            } else {
                let result = run_with_state_cst(&parser, &mut state, &cfg);
                let shown = format!("{result:?}|{}", snapshot(&mut state));
                drop(result);
                shown
            }
        } else if before {
            let result = before_run_with_state(&parser, &mut state, &cfg);
            let shown = format!("{result:?}|{}", snapshot(&mut state));
            drop(result);
            shown
        } else {
            let result = run_with_state(&parser, &mut state, &cfg);
            let shown = format!("{result:?}|{}", snapshot(&mut state));
            drop(result);
            shown
        }
    }));
    let shown = match outcome {
        Ok(shown) => format!("ok:{shown}"),
        Err(_) => format!("panic:{}", snapshot(&mut state)),
    };
    drop(state);
    drop(parser);
    assert_eq!(weak.strong_count(), 0);
    let log = events.lock().unwrap().1.clone();
    (shown, log)
}
#[test]
fn batch_runners_preserve_results_early_budget_exit_dirty_state_and_drop_order() {
    for flags in 0..64 {
        for mode in 0..14 {
            for input in 0..4 {
                for cst in [false, true] {
                    assert_eq!(
                        compare_one(true, cst, flags, mode, input),
                        compare_one(false, cst, flags, mode, input),
                        "flags={flags},mode={mode},input={input},cst={cst}"
                    );
                }
            }
        }
    }
}
fn string_parser() -> Parser<String> {
    Parser::with_id(ParserId::from_raw(0x5c00_0003), |state| {
        let input = state.input().clone();
        let rest = input.advance(2);
        state.set_input(rest.clone());
        if let Some(builder) = state.cst_builder.as_mut() {
            builder.push_token(CstToken {
                kind: TextString::from("識別"),
                text: TextString::from("β"),
                span: input.span_to(&rest),
            });
        }
        Reply::Ok {
            value: String::from("β"),
            span: input.span_to(&rest),
            consumed: true,
            committed: true,
            rest,
        }
    })
}
#[test]
fn four_public_runners_match_expected_cst_and_profile_outputs() {
    for flags in 0..8 {
        let cfg = RunConfig {
            require_eof: flags & 1 != 0,
            legacy_result: flags & 2 != 0,
            profile: flags & 4 != 0,
            ..RunConfig::default()
        };
        for entry in 0..4 {
            let parser = string_parser();
            let (result, cst) = match entry {
                0 => (run(&parser, "βx", &cfg), None),
                1 => (run_shared(&parser, Arc::from("βx"), &cfg), None),
                2 => {
                    let r = run_with_cst(&parser, "βx", &cfg);
                    let cst = r.value.as_ref().map(|v| v.cst.clone());
                    (
                        ParseResult {
                            value: r.value.map(|v| v.ast),
                            span: r.span,
                            diagnostics: r.diagnostics,
                            recovered: r.recovered,
                            legacy_error: r.legacy_error,
                            profile: r.profile,
                        },
                        cst,
                    )
                }
                _ => {
                    let r = run_with_cst_shared(&parser, Arc::from("βx"), &cfg);
                    let cst = r.value.as_ref().map(|v| v.cst.clone());
                    (
                        ParseResult {
                            value: r.value.map(|v| v.ast),
                            span: r.span,
                            diagnostics: r.diagnostics,
                            recovered: r.recovered,
                            legacy_error: r.legacy_error,
                            profile: r.profile,
                        },
                        cst,
                    )
                }
            };
            if cfg.require_eof {
                assert!(result.value.is_none());
                assert!(result.span.is_none());
                assert_eq!(result.diagnostics.len(), 1);
                assert_eq!(result.diagnostics[0].message, "未消費の入力が残っています");
                assert_eq!(result.diagnostics[0].position.byte, 2);
                assert_eq!(result.legacy_error.is_some(), cfg.legacy_result);
                assert!(cst.is_none());
            } else {
                assert_eq!(result.value.as_deref(), Some("β"));
                assert_eq!(result.span.unwrap().end.byte, 2);
                assert!(result.diagnostics.is_empty());
                assert!(result.legacy_error.is_none());
                if entry >= 2 {
                    let cst = cst.unwrap();
                    assert_eq!(cst.children.len(), 1);
                    assert_eq!(cst.span.end.byte, 2);
                }
            }
            assert!(!result.recovered);
            assert_eq!(result.profile.is_some(), cfg.profile);
            let mut budget_cfg = cfg.clone();
            budget_cfg.extensions.insert(
                "limits".into(),
                json!({"max_ast_nodes":0}).as_object().unwrap().clone(),
            );
            let error = if entry < 2 {
                if entry == 0 {
                    run(&parser, "βx", &budget_cfg)
                } else {
                    run_shared(&parser, Arc::from("βx"), &budget_cfg)
                }
            } else {
                let r = if entry == 2 {
                    run_with_cst(&parser, "βx", &budget_cfg)
                } else {
                    run_with_cst_shared(&parser, Arc::from("βx"), &budget_cfg)
                };
                ParseResult {
                    value: r.value.map(|v| v.ast),
                    span: r.span,
                    diagnostics: r.diagnostics,
                    recovered: r.recovered,
                    legacy_error: r.legacy_error,
                    profile: r.profile,
                }
            };
            assert!(error.value.is_none());
            assert!(error.profile.is_none());
            assert!(!error.recovered);
            assert_eq!(error.diagnostics.len(), 1);
            assert_eq!(error.diagnostics[0].code, Some("parser.budget.ast_nodes"));
            assert_eq!(error.legacy_error.is_some(), cfg.legacy_result);
        }
    }
    for cst in [false, true] {
        for enabled in [false, true] {
            let mut cfg = RunConfig {
                profile: true,
                ..RunConfig::default()
            };
            cfg.extensions.insert(
                "parse".into(),
                json!({"cst":cst}).as_object().unwrap().clone(),
            );
            let mut state = ParseState::new("βx", cfg);
            state.observer.as_mut().unwrap().enabled = enabled;
            state
                .memo
                .insert((ParserId::from_raw(9), 0), Box::new(1_u32));
            let node = state.take_cst();
            assert_eq!(node.is_some(), cst);
            assert!(state.cst_builder.is_none());
            assert!(state.take_cst().is_none());
            let profile = state.take_profile();
            assert_eq!(profile.is_some(), enabled);
            if let Some((profile, path)) = profile {
                assert_eq!(profile.memo_entries, 1);
                assert!(path.is_none());
            }
            assert!(state.observer.is_none());
            assert!(state.take_profile().is_none());
        }
    }
}
fn profile_case(before: bool, cst: bool, mode: usize, path: &Path) -> (String, Option<Vec<u8>>) {
    let mut cfg = RunConfig {
        profile: true,
        packrat: true,
        legacy_result: true,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "parse".into(),
        json!({"cst":true}).as_object().unwrap().clone(),
    );
    let mut state = ParseState::new("βx", cfg.clone());
    state.observer.as_mut().unwrap().profile_output = Some(path.to_path_buf());
    if mode == 1 {
        state.observer.as_mut().unwrap().enabled = false;
    }
    if mode == 2 {
        state.set_budget_error("parser.budget.prior", "先行".into());
    }
    if mode == 3 {
        cfg.require_eof = true;
    }
    let parser = string_parser();
    let result = if cst {
        let r = if before {
            before_run_with_state_cst(&parser, &mut state, &cfg)
        } else {
            run_with_state_cst(&parser, &mut state, &cfg)
        };
        format!("{r:?}")
    } else {
        let r = if before {
            before_run_with_state(&parser, &mut state, &cfg)
        } else {
            run_with_state(&parser, &mut state, &cfg)
        };
        format!("{r:?}")
    };
    let bytes = std::fs::read(path).ok();
    if mode == 1 || mode == 2 {
        assert!(bytes.is_none());
    }
    let state_shown = snapshot(&mut state);
    if mode == 2 {
        assert!(state.observer.is_some());
        assert!(state.cst_builder.is_some());
    } else {
        assert!(state.observer.is_none());
    }
    drop(state);
    drop(parser);
    (format!("{result}|{state_shown}"), bytes)
}
#[test]
fn profile_output_preserves_success_failure_disabled_and_early_budget_paths() {
    let dir = std::env::temp_dir().join(format!("cmr-batch-profile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let blocked = dir.join("blocked");
    std::fs::write(&blocked, "parent file").unwrap();
    for cst in [false, true] {
        for mode in 0..4 {
            for path in [dir.join("nested/report.json"), blocked.join("report.json")] {
                let _ = std::fs::remove_file(&path);
                let before = profile_case(true, cst, mode, &path);
                if path.starts_with(dir.join("nested")) && mode != 1 && mode != 2 {
                    let data: serde_json::Value =
                        serde_json::from_slice(before.1.as_ref().unwrap()).unwrap();
                    assert_eq!(data["packrat_misses"], json!(1));
                    assert_eq!(data["memo_entries"], json!(1));
                }
                let _ = std::fs::remove_file(&path);
                let current = profile_case(false, cst, mode, &path);
                assert_eq!(before, current, "cst={cst},mode={mode},path={path:?}");
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
