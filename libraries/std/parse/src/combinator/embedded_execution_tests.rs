//! Compares callbacks, clones, drops, diagnostics, child state, and LSP metadata with the original implementation.
use super::super::*;
use crate::lsp::LspServer;
use crate::parse::embedded::EmbeddedBoundary;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Combinator for parsing an embedded DSL.
fn before_embedded_dsl<T>(spec: EmbeddedDslSpec<T>) -> Parser<EmbeddedNode<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let spec = Arc::new(spec);
    Parser::new(move |state| {
        let parent_path = state.current_embedded_parent_dsl_path();
        let graph = EmbeddedDslGraph::from_parent_path(&parent_path, &spec.dsl_id);
        let parent_id = graph.edges.last().map(|edge| edge.parent_id.clone());
        let mode_label = match spec.mode {
            EmbeddedMode::ParallelSafe => "ParallelSafe",
            EmbeddedMode::SequentialOnly => "SequentialOnly",
            EmbeddedMode::Exclusive => "Exclusive",
        };
        let input = state.input().clone();
        let Some(after_start) = spec.boundary.match_start(&input) else {
            return Reply::Err {
                error: ParseError::new("埋め込み DSL の開始境界が見つかりません", input.position()),
                consumed: false,
                committed: false,
            };
        };

        let content_start = after_start.clone();
        let remaining = after_start.remaining();
        let end_index = match remaining.find(spec.boundary.end.as_str()) {
            Some(index) => index,
            None => {
                let end_of_input = after_start.advance(remaining.len());
                return Reply::Err {
                    error: ParseError::new(
                        "埋め込み DSL の終了境界が見つかりません",
                        after_start.position(),
                    )
                    .with_source_dsl(spec.dsl_id.clone())
                    .with_embedded_metadata(
                        input.span_to(&end_of_input),
                        parent_id.clone(),
                        graph.clone(),
                        mode_label,
                        spec.boundary.start.clone(),
                        spec.boundary.end.clone(),
                    ),
                    consumed: true,
                    committed: false,
                };
            }
        };
        let content = &remaining[..end_index];
        let after_content = after_start.advance(end_index);
        let after_end = after_content.advance(spec.boundary.end.len());
        let span = input.span_to(&after_end);

        let mut embedded_state = ParseState::new(content, state.run_config.clone());
        embedded_state.enter_dsl(&spec.dsl_id);
        embedded_state.set_embedded_parent_dsl_path(parent_path.clone());
        embedded_state.set_context_bridge(Some(spec.context.clone()));
        let execution_guard = acquire_embedded_execution(&spec.dsl_id, spec.mode);
        let embedded_reply = spec.parser.parse(&mut embedded_state);
        drop(execution_guard);
        embedded_state.exit_dsl();
        let mut diagnostics = embedded_state.take_diagnostics();
        let base_pos = content_start.position();

        for diag in diagnostics.iter_mut() {
            diag.position = shift_position(base_pos, diag.position);
            if diag.source_dsl.is_none() {
                diag.source_dsl = Some(spec.dsl_id.clone());
            }
            if diag.embedded_metadata.is_none() {
                diag.embedded_metadata = Some(EmbeddedDiagnosticMetadata {
                    span: span.clone(),
                    parent_id: parent_id.clone(),
                    graph: graph.clone(),
                    mode: mode_label.to_string(),
                    start: spec.boundary.start.clone(),
                    end: spec.boundary.end.clone(),
                });
            } else if let Some(metadata) = diag.embedded_metadata.as_mut() {
                if metadata.parent_id.is_none() {
                    metadata.parent_id = parent_id.clone();
                }
                metadata.graph = graph.clone();
            }
        }
        for diag in diagnostics.iter().cloned() {
            state.push_diagnostic(diag);
        }

        match embedded_reply {
            Reply::Ok {
                value,
                span: _embedded_span,
                rest,
                committed: embedded_committed,
                ..
            } => {
                if state.run_config.require_eof && !rest.is_empty() {
                    let mut error = ParseError::new("未消費の入力が残っています", rest.position())
                        .with_source_dsl(spec.dsl_id.clone());
                    error.position = shift_position(base_pos, error.position);
                    return Reply::Err {
                        error,
                        consumed: true,
                        committed: embedded_committed,
                    };
                }
                if let Some(server) = spec.lsp.clone() {
                    state.register_embedded_lsp_route(
                        span.clone(),
                        spec.dsl_id.clone(),
                        graph.root_id.clone(),
                        graph.path.clone(),
                        server,
                    );
                }
                Reply::Ok {
                    value: EmbeddedNode {
                        dsl_id: spec.dsl_id.clone(),
                        parent_id: parent_id.clone(),
                        graph: graph.clone(),
                        span: span.clone(),
                        mode: spec.mode,
                        boundary: spec.boundary.clone(),
                        ast: value,
                        cst: None,
                        diagnostics,
                        has_lsp: spec.lsp.is_some(),
                    },
                    span,
                    consumed: true,
                    committed: embedded_committed,
                    rest: after_end,
                }
            }
            Reply::Err {
                mut error,
                committed,
                ..
            } => {
                if error.source_dsl.is_none() {
                    error.source_dsl = Some(spec.dsl_id.clone());
                }
                if error.embedded_metadata.is_none() {
                    error.embedded_metadata = Some(EmbeddedDiagnosticMetadata {
                        span: span.clone(),
                        parent_id: parent_id.clone(),
                        graph: graph.clone(),
                        mode: mode_label.to_string(),
                        start: spec.boundary.start.clone(),
                        end: spec.boundary.end.clone(),
                    });
                } else if let Some(metadata) = error.embedded_metadata.as_mut() {
                    if metadata.parent_id.is_none() {
                        metadata.parent_id = parent_id.clone();
                    }
                    metadata.graph = graph.clone();
                }
                error.position = shift_position(base_pos, error.position);
                Reply::Err {
                    error,
                    consumed: true,
                    committed,
                }
            }
        }
    })
}

struct ValueProbe {
    value: usize,
    events: Arc<Mutex<Vec<String>>>,
}
impl Clone for ValueProbe {
    fn clone(&self) -> Self {
        self.events
            .lock()
            .unwrap()
            .push(format!("clone:{}", self.value));
        Self {
            value: self.value,
            events: Arc::clone(&self.events),
        }
    }
}
impl Drop for ValueProbe {
    fn drop(&mut self) {
        self.events
            .lock()
            .unwrap()
            .push(format!("drop:{}", self.value));
    }
}
impl fmt::Debug for ValueProbe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ValueProbe").field(&self.value).finish()
    }
}

#[derive(Clone, Copy)]
struct Case {
    mode: EmbeddedMode,
    input: &'static str,
    response: usize,
    eof: bool,
    metadata: usize,
    lsp: bool,
    packrat: bool,
    parent: bool,
    child_id: ParserId,
    outer_id: ParserId,
}

fn execute(case: Case, before: bool) -> (String, String, Vec<String>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::clone(&events);
    let child = Parser::with_id(case.child_id, move |state| {
        observed.lock().unwrap().push(format!(
            "callback:{:?}:{:?}:{:?}:{:?}",
            state.input(),
            state.dsl_stack,
            state.embedded_parent_dsl_stack,
            state.context_bridge
        ));
        let position = state.input().position();
        for idx in 0..2 {
            let mut diagnostic = ParseError::new(format!("子診断{idx}"), position);
            if case.metadata > 0 {
                diagnostic.source_dsl = Some("existing-child".into());
                diagnostic.embedded_metadata = Some(EmbeddedDiagnosticMetadata {
                    span: Span::new(position, position),
                    parent_id: if case.metadata == 2 {
                        Some("existing-parent".into())
                    } else {
                        None
                    },
                    graph: EmbeddedDslGraph::from_parent_path(&[], "old-graph"),
                    mode: "existing-mode".into(),
                    start: "existing-start".into(),
                    end: "existing-end".into(),
                });
            }
            state.push_diagnostic(diagnostic);
        }
        let value = ValueProbe {
            value: 7,
            events: Arc::clone(&observed),
        };
        if case.response == 5 {
            panic!("固定callback panic");
        }
        if case.response == 1 || case.response == 3 || case.response == 4 {
            let mut error = ParseError::new("子拒否", position);
            if case.metadata > 0 {
                error.source_dsl = Some("existing-error".into());
                error.embedded_metadata = state.diagnostics[0].embedded_metadata.clone();
            }
            return Reply::Err {
                error,
                consumed: case.response == 4,
                committed: case.response == 3,
            };
        }
        let input = state.input().clone();
        let bytes = if case.response == 0 {
            input.remaining().len()
        } else {
            0
        };
        let rest = input.advance(bytes);
        Reply::Ok {
            value,
            span: input.span_to(&rest),
            consumed: bytes > 0,
            committed: case.metadata == 2,
            rest,
        }
    });
    let spec = EmbeddedDslSpec {
        dsl_id: "fixture-dsl".into(),
        boundary: EmbeddedBoundary::new("<", ">"),
        parser: child,
        lsp: if case.lsp {
            Some(LspServer::new())
        } else {
            None
        },
        mode: case.mode,
        context: ContextBridge::Inherit(vec!["scope".into(), "type_env".into()]),
    };
    let mut parser = if before {
        before_embedded_dsl(spec)
    } else {
        embedded_dsl(spec)
    };
    // Give both independent factories the same ID so the test can compare public memoization and active keys.
    parser.id = case.outer_id;
    let cfg = RunConfig {
        packrat: case.packrat,
        require_eof: case.eof,
        profile: true,
        left_recursion: crate::run_config::LeftRecursionStrategy::Off,
        ..RunConfig::default()
    };
    let mut state = ParseState::new(&format!("\n  {}", case.input), cfg);
    state.set_input(state.input().advance(3));
    if case.parent {
        state.set_embedded_parent_dsl_path(vec!["root".into(), "parent".into()]);
    }
    state.push_diagnostic(ParseError::new("親診断保持", state.input().position()));
    let result = catch_unwind(AssertUnwindSafe(|| parser.parse(&mut state)));
    let reply = match &result {
        Ok(reply) => format!("{reply:?}"),
        Err(_) => "panic".into(),
    };
    let mut memo_keys: Vec<_> = state
        .memo
        .keys()
        .map(|(id, offset)| (id.as_u32(), *offset))
        .collect();
    memo_keys.sort_unstable();
    let mut active: Vec<_> = state
        .active_parsers
        .iter()
        .map(|(id, offset)| (id.as_u32(), *offset))
        .collect();
    active.sort_unstable();
    let registry = state.take_embedded_lsp_registry();
    let routes: Vec<_> = (3..12)
        .filter_map(|byte| {
            registry
                .resolve_route(InputPosition {
                    byte,
                    line: 2,
                    column: 3,
                })
                .map(|route| {
                    (
                        byte,
                        route.dsl_id.clone(),
                        route.root_id.clone(),
                        route.graph_path.clone(),
                        route.span.clone(),
                    )
                })
        })
        .collect();
    let state_projection = format!(
        "{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}",
        state.input,
        state.diagnostics,
        state.dsl_stack,
        state.embedded_parent_dsl_stack,
        state.context_bridge,
        state.observer,
        memo_keys,
        active,
        routes,
        (state.parser_invocations, state.backtrack_count)
    );
    drop(result);
    drop(state);
    drop(parser);
    let trace = events.lock().unwrap().clone();
    (reply, state_projection, trace)
}

#[test]
fn embedded_parser_preserves_boundaries_callbacks_clone_drop_and_child_state() {
    let mut cases = 0;
    for mode in [
        EmbeddedMode::ParallelSafe,
        EmbeddedMode::SequentialOnly,
        EmbeddedMode::Exclusive,
    ] {
        for input in ["", "bad", "<β", "<β>", "<>\n", "<β\nx>"] {
            for response in 0..6 {
                for eof in [false, true] {
                    for metadata in 0..3 {
                        for lsp in [false, true] {
                            for packrat in [false, true] {
                                for parent in [false, true] {
                                    let case = Case {
                                        mode,
                                        input,
                                        response,
                                        eof,
                                        metadata,
                                        lsp,
                                        packrat,
                                        parent,
                                        child_id: ParserId::fresh(),
                                        outer_id: ParserId::fresh(),
                                    };
                                    assert_eq!(
                                        execute(case, false),
                                        execute(case, true),
                                        "case {cases}"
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
    assert_eq!(cases, 5184);
}

#[test]
fn embedded_callback_panic_releases_guard_for_another_thread() {
    for mode in [
        EmbeddedMode::ParallelSafe,
        EmbeddedMode::SequentialOnly,
        EmbeddedMode::Exclusive,
    ] {
        for before in [true, false] {
            let case = Case {
                mode,
                input: "<β>",
                response: 5,
                eof: true,
                metadata: 0,
                lsp: false,
                packrat: true,
                parent: false,
                child_id: ParserId::fresh(),
                outer_id: ParserId::fresh(),
            };
            assert_eq!(execute(case, before).0, "panic");
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                let guard = acquire_embedded_execution("fixture-dsl", mode);
                drop(guard);
                tx.send(()).unwrap();
            });
            rx.recv_timeout(std::time::Duration::from_secs(2))
                .expect("callback panic後のguardは解放される");
            worker.join().unwrap();
        }
    }
}
