use crate::*;

fn before_eval_label<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    node: NodeId,
    child: &NodeId,
    expected: &str,
    start: usize,
    depth: usize,
) -> Reply {
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if !reply.is_success() && !reply.resource_limited && !reply.callback_failed {
        let mut diagnostic = evaluator.diagnostic(Cow::Owned(expected.to_owned()), reply.offset);
        if let Some(mapping) = evaluator
            .plan
            .source_map
            .iter()
            .find(|entry| entry.node == node)
        {
            diagnostic.secondary_spans.push(SecondarySpan {
                source_id: Some(mapping.source_id.clone()),
                span: ByteSpan {
                    start: mapping.start,
                    end: mapping.end,
                },
                label: "grammar label declared here".into(),
            });
        }
        reply.diagnostics = vec![diagnostic];
    }
    reply
}

fn before_eval_context<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    name: &str,
    start: usize,
    depth: usize,
) -> Reply {
    let started = evaluator.observation_active.then(Instant::now);
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if let Some(started) = started {
        observe_rule_timing(name, started.elapsed().as_nanos());
    }
    if !reply.is_success() && !reply.resource_limited && !reply.callback_failed {
        for diagnostic in &mut reply.diagnostics {
            diagnostic.context.insert(0, name.to_owned().into());
            diagnostic
                .context
                .truncate(evaluator.limits.max_context_depth);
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
        self.calls.push((callback.clone(), value.clone()));
        match self.outcome {
            0 => Ok(PlanValue::Bool(true)),
            1 => Ok(PlanValue::Bool(false)),
            2 => Ok(PlanValue::Int(42)),
            _ => Err(CallbackError {
                code: "fixture.scan".into(),
                message: "走査を拒否".into(),
            }),
        }
    }
}

struct DiagnosticTrial<'a> {
    nodes: &'a [PlanNode],
    child: NodeId,
    expected: &'a str,
    operation: u8,
    callbacks: u64,
    start: usize,
    mode: u8,
    outcome: u8,
    max_steps: u64,
    max_depth: usize,
    max_items: usize,
    repeated: u64,
    observation: bool,
    timing: bool,
    max_context: usize,
    mapping: bool,
    rollback: bool,
}

fn run_diagnostic(input: &str, trial: &DiagnosticTrial<'_>, legacy: bool) -> serde_json::Value {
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
        source_map: if trial.mapping {
            vec![
                NodeSource {
                    node: NodeId(99),
                    source_id: "unrelated".into(),
                    start: 1,
                    end: 2,
                },
                NodeSource {
                    node: NodeId(0),
                    source_id: "first".into(),
                    start: 10,
                    end: 20,
                },
                NodeSource {
                    node: NodeId(0),
                    source_id: "duplicate".into(),
                    start: 30,
                    end: 40,
                },
            ]
        } else {
            vec![]
        },
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits {
        max_repeat_items: trial.max_items,
        max_diagnostics: 3,
        max_recovery_scan: 20,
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
                    rule_timing: trial.timing,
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
    let reply = match (legacy, trial.operation) {
        (true, 0) => before_eval_label(
            &mut evaluator,
            NodeId(0),
            &trial.child,
            trial.expected,
            start,
            0,
        ),
        (false, 0) => evaluator.eval_label(NodeId(0), trial.child, trial.expected, start, 0),
        (true, _) => before_eval_context(&mut evaluator, &trial.child, trial.expected, start, 0),
        (false, _) => evaluator.eval_context(trial.child, trial.expected, start, 0),
    };
    let observation = ACTIVE_OBSERVATION.with(|cell| {
        let current = cell.replace(previous);
        current.map(|current| {
            (
                current.trace,
                current.dropped_trace_events,
                current
                    .rule_timings
                    .into_iter()
                    .map(|(name, timing)| (name, timing.calls))
                    .collect::<BTreeMap<_, _>>(),
            )
        })
    });
    let shared = trial.nodes.iter().find_map(|node| match node {
        PlanNode::Value {
            value: PlanValue::Text(value),
        } => Some(value),
        _ => None,
    });
    let text_sharing = shared.map(|shared| match &reply.value {
        Some(PlanValue::Tuple(values)) => values
            .iter()
            .filter_map(|value| match value {
                PlanValue::Text(value) => Some(Arc::ptr_eq(shared, value)),
                _ => None,
            })
            .collect::<Vec<_>>(),
        Some(PlanValue::Text(value)) => vec![Arc::ptr_eq(shared, value)],
        _ => vec![],
    });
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

fn append_child(nodes: &mut Vec<PlanNode>, family: u8, shared: &Arc<str>) -> NodeId {
    let id = NodeId(nodes.len() as u32);
    let callback = CallbackRef::Named {
        symbol: "fixture.sequence".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    match family {
        0 => nodes.push(PlanNode::Item),
        1 => nodes.push(PlanNode::Value {
            value: PlanValue::Text(shared.clone()),
        }),
        2 => nodes.push(PlanNode::Literal { text: "a".into() }),
        3 => nodes.push(PlanNode::TokenLexeme { text: "a".into() }),
        4 => nodes.push(PlanNode::ByteLiteral { byte: b'a' }),
        5 => nodes.push(PlanNode::Satisfy {
            callback,
            expected: "predicate".into(),
        }),
        6 => {
            nodes.push(PlanNode::Cut {
                child: NodeId(id.0 + 1),
            });
            nodes.push(PlanNode::Literal { text: "x".into() });
        }
        7 => {
            nodes.push(PlanNode::RecoverDefault {
                child: NodeId(id.0 + 1),
                until: NodeId(id.0 + 2),
                value: PlanValue::Text(shared.clone()),
                context: vec!["sequence recovery".into()],
                strategy: RecoveryStrategy::Delete,
            });
            nodes.push(PlanNode::Literal { text: "x".into() });
            nodes.push(PlanNode::Eof);
        }
        8 => nodes.push(PlanNode::Commit),
        9 => nodes.push(PlanNode::LayoutToken {
            profile: LayoutProfile {
                indent_token: "IN".into(),
                dedent_token: "OUT".into(),
                newline_token: "NL".into(),
                offside: true,
                allow_mixed_tabs: false,
            },
            token: "IN".into(),
        }),
        _ => {
            nodes.push(PlanNode::Then {
                left: NodeId(id.0 + 1),
                right: NodeId(id.0 + 2),
            });
            nodes.push(PlanNode::LayoutToken {
                profile: LayoutProfile {
                    indent_token: "IN".into(),
                    dedent_token: "OUT".into(),
                    newline_token: "NL".into(),
                    offside: true,
                    allow_mixed_tabs: false,
                },
                token: "IN".into(),
            });
            nodes.push(PlanNode::Cut {
                child: NodeId(id.0 + 3),
            });
            nodes.push(PlanNode::Literal { text: "x".into() });
        }
    }
    id
}

#[test]
fn labels_contexts_source_mapping_flags_limits_and_timing_calls_match_original() {
    let shared: Arc<str> = "共有".into();
    for family in 0..11 {
        let mut nodes = Vec::new();
        let child = append_child(&mut nodes, family, &shared);
        for input in ["", "a", "a?", "雪a", "(a)", "\n  a"] {
            for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                for mode in 0..3 {
                    for outcome in 0..4 {
                        for (
                            max_steps,
                            max_depth,
                            max_context,
                            mapping,
                            observation,
                            timing,
                            rollback,
                        ) in [
                            (200, 100, 0, false, false, false, false),
                            (200, 100, 1, true, true, true, true),
                            (200, 100, 4, false, true, false, false),
                            (0, 100, 4, true, true, true, true),
                            (1, 100, 1, false, false, false, true),
                            (200, 0, 0, true, true, true, false),
                        ] {
                            for operation in 0..2 {
                                let trial = DiagnosticTrial {
                                    nodes: &nodes,
                                    child,
                                    expected: "label-context",
                                    operation,
                                    callbacks: 7,
                                    start,
                                    mode,
                                    outcome,
                                    max_steps,
                                    max_depth,
                                    max_items: 4,
                                    repeated: 0,
                                    observation,
                                    timing,
                                    max_context,
                                    mapping,
                                    rollback,
                                };
                                assert_eq!(run_diagnostic(input,&trial,false),run_diagnostic(input,&trial,true),"{family}/{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{max_context}/{mapping}/{observation}/{timing}/{rollback}/{operation}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn labels_replace_diagnostics_first_source_mapping_and_context_prefix_with_timing_are_reached() {
    let nodes = [
        PlanNode::Then {
            left: NodeId(1),
            right: NodeId(4),
        },
        PlanNode::RecoverDefault {
            child: NodeId(2),
            until: NodeId(3),
            value: PlanValue::Unit,
            context: vec!["recovery".into()],
            strategy: RecoveryStrategy::Delete,
        },
        PlanNode::Literal { text: "x".into() },
        PlanNode::Eof,
        PlanNode::Context {
            child: NodeId(5),
            name: "inner".into(),
        },
        PlanNode::Literal { text: "x".into() },
    ];
    let mut trial = DiagnosticTrial {
        nodes: &nodes,
        child: NodeId(0),
        expected: "label-context",
        operation: 0,
        callbacks: 7,
        start: 0,
        mode: 0,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
        max_items: 4,
        repeated: 0,
        observation: true,
        timing: true,
        max_context: 4,
        mapping: true,
        rollback: false,
    };
    let current = run_diagnostic("雪a", &trial, false);
    assert_eq!(current, run_diagnostic("雪a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[4], true);
    assert_eq!(current[1], 3);
    assert_eq!(current[7].as_array().unwrap().len(), 1);
    assert_eq!(current[7][0]["expected"][0], "label-context");
    assert_eq!(current[7][0]["primary_span"]["start"], 3);
    assert_eq!(current[7][0]["secondary_spans"][0]["source_id"], "first");
    assert_eq!(current[7][0]["secondary_spans"][0]["span"]["end"], 20);
    trial.operation = 1;
    let current = run_diagnostic("雪a", &trial, false);
    assert_eq!(current, run_diagnostic("雪a", &trial, true));
    assert_eq!(current[7].as_array().unwrap().len(), 2);
    assert_eq!(current[7][0]["context"][0], "label-context");
    assert_eq!(current[7][0]["context"][1], "recovery");
    assert_eq!(current[7][1]["context"][0], "label-context");
    assert_eq!(current[7][1]["context"][1], "inner");
    assert_eq!(current[12][2]["label-context"], 1);
    assert_eq!(current[12][2]["inner"], 1);
    for max_context in [0, 1] {
        trial.max_context = max_context;
        let current = run_diagnostic("雪a", &trial, false);
        assert_eq!(current, run_diagnostic("雪a", &trial, true));
        for diagnostic in current[7].as_array().unwrap() {
            assert_eq!(
                serde_json::from_value::<PlanDiagnostic>(diagnostic.clone())
                    .unwrap()
                    .context
                    .len(),
                max_context
            );
        }
        assert_eq!(current[12][2]["label-context"], 1);
    }
    let predicate = [PlanNode::Satisfy {
        callback: CallbackRef::Named {
            symbol: "fixture".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        expected: "predicate".into(),
    }];
    trial.nodes = &predicate;
    trial.child = NodeId(0);
    trial.outcome = 3;
    trial.max_context = 4;
    for operation in 0..2 {
        trial.operation = operation;
        let current = run_diagnostic("雪", &trial, false);
        assert_eq!(current, run_diagnostic("雪", &trial, true));
        assert_eq!(current[5], true);
        assert_eq!(current[7][0]["code"], "fixture.scan");
        assert_eq!(current[7][0]["context"].as_array().unwrap().len(), 1);
        assert!(
            serde_json::from_value::<PlanDiagnostic>(current[7][0].clone())
                .unwrap()
                .secondary_spans
                .is_empty()
        );
        if operation == 1 {
            assert_eq!(current[12][2]["label-context"], 1);
        }
    }
    trial.max_steps = 0;
    trial.outcome = 0;
    let current = run_diagnostic("雪", &trial, false);
    assert_eq!(current, run_diagnostic("雪", &trial, true));
    assert_eq!(current[6], true);
    assert_eq!(current[12][2]["label-context"], 1);
}
