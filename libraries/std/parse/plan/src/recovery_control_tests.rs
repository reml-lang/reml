use crate::*;

fn before_eval_recover<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: NodeId,
    spec: RecoverySpec<'_>,
    start: usize,
    depth: usize,
) -> Reply {
    let RecoverySpec {
        until,
        value,
        context,
        strategy,
    } = spec;
    let mut failure = evaluator.eval(child, start, depth + 1);
    if failure.is_success() || failure.resource_limited || failure.callback_failed {
        return failure;
    }
    if evaluator.metrics.recovered_count >= evaluator.limits.max_diagnostics as u64 {
        let mut diagnostic = evaluator.diagnostic("diagnostic budget", start);
        diagnostic.code = "parse.resource.diagnostic_limit".into();
        diagnostic.cause = DiagnosticCause::Resource;
        diagnostic.stage = Some("execution".into());
        let mut reply = Reply::failure(diagnostic, start, start);
        reply.resource_limited = true;
        return reply;
    }
    let start_byte = evaluator.input.byte_offset(start);
    let mut recovered_diagnostic = failure
        .diagnostics
        .pop()
        .unwrap_or_else(|| evaluator.diagnostic("valid input", start));
    recovered_diagnostic.severity = DiagnosticSeverity::Warning;
    let mut merged_context = SmallVec::new();
    merged_context.extend(context.iter().cloned());
    merged_context.extend(recovered_diagnostic.context.drain(..));
    recovered_diagnostic.context = merged_context;
    recovered_diagnostic
        .context
        .truncate(evaluator.limits.max_context_depth);

    if let RecoveryStrategy::Insert { token } = strategy {
        evaluator.metrics.recovered_count = evaluator.metrics.recovered_count.saturating_add(1);
        return recovery_actions::insert_recovery_reply(
            value,
            token,
            recovered_diagnostic,
            start,
            start_byte,
        );
    }

    if matches!(strategy, RecoveryStrategy::Delete) {
        let Some(next) = evaluator.input.next_cursor(start) else {
            return failure;
        };
        let end_byte = evaluator.input.byte_offset(next);
        evaluator.metrics.recovered_count = evaluator.metrics.recovered_count.saturating_add(1);
        return recovery_actions::delete_recovery_reply(
            value,
            recovered_diagnostic,
            next,
            start_byte,
            end_byte,
        );
    }

    let mut cursor = start;
    let mut scanned = 0usize;
    let mut delimiter_depth = 0usize;
    while cursor <= evaluator.end_cursor() {
        if scanned > evaluator.limits.max_recovery_scan {
            return evaluator.resource("parse.resource.recovery_scan_limit", cursor);
        }
        if let Err(reply) = evaluator.step(cursor, depth + 1) {
            return reply;
        }
        let sync = match strategy {
            RecoveryStrategy::Delimiter { open, close } => {
                let current = evaluator.input.token(cursor).map(|token| {
                    evaluator
                        .input
                        .source()
                        .get(token.lexeme_span().start..token.lexeme_span().end)
                        .unwrap_or_default()
                });
                let text_match = |needle: &str| match &evaluator.input {
                    ExecutionInput::Text(text) => text
                        .get(cursor..)
                        .is_some_and(|tail| tail.starts_with(needle)),
                    ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => {
                        current == Some(needle)
                    }
                };
                if text_match(open) {
                    delimiter_depth = delimiter_depth.saturating_add(1);
                    None
                } else if text_match(close) {
                    if delimiter_depth <= 1 {
                        let end = match &evaluator.input {
                            ExecutionInput::Text(_) => cursor.saturating_add(close.len()),
                            ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => {
                                cursor.saturating_add(1)
                            }
                        };
                        Some((end, Arc::<str>::from(format!("delimiter {close}"))))
                    } else {
                        delimiter_depth -= 1;
                        None
                    }
                } else {
                    None
                }
            }
            RecoveryStrategy::SkipUntil => {
                let until_index = until.index().expect("verified");
                if matches!(evaluator.plan.nodes[until_index], PlanNode::Literal { .. })
                    && matches!(evaluator.input, ExecutionInput::Text(_))
                {
                    if let Err(reply) = evaluator.step(cursor, depth + 1) {
                        return reply;
                    }
                    let PlanNode::Literal { text } = &evaluator.plan.nodes[until_index] else {
                        unreachable!("literal checked above")
                    };
                    let ExecutionInput::Text(input) = &evaluator.input else {
                        unreachable!("text input checked above")
                    };
                    (cursor < evaluator.end_cursor()
                        && input[cursor..evaluator.end_cursor()].starts_with(text))
                    .then_some((cursor + text.len(), literal_recovery_label()))
                } else {
                    let sync = evaluator.eval(until, cursor, depth + 1);
                    (sync.is_success() && sync.offset > cursor).then_some((
                        sync.offset,
                        Arc::<str>::from(evaluator.plan.nodes[until_index].operation_name()),
                    ))
                }
            }
            RecoveryStrategy::Insert { .. } | RecoveryStrategy::Delete => unreachable!(),
        };
        if let Some((sync_offset, until_label)) = sync {
            evaluator.metrics.recovered_count = evaluator.metrics.recovered_count.saturating_add(1);
            let skipped = ByteSpan {
                start: start_byte,
                end: evaluator.input.byte_offset(sync_offset),
            };
            recovered_diagnostic.code = "parse.recovered.skip".into();
            recovered_diagnostic.primary_span = Some(skipped.clone());
            recovered_diagnostic.action = Some(RecoveryAction::Skip {
                span: skipped,
                until: until_label,
            });
            return Reply {
                value: Some(value.clone()),
                offset: sync_offset,
                consumed: sync_offset > start,
                committed: false,
                recovered: true,
                callback_failed: false,
                resource_limited: false,
                diagnostics: vec![recovered_diagnostic],
            };
        }
        if cursor == evaluator.end_cursor() {
            break;
        }
        cursor = evaluator
            .input
            .next_cursor(cursor)
            .unwrap_or(evaluator.end_cursor());
        scanned = scanned.saturating_add(1);
    }
    failure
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

struct RecoveryTrial<'a> {
    nodes: &'a [PlanNode],
    until: NodeId,
    strategy: &'a RecoveryStrategy,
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

fn run_recovery(input: &str, trial: &RecoveryTrial<'_>, legacy: bool) -> serde_json::Value {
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
    let spec = RecoverySpec {
        until: trial.until,
        value: &value,
        context: trial.context,
        strategy: trial.strategy,
    };
    let reply = if legacy {
        before_eval_recover(&mut evaluator, NodeId(0), spec, start, 0)
    } else {
        evaluator.eval_recover(NodeId(0), spec, start, 0)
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
fn all_recovery_strategies_match_original_failure_state_context_scan_budget_and_trace() {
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
    let strategies = [
        RecoveryStrategy::Insert { token: ")".into() },
        RecoveryStrategy::Delete,
        RecoveryStrategy::SkipUntil,
        RecoveryStrategy::Delimiter {
            open: "(".into(),
            close: ")".into(),
        },
        RecoveryStrategy::Delimiter {
            open: "".into(),
            close: "".into(),
        },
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
                                        for until_node in [
                                            PlanNode::Literal { text: "?".into() },
                                            PlanNode::Item,
                                            PlanNode::Satisfy {
                                                callback: callback.clone(),
                                                expected: "sync predicate".into(),
                                            },
                                            PlanNode::Value {
                                                value: PlanValue::Unit,
                                            },
                                            PlanNode::ByteAny,
                                        ] {
                                            let until = NodeId(child_nodes.len() as u32);
                                            let mut nodes = child_nodes.clone();
                                            nodes.push(until_node);
                                            for strategy in &strategies {
                                                if !matches!(strategy, RecoveryStrategy::SkipUntil)
                                                    && !matches!(
                                                        nodes.last(),
                                                        Some(PlanNode::Literal { .. })
                                                    )
                                                {
                                                    continue;
                                                }
                                                let trial = RecoveryTrial {
                                                    nodes: &nodes,
                                                    until,
                                                    strategy,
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
                                                assert_eq!(run_recovery(input,&trial,false),run_recovery(input,&trial,true),"{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{max_scan}/{max_diagnostics}/{max_context}/{recovered}/{observation}/{rollback}/{strategy:?}/{nodes:?}");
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
}

#[test]
fn recovered_skip_delimiter_and_token_delimiter_reach_real_success_offsets_and_warning() {
    let nodes = [
        PlanNode::Literal { text: "x".into() },
        PlanNode::Literal { text: "?".into() },
    ];
    let context = [Arc::<str>::from("outer")];
    let skip = RecoveryStrategy::SkipUntil;
    let mut trial = RecoveryTrial {
        nodes: &nodes,
        until: NodeId(1),
        strategy: &skip,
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
    let current = run_recovery("a?", &trial, false);
    assert_eq!(current, run_recovery("a?", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 2);
    assert_eq!(current[8]["recovered_count"], 1);
    assert_eq!(current[7][0]["severity"], "warning");
    let delimiter = RecoveryStrategy::Delimiter {
        open: "(".into(),
        close: ")".into(),
    };
    trial.strategy = &delimiter;
    let current = run_recovery("((雪))", &trial, false);
    assert_eq!(current, run_recovery("((雪))", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 7);
    let token_nodes = [
        PlanNode::TokenLexeme { text: "x".into() },
        PlanNode::Literal { text: "?".into() },
    ];
    trial.nodes = &token_nodes;
    trial.mode = 2;
    let current = run_recovery("(雪)", &trial, false);
    assert_eq!(current, run_recovery("(雪)", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 3);
    assert_eq!(current[7][0]["primary_span"]["end"], 5);
    let byte_nodes = [PlanNode::ByteLiteral { byte: b'x' }, PlanNode::ByteAny];
    trial.nodes = &byte_nodes;
    trial.mode = 1;
    trial.strategy = &skip;
    let current = run_recovery("a?", &trial, false);
    assert_eq!(current, run_recovery("a?", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 1);
    assert_eq!(current[7][0]["primary_span"]["end"], 1);
}
