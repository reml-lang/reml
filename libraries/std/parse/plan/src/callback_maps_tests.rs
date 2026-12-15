use crate::*;

fn before_eval_map<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    callback: &CallbackRef,
    start: usize,
    depth: usize,
) -> Reply {
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if let Some(value) = reply.value.take() {
        evaluator.metrics.callback_count = evaluator.metrics.callback_count.saturating_add(1);
        match evaluator.host.invoke(callback, value) {
            Ok(value) => {
                let expected = match callback {
                    CallbackRef::Named { output, .. }
                    | CallbackRef::OpaqueClosure { output, .. } => *output,
                };
                if expected != ValueKind::Any && expected != value.kind() {
                    reply.callback_failed = true;
                    reply.diagnostics.push(PlanDiagnostic {
                        code: "parse.plan.callback_output_type_mismatch".into(),
                        message: None,
                        severity: DiagnosticSeverity::Error,
                        cause: DiagnosticCause::Callback,
                        unexpected: None,
                        expected: SmallVec::new(),
                        context: SmallVec::new(),
                        secondary_spans: Vec::new(),
                        primary_span: Some(ByteSpan {
                            start: evaluator.input.byte_offset(start),
                            end: evaluator.input.byte_offset(reply.offset),
                        }),
                        action: None,
                        stage: Some("callback".into()),
                        notes: Vec::new(),
                        extensions: BTreeMap::new(),
                        fix: None,
                    });
                } else {
                    reply.value = Some(value);
                }
            }
            Err(error) => {
                reply.callback_failed = true;
                reply.diagnostics.push(PlanDiagnostic {
                    code: Cow::Owned(error.code),
                    message: Some(error.message.clone()),
                    severity: DiagnosticSeverity::Error,
                    cause: DiagnosticCause::Callback,
                    unexpected: None,
                    expected: SmallVec::new(),
                    context: SmallVec::new(),
                    secondary_spans: Vec::new(),
                    primary_span: Some(ByteSpan {
                        start: evaluator.input.byte_offset(start),
                        end: evaluator.input.byte_offset(reply.offset),
                    }),
                    action: None,
                    stage: Some("callback".into()),
                    notes: Vec::new(),
                    extensions: BTreeMap::new(),
                    fix: None,
                });
            }
        }
    }
    reply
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

struct MapTrial<'a> {
    nodes: &'a [PlanNode],
    callback: &'a CallbackRef,
    callbacks: u64,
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

fn run_map(input: &str, trial: &MapTrial<'_>, legacy: bool) -> serde_json::Value {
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
        max_diagnostics: 3,
        max_recovery_scan: 20,
        max_context_depth: 4,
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
            callback_count: trial.callbacks,
            repeat_item_count: trial.repeated,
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
    let reply = if legacy {
        before_eval_map(&mut evaluator, &NodeId(0), trial.callback, start, 0)
    } else {
        evaluator.eval_map(NodeId(0), trial.callback, start, 0)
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
fn map_callback_result_types_owned_values_failures_flags_budgets_and_trace_match_original() {
    let callback = CallbackRef::Named {
        symbol: "fixture.recovery".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let variants = vec![
        vec![PlanNode::Commit],
        vec![
            PlanNode::RecoverDefault {
                child: NodeId(1),
                until: NodeId(2),
                value: PlanValue::Text("fallback".into()),
                context: vec!["mapped recovery".into()],
                strategy: RecoveryStrategy::Delete,
            },
            PlanNode::Literal { text: "x".into() },
            PlanNode::Eof,
        ],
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
    for input in ["", "a", "a?", "(a)", "((雪))?", "a\n"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..4 {
                    for expected in [
                        ValueKind::Any,
                        ValueKind::Bool,
                        ValueKind::Int,
                        ValueKind::Char,
                        ValueKind::Text,
                        ValueKind::List,
                    ] {
                        for callback in [
                            CallbackRef::Named {
                                symbol: "fixture.map".into(),
                                input: ValueKind::Any,
                                output: expected,
                            },
                            CallbackRef::OpaqueClosure {
                                identity: "fixture.map".into(),
                                capability: "test.map".into(),
                                input: ValueKind::Any,
                                output: expected,
                            },
                        ] {
                            for callbacks in [7, u64::MAX] {
                                for (max_steps, max_depth) in [(200, 100), (0, 100), (200, 0)] {
                                    for observation in [false, true] {
                                        for rollback in [false, true] {
                                            for nodes in &variants {
                                                let trial = MapTrial {
                                                    nodes,
                                                    callback: &callback,
                                                    callbacks,
                                                    start,
                                                    mode,
                                                    outcome,
                                                    max_steps,
                                                    max_depth,
                                                    max_items: 4,
                                                    repeated: 0,
                                                    observation,
                                                    rollback,
                                                };
                                                assert_eq!(run_map(input,&trial,false),run_map(input,&trial,true),"{input:?}/{start}/{mode}/{outcome}/{callback:?}/{callbacks}/{max_steps}/{max_depth}/{observation}/{rollback}/{nodes:?}");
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
fn map_real_callback_success_type_failure_and_host_error_spans_are_reached() {
    let nodes = [PlanNode::Item];
    let callback = CallbackRef::Named {
        symbol: "fixture.map".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let mut trial = MapTrial {
        nodes: &nodes,
        callback: &callback,
        callbacks: 7,
        start: 0,
        mode: 0,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
        max_items: 4,
        repeated: 0,
        observation: true,
        rollback: false,
    };
    let current = run_map("雪", &trial, false);
    assert_eq!(current, run_map("雪", &trial, true));
    assert_eq!(
        current[0],
        serde_json::to_value(PlanValue::Bool(true)).unwrap()
    );
    assert_eq!(current[1], 3);
    assert_eq!(current[8]["callback_count"], 8);
    assert_eq!(current[9].as_array().unwrap().len(), 1);
    trial.outcome = 2;
    let current = run_map("雪", &trial, false);
    assert_eq!(current, run_map("雪", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[5], true);
    assert_eq!(
        current[7][0]["code"],
        "parse.plan.callback_output_type_mismatch"
    );
    assert_eq!(current[7][0]["primary_span"]["end"], 3);
    trial.outcome = 3;
    let current = run_map("雪", &trial, false);
    assert_eq!(current, run_map("雪", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[5], true);
    assert_eq!(current[7][0]["code"], "fixture.scan");
    assert_eq!(current[7][0]["primary_span"]["end"], 3);
    let committed_nodes = [PlanNode::Commit];
    trial.nodes = &committed_nodes;
    trial.outcome = 0;
    let current = run_map("雪", &trial, false);
    assert_eq!(current, run_map("雪", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[3], true);
    let recovered_nodes = [
        PlanNode::RecoverDefault {
            child: NodeId(1),
            until: NodeId(2),
            value: PlanValue::Text("fallback".into()),
            context: vec!["mapped recovery".into()],
            strategy: RecoveryStrategy::Delete,
        },
        PlanNode::Literal { text: "x".into() },
        PlanNode::Eof,
    ];
    trial.nodes = &recovered_nodes;
    trial.outcome = 3;
    let current = run_map("雪", &trial, false);
    assert_eq!(current, run_map("雪", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[4], true);
    assert_eq!(current[5], true);
    assert_eq!(current[7].as_array().unwrap().len(), 2);
    assert_eq!(current[7][0]["code"], "parse.recovered.delete");
    assert_eq!(current[7][1]["code"], "fixture.scan");
}
