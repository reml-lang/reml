use crate::*;

#[allow(clippy::too_many_arguments)]
fn before_eval_recover_block<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: NodeId,
    open: NodeId,
    close: NodeId,
    value: &PlanValue,
    context: &[Arc<str>],
    start: usize,
    depth: usize,
) -> Reply {
    let mut failure = evaluator.eval(child, start, depth + 1);
    if failure.is_success() || failure.resource_limited || failure.callback_failed {
        return failure;
    }
    if evaluator.metrics.recovered_count >= evaluator.limits.max_diagnostics as u64 {
        return evaluator.resource("parse.resource.diagnostic_limit", start);
    }
    let mut cursor = start;
    let mut scanned = 0usize;
    let mut delimiter_depth = 0usize;
    loop {
        if scanned > evaluator.limits.max_recovery_scan {
            return evaluator.resource("parse.resource.recovery_scan_limit", cursor);
        }
        let opened = evaluator.eval(open, cursor, depth + 1);
        if opened.is_success() {
            if opened.offset == cursor {
                return evaluator.resource("parse.recovery.empty_delimiter", cursor);
            }
            delimiter_depth = delimiter_depth.saturating_add(1);
            cursor = opened.offset;
            scanned = cursor.saturating_sub(start);
            continue;
        }
        if opened.consumed || opened.committed || opened.resource_limited || opened.callback_failed
        {
            return opened;
        }

        let closed = evaluator.eval(close, cursor, depth + 1);
        if closed.is_success() {
            if closed.offset == cursor {
                return evaluator.resource("parse.recovery.empty_delimiter", cursor);
            }
            cursor = closed.offset;
            if delimiter_depth <= 1 {
                let start_byte = evaluator.input.byte_offset(start);
                let end_byte = evaluator.input.byte_offset(cursor);
                let span = ByteSpan {
                    start: start_byte,
                    end: end_byte,
                };
                let mut diagnostic = failure
                    .diagnostics
                    .pop()
                    .unwrap_or_else(|| evaluator.diagnostic("valid input", start));
                diagnostic.code = "parse.recovered.skip".into();
                diagnostic.severity = DiagnosticSeverity::Warning;
                let mut merged_context = SmallVec::new();
                merged_context.extend(context.iter().cloned());
                merged_context.extend(diagnostic.context.drain(..));
                diagnostic.context = merged_context;
                diagnostic
                    .context
                    .truncate(evaluator.limits.max_context_depth);
                diagnostic.primary_span = Some(span.clone());
                diagnostic.action = Some(RecoveryAction::Skip {
                    span,
                    until: "block close".into(),
                });
                evaluator.metrics.recovered_count =
                    evaluator.metrics.recovered_count.saturating_add(1);
                return Reply {
                    value: Some(value.clone()),
                    offset: cursor,
                    consumed: cursor > start,
                    committed: false,
                    recovered: true,
                    callback_failed: false,
                    resource_limited: false,
                    diagnostics: vec![diagnostic],
                };
            }
            delimiter_depth = delimiter_depth.saturating_sub(1);
            scanned = cursor.saturating_sub(start);
            continue;
        }
        if closed.consumed || closed.committed || closed.resource_limited || closed.callback_failed
        {
            return closed;
        }

        let Some(next) = evaluator.input.next_cursor(cursor) else {
            return failure;
        };
        cursor = next;
        scanned = cursor.saturating_sub(start);
    }
}

#[derive(Default)]
struct ScanHost {
    calls: Vec<(CallbackRef, PlanValue)>,
    outcome: u8,
}
impl CallbackHost for ScanHost {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        let prior = self.calls.len();
        self.calls.push((callback.clone(), value.clone()));
        match self.outcome {
            0 => Ok(PlanValue::Bool(true)),
            1 => Ok(PlanValue::Bool(false)),
            2 => Ok(PlanValue::Int(42)),
            3 => Err(CallbackError {
                code: "fixture.scan".into(),
                message: "走査を拒否".into(),
            }),
            4 if prior == 0 => Ok(PlanValue::Bool(true)),
            4 => Ok(PlanValue::Bool(false)),
            5 if prior < 2 => Ok(PlanValue::Bool(true)),
            5 => Ok(PlanValue::Text("誤型".into())),
            6 if prior < 2 => Ok(PlanValue::Bool(true)),
            6 => Err(CallbackError {
                code: "fixture.scan.late".into(),
                message: "途中拒否".into(),
            }),
            _ => Ok(PlanValue::Bool(matches!(
                value,
                PlanValue::Char('a' | '雪' | '🦀')
            ))),
        }
    }
}

struct BlockTrial<'a> {
    nodes: &'a [PlanNode],
    open: NodeId,
    close: NodeId,
    context: &'a [Arc<str>],
    max_scan: usize,
    max_diagnostics: usize,
    max_context: usize,
    recovered: u64,
    start: usize,
    mode: u8,
    outcome: u8,
    max_steps: u64,
    max_depth: usize,
    max_items: usize,
    repeated: u64,
    observation: bool,
    rollback: bool,
}

fn run_block(input: &str, trial: &BlockTrial<'_>, legacy: bool) -> serde_json::Value {
    let start = trial.start;
    let mode = trial.mode;
    use lexer::{
        LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
        LEXER_FORMAT_VERSION,
    };
    let lexer = lexer_engine::CompiledLexer::compile(LexerSpec {
        version: LEXER_FORMAT_VERSION,
        initial_mode: "default".into(),
        modes: vec!["default".into()],
        rules: ["a", "雪", "(", ")", "?"]
            .into_iter()
            .enumerate()
            .map(|(kind, text)| LexerRule {
                name: format!("fixture{kind}"),
                token_kind: kind as u32 + 1,
                pattern: LexerPattern::Literal { text: text.into() },
                priority: 1,
                channel: TokenChannel::Main,
                active_modes: vec!["default".into()],
                mode_action: ModeAction::Stay,
            })
            .collect(),
        limits: LexerLimits::default(),
        metadata: Default::default(),
    })
    .unwrap();
    let tokens = lexer.tokenize("文字fixture", input);
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: trial.nodes.to_vec(),
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits {
        max_repeat_items: trial.max_items,
        max_diagnostics: trial.max_diagnostics,
        max_recovery_scan: trial.max_scan,
        max_context_depth: trial.max_context,
        max_steps: trial.max_steps,
        max_call_depth: trial.max_depth,
        ..ExecutionLimits::default()
    };
    let mut host = ScanHost {
        outcome: trial.outcome,
        ..ScanHost::default()
    };
    let mut evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: match mode {
            0 => ExecutionInput::Text(input),
            1 => ExecutionInput::Bytes(input.as_bytes()),
            _ => ExecutionInput::tokens(&tokens),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 0,
            callback_count: 7,
            repeat_item_count: trial.repeated,
            recovered_count: trial.recovered,
            ..ExecutionMetrics::default()
        },
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: trial.rollback,
        observation_active: trial.observation,
    };
    let previous = ACTIVE_OBSERVATION.with(|cell| {
        cell.replace(if trial.observation {
            Some(ObservationCollector {
                config: ObservationConfig {
                    trace: true,
                    rule_timing: false,
                    max_trace_events: 5,
                },
                trace: Vec::new(),
                dropped_trace_events: 0,
                rule_timings: BTreeMap::new(),
            })
        } else {
            None
        })
    });
    let value = PlanValue::Text("fallback".into());
    let reply = if legacy {
        before_eval_recover_block(
            &mut evaluator,
            NodeId(0),
            trial.open,
            trial.close,
            &value,
            trial.context,
            start,
            0,
        )
    } else {
        evaluator.eval_recover_block(
            NodeId(0),
            trial.open,
            trial.close,
            &value,
            trial.context,
            start,
            0,
        )
    };
    let observation = ACTIVE_OBSERVATION.with(|cell| {
        let current = cell.replace(previous);
        current.map(|current| (current.trace, current.dropped_trace_events))
    });
    let text_sharing = match &reply.value {
        Some(PlanValue::List(values)) => values.first().and_then(|first| match first {
            PlanValue::Text(first) => Some(
                values
                    .iter()
                    .map(|value| match value {
                        PlanValue::Text(value) => Arc::ptr_eq(first, value),
                        _ => false,
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        }),
        _ => None,
    };
    serde_json::json!([
        reply.value,
        reply.offset,
        reply.consumed,
        reply.committed,
        reply.recovered,
        reply.callback_failed,
        reply.resource_limited,
        reply.diagnostics,
        evaluator.metrics,
        evaluator.host.calls,
        format!("{:?}", evaluator.layout),
        evaluator.layout_rollback_required,
        observation,
        text_sharing
    ])
}

#[test]
fn block_recovery_matches_original_open_close_order_state_scan_units_callbacks_and_trace() {
    let callback = CallbackRef::Named {
        symbol: "fixture.recovery".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let variants = vec![
        vec![PlanNode::TokenLexeme { text: "x".into() }],
        vec![PlanNode::ByteLiteral { byte: b'x' }],
        vec![PlanNode::Literal { text: "x".into() }],
        vec![PlanNode::Item],
        vec![PlanNode::Value {
            value: PlanValue::Unit,
        }],
        vec![PlanNode::Satisfy {
            callback: callback.clone(),
            expected: "predicate".into(),
        }],
        vec![
            PlanNode::Cut { child: NodeId(1) },
            PlanNode::Literal { text: "x".into() },
        ],
        vec![
            PlanNode::Then {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::Item,
            PlanNode::Literal { text: "x".into() },
        ],
    ];
    let context = [Arc::<str>::from("outer"), Arc::<str>::from("inner")];
    for input in ["", "a", "a?", "(a)", "((雪))?", "a\n"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..4 {
                    for (max_steps, max_depth, max_scan, max_diagnostics, max_context) in [
                        (200, 100, 20, 3, 4),
                        (0, 100, 20, 3, 4),
                        (200, 0, 20, 3, 4),
                        (200, 100, 0, 3, 0),
                        (200, 100, 2, 0, 1),
                    ] {
                        for recovered in [0, 2] {
                            for observation in [false, true] {
                                for rollback in [false, true] {
                                    for child_nodes in &variants {
                                        let open = NodeId(child_nodes.len() as u32);
                                        let close = NodeId(child_nodes.len() as u32 + 1);
                                        let endpoints = vec![
                                            vec![
                                                PlanNode::Literal { text: "(".into() },
                                                PlanNode::Literal { text: ")".into() },
                                            ],
                                            vec![
                                                PlanNode::TokenLexeme { text: "(".into() },
                                                PlanNode::TokenLexeme { text: ")".into() },
                                            ],
                                            vec![
                                                PlanNode::ByteLiteral { byte: b'(' },
                                                PlanNode::ByteLiteral { byte: b')' },
                                            ],
                                            vec![
                                                PlanNode::Value {
                                                    value: PlanValue::Unit,
                                                },
                                                PlanNode::Value {
                                                    value: PlanValue::Unit,
                                                },
                                            ],
                                            vec![
                                                PlanNode::Cut {
                                                    child: NodeId(child_nodes.len() as u32 + 2),
                                                },
                                                PlanNode::Literal { text: ")".into() },
                                                PlanNode::Literal { text: "(".into() },
                                            ],
                                            vec![
                                                PlanNode::Satisfy {
                                                    callback: callback.clone(),
                                                    expected: "open predicate".into(),
                                                },
                                                PlanNode::Literal { text: ")".into() },
                                            ],
                                        ];
                                        for endpoint_nodes in endpoints {
                                            let mut nodes = child_nodes.clone();
                                            nodes.extend(endpoint_nodes);
                                            let trial = BlockTrial {
                                                nodes: &nodes,
                                                open,
                                                close,
                                                context: &context,
                                                start,
                                                mode,
                                                outcome,
                                                max_steps,
                                                max_depth,
                                                max_items: 4,
                                                repeated: 0,
                                                observation,
                                                rollback,
                                                max_scan,
                                                max_diagnostics,
                                                max_context,
                                                recovered,
                                            };
                                            assert_eq!(run_block(input,&trial,false),run_block(input,&trial,true),"{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{max_scan}/{max_diagnostics}/{max_context}/{recovered}/{observation}/{rollback}/{nodes:?}");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn block_nested_text_tokens_bytes_and_empty_delimiter_paths_are_reached() {
    let nodes = [
        PlanNode::Literal { text: "x".into() },
        PlanNode::Literal { text: "(".into() },
        PlanNode::Literal { text: ")".into() },
    ];
    let context = [Arc::<str>::from("outer")];
    let mut trial = BlockTrial {
        nodes: &nodes,
        open: NodeId(1),
        close: NodeId(2),
        context: &context,
        start: 0,
        mode: 0,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
        max_items: 4,
        repeated: 0,
        observation: true,
        rollback: false,
        max_scan: 20,
        max_diagnostics: 3,
        max_context: 4,
        recovered: 0,
    };
    let current = run_block("((雪))", &trial, false);
    assert_eq!(current, run_block("((雪))", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 7);
    assert_eq!(current[7][0]["severity"], "warning");
    assert_eq!(current[8]["recovered_count"], 1);
    let token_nodes = [
        PlanNode::TokenLexeme { text: "x".into() },
        PlanNode::TokenLexeme { text: "(".into() },
        PlanNode::TokenLexeme { text: ")".into() },
    ];
    trial.nodes = &token_nodes;
    trial.mode = 2;
    let current = run_block("(雪)", &trial, false);
    assert_eq!(current, run_block("(雪)", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 3);
    assert_eq!(current[7][0]["primary_span"]["end"], 5);
    let byte_nodes = [
        PlanNode::ByteLiteral { byte: b'x' },
        PlanNode::ByteLiteral { byte: b'(' },
        PlanNode::ByteLiteral { byte: b')' },
    ];
    trial.nodes = &byte_nodes;
    trial.mode = 1;
    let current = run_block("(a)", &trial, false);
    assert_eq!(current, run_block("(a)", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 3);
    let empty_nodes = [
        PlanNode::Literal { text: "x".into() },
        PlanNode::Value {
            value: PlanValue::Unit,
        },
        PlanNode::Literal { text: ")".into() },
    ];
    trial.nodes = &empty_nodes;
    trial.mode = 0;
    let current = run_block("(a)", &trial, false);
    assert_eq!(current, run_block("(a)", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[7][0]["code"], "parse.recovery.empty_delimiter");
}
