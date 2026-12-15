use crate::*;

fn before_eval_then<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    left: &NodeId,
    right: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut left = evaluator.eval(*left, start, depth + 1);
    let Some(left_value) = left.value.take() else {
        return left;
    };
    let mut right = evaluator.eval(*right, left.offset, depth + 1);
    if let Some(right_value) = right.value.take() {
        right.value = Some(PlanValue::Tuple(vec![left_value, right_value]));
    }
    right.inherit_prefix(left);
    right
}

fn before_eval_skip_left<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    left: &NodeId,
    right: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let left = evaluator.eval(*left, start, depth + 1);
    if !left.is_success() {
        return left;
    }
    let mut right = evaluator.eval(*right, left.offset, depth + 1);
    right.inherit_prefix(left);
    right
}

fn before_eval_skip_right<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    left: &NodeId,
    right: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut left = evaluator.eval(*left, start, depth + 1);
    let Some(value) = left.value.take() else {
        return left;
    };
    let mut right = evaluator.eval(*right, left.offset, depth + 1);
    if right.is_success() {
        right.value = Some(value);
    }
    right.inherit_prefix(left);
    right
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

struct SequenceTrial<'a> {
    nodes: &'a [PlanNode],
    left: NodeId,
    right: NodeId,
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

fn run_sequence(input: &str, trial: &SequenceTrial<'_>, legacy: bool) -> serde_json::Value {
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
            0 => before_eval_then(&mut evaluator, &trial.left, &trial.right, start, 0),
            1 => before_eval_skip_left(&mut evaluator, &trial.left, &trial.right, start, 0),
            _ => before_eval_skip_right(&mut evaluator, &trial.left, &trial.right, start, 0),
        }
    } else {
        match trial.operation {
            0 => evaluator.eval_then(trial.left, trial.right, start, 0),
            1 => evaluator.eval_skip_left(trial.left, trial.right, start, 0),
            _ => evaluator.eval_skip_right(trial.left, trial.right, start, 0),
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
        _ => nodes.push(PlanNode::Commit),
    }
    id
}

#[test]
fn sequential_values_prefix_flags_early_exit_budgets_and_trace_match_original() {
    let shared: Arc<str> = "共有".into();
    for left_family in 0..9 {
        for right_family in 0..9 {
            let mut nodes = Vec::new();
            let left = append_child(&mut nodes, left_family, &shared);
            let right = append_child(&mut nodes, right_family, &shared);
            for input in ["", "a", "a?", "雪a", "(a)"] {
                for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                    for mode in 0..3 {
                        for outcome in 0..4 {
                            for (max_steps, max_depth, observation, rollback) in [
                                (200, 100, false, false),
                                (0, 100, false, true),
                                (1, 100, true, true),
                                (200, 0, true, false),
                            ] {
                                for operation in 0..3 {
                                    let trial = SequenceTrial {
                                        nodes: &nodes,
                                        left,
                                        right,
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
                                    assert_eq!(run_sequence(input,&trial,false),run_sequence(input,&trial,true),"{left_family}/{right_family}/{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{observation}/{rollback}/{operation}");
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
fn sequential_real_value_projection_callback_order_and_prefix_diagnostics_are_reached() {
    let shared: Arc<str> = "共有".into();
    let mut nodes = Vec::new();
    let left = append_child(&mut nodes, 1, &shared);
    let right = append_child(&mut nodes, 1, &shared);
    let mut trial = SequenceTrial {
        nodes: &nodes,
        left,
        right,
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
        rollback: true,
    };
    for operation in 0..3 {
        trial.operation = operation;
        let current = run_sequence("雪a", &trial, false);
        assert_eq!(current, run_sequence("雪a", &trial, true));
        assert_eq!(current[1], 0);
        assert_eq!(
            current[13],
            if operation == 0 {
                serde_json::json!([true, true])
            } else {
                serde_json::json!([true])
            }
        );
        assert_eq!(
            current[0],
            serde_json::to_value(if operation == 0 {
                PlanValue::Tuple(vec![
                    PlanValue::Text(shared.clone()),
                    PlanValue::Text(shared.clone()),
                ])
            } else {
                PlanValue::Text(shared.clone())
            })
            .unwrap()
        );
    }
    let mut predicate_nodes = Vec::new();
    trial.left = append_child(&mut predicate_nodes, 5, &shared);
    trial.right = append_child(&mut predicate_nodes, 5, &shared);
    trial.nodes = &predicate_nodes;
    trial.operation = 0;
    let current = run_sequence("雪a", &trial, false);
    assert_eq!(current, run_sequence("雪a", &trial, true));
    assert_eq!(current[1], 4);
    assert_eq!(current[9].as_array().unwrap().len(), 2);
    assert_eq!(
        current[9][0][1],
        serde_json::to_value(PlanValue::Char('雪')).unwrap()
    );
    assert_eq!(
        current[9][1][1],
        serde_json::to_value(PlanValue::Char('a')).unwrap()
    );
    trial.outcome = 3;
    let current = run_sequence("雪a", &trial, false);
    assert_eq!(current, run_sequence("雪a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[9].as_array().unwrap().len(), 1);
    let mut recovered_nodes = Vec::new();
    trial.left = append_child(&mut recovered_nodes, 7, &shared);
    trial.right = append_child(&mut recovered_nodes, 5, &shared);
    trial.nodes = &recovered_nodes;
    let current = run_sequence("雪a", &trial, false);
    assert_eq!(current, run_sequence("雪a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[4], true);
    assert_eq!(current[5], true);
    assert_eq!(current[7].as_array().unwrap().len(), 2);
    assert_eq!(current[7][0]["code"], "parse.recovered.delete");
    assert_eq!(current[7][1]["code"], "fixture.scan");
    assert_eq!(current[7][0]["primary_span"]["end"], 3);
    assert_eq!(current[7][1]["primary_span"]["start"], 3);
    trial.outcome = 0;
    trial.max_steps = 1;
    let current = run_sequence("雪a", &trial, false);
    assert_eq!(current, run_sequence("雪a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[6], true);
    assert_eq!(current[9].as_array().unwrap().len(), 0);
}
