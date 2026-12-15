use crate::*;

fn before_eval_attempt<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if !reply.is_success() && !reply.committed {
        reply.consumed = false;
        evaluator.metrics.backtrack_count = evaluator.metrics.backtrack_count.saturating_add(1);
    }
    reply
}

fn before_eval_optional<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if let Some(value) = reply.value.take() {
        reply.value = Some(PlanValue::Variant {
            tag: "Some".into(),
            values: vec![value],
        });
        reply
    } else if !reply.consumed
        && !reply.committed
        && !reply.resource_limited
        && !reply.callback_failed
    {
        Reply::success(
            PlanValue::Variant {
                tag: "None".into(),
                values: Vec::new(),
            },
            start,
            start,
        )
    } else {
        reply
    }
}

fn before_eval_lookahead<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let layout = evaluator.layout.clone();
    let mut reply = evaluator.eval(*child, start, depth + 1);
    evaluator.layout = layout;
    reply.consumed = false;
    if reply.is_success() {
        reply.offset = start;
        reply.committed = false;
    }
    reply
}

fn before_eval_not_followed_by<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    expected: &str,
    start: usize,
    depth: usize,
) -> Reply {
    let layout = evaluator.layout.clone();
    let reply = evaluator.eval(*child, start, depth + 1);
    evaluator.layout = layout;
    if reply.is_success() {
        Reply::failure(
            evaluator.diagnostic(Cow::Owned(expected.to_owned()), start),
            start,
            start,
        )
    } else if reply.consumed || reply.committed || reply.resource_limited || reply.callback_failed {
        reply
    } else {
        Reply::success(PlanValue::Unit, start, start)
    }
}

fn before_eval_commit<H: CallbackHost>(
    _evaluator: &mut Evaluator<'_, H>,
    start: usize,
    _depth: usize,
) -> Reply {
    let mut reply = Reply::success(PlanValue::Unit, start, start);
    reply.committed = true;
    reply
}

fn before_eval_cut<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if !reply.is_success() {
        reply.committed = true;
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

struct ControlTrial<'a> {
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
    rollback: bool,
}

fn run_control(input: &str, trial: &ControlTrial<'_>, legacy: bool) -> serde_json::Value {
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
        match trial.operation {
            0 => before_eval_attempt(&mut evaluator, &trial.child, start, 0),
            1 => before_eval_optional(&mut evaluator, &trial.child, start, 0),
            2 => before_eval_lookahead(&mut evaluator, &trial.child, start, 0),
            3 => {
                before_eval_not_followed_by(&mut evaluator, &trial.child, trial.expected, start, 0)
            }
            4 => before_eval_commit(&mut evaluator, start, 0),
            _ => before_eval_cut(&mut evaluator, &trial.child, start, 0),
        }
    } else {
        match trial.operation {
            0 => evaluator.eval_attempt(trial.child, start, 0),
            1 => evaluator.eval_optional(trial.child, start, 0),
            2 => evaluator.eval_lookahead(trial.child, start, 0),
            3 => evaluator.eval_not_followed_by(trial.child, trial.expected, start, 0),
            4 => super::committed(start),
            _ => evaluator.eval_cut(trial.child, start, 0),
        }
    };
    let observation = ACTIVE_OBSERVATION.with(|cell| {
        let current = cell.replace(previous);
        current.map(|current| (current.trace, current.dropped_trace_events))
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
fn backtracking_cursor_flags_layout_rollback_budgets_and_trace_match_original() {
    let shared: Arc<str> = "共有".into();
    for family in 0..11 {
        let mut nodes = Vec::new();
        let child = append_child(&mut nodes, family, &shared);
        for input in ["", "a", "a?", "雪a", "(a)", "\n  a"] {
            for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                for mode in 0..3 {
                    for outcome in 0..4 {
                        for (max_steps, max_depth, observation, rollback) in [
                            (200, 100, false, false),
                            (0, 100, false, true),
                            (1, 100, true, true),
                            (200, 0, true, false),
                        ] {
                            for operation in 0..6 {
                                let trial = ControlTrial {
                                    nodes: &nodes,
                                    child,
                                    expected: "禁止",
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
                                    rollback,
                                };
                                assert_eq!(run_control(input,&trial,false),run_control(input,&trial,true),"{family}/{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{observation}/{rollback}/{operation}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn backtracking_real_success_failure_commit_recovery_and_layout_restore_are_reached() {
    let shared: Arc<str> = "共有".into();
    let mut nodes = Vec::new();
    let child = append_child(&mut nodes, 0, &shared);
    let mut trial = ControlTrial {
        nodes: &nodes,
        child,
        expected: "禁止",
        operation: 2,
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
    let current = run_control("雪", &trial, false);
    assert_eq!(current, run_control("雪", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 0);
    assert_eq!(current[2], false);
    trial.operation = 3;
    let current = run_control("雪", &trial, false);
    assert_eq!(current, run_control("雪", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[7][0]["expected"][0], "禁止");
    trial.operation = 1;
    let current = run_control("", &trial, false);
    assert_eq!(current, run_control("", &trial, true));
    assert_eq!(
        current[0],
        serde_json::to_value(PlanValue::Variant {
            tag: "None".into(),
            values: vec![]
        })
        .unwrap()
    );
    assert_eq!(current[7].as_array().unwrap().len(), 0);
    let mut recovered = Vec::new();
    trial.child = append_child(&mut recovered, 7, &shared);
    trial.nodes = &recovered;
    let current = run_control("雪", &trial, false);
    assert_eq!(current, run_control("雪", &trial, true));
    assert_eq!(current[4], true);
    assert_eq!(current[7][0]["code"], "parse.recovered.delete");
    assert_eq!(
        current[0],
        serde_json::to_value(PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Text(shared.clone())]
        })
        .unwrap()
    );
    let mut committed_failure = Vec::new();
    trial.child = append_child(&mut committed_failure, 6, &shared);
    trial.nodes = &committed_failure;
    trial.operation = 0;
    let current = run_control("雪", &trial, false);
    assert_eq!(current, run_control("雪", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[3], true);
    assert_eq!(current[8]["backtrack_count"], 0);
    let consumed_failure = [
        PlanNode::Then {
            left: NodeId(1),
            right: NodeId(2),
        },
        PlanNode::Item,
        PlanNode::Literal { text: "x".into() },
    ];
    trial.nodes = &consumed_failure;
    trial.child = NodeId(0);
    let current = run_control("雪a", &trial, false);
    assert_eq!(current, run_control("雪a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[1], 3);
    assert_eq!(current[2], false);
    assert_eq!(current[8]["backtrack_count"], 1);
    trial.operation = 2;
    let current = run_control("雪a", &trial, false);
    assert_eq!(current, run_control("雪a", &trial, true));
    assert_eq!(current[1], 3);
    assert_eq!(current[2], false);
    let mut layout_nodes = Vec::new();
    trial.child = append_child(&mut layout_nodes, 9, &shared);
    trial.nodes = &layout_nodes;
    for operation in [2, 3] {
        trial.operation = operation;
        let current = run_control("  a", &trial, false);
        assert_eq!(current, run_control("  a", &trial, true));
        assert_eq!(current[10], format!("{:?}", LayoutRuntimeState::default()));
        if operation == 2 {
            assert!(!current[0].is_null());
            assert_eq!(current[1], 0);
        } else {
            assert!(current[0].is_null());
        }
    }
    trial.operation = 5;
    trial.nodes = &nodes;
    trial.child = child;
    let current = run_control("", &trial, false);
    assert_eq!(current, run_control("", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[3], true);
    trial.operation = 4;
    let current = run_control("", &trial, false);
    assert_eq!(current, run_control("", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[3], true);
    assert_eq!(current[8]["steps"], 0);
}
