use crate::*;

fn before_eval_leaf<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    node: NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    if let Err(reply) = evaluator.step(start, depth) {
        return reply;
    }
    let Some(index) = node.index() else {
        return evaluator.resource("parse.plan.node_out_of_bounds", start);
    };
    if evaluator.observation_active {
        observe_trace(
            node,
            evaluator.plan.nodes[index].operation_name(),
            start,
            depth,
        );
    }

    match &evaluator.plan.nodes[index] {
        PlanNode::Value { value } => Reply::success(value.clone(), start, start),
        PlanNode::Fail { diagnostic } => Reply::failure(diagnostic.as_ref().clone(), start, start),
        PlanNode::Constant { index } => Reply::success(
            evaluator.plan.constants[*index as usize].clone(),
            start,
            start,
        ),
        PlanNode::Eof => {
            if start == evaluator.end_cursor() {
                Reply::success(PlanValue::Unit, start, start)
            } else {
                Reply::failure(evaluator.diagnostic("eof", start), start, start)
            }
        }
        PlanNode::Unknown => evaluator.resource("parse.plan.unknown_operation", start),

        _ => unreachable!("leaf fixture"),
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

struct LeafTrial<'a> {
    nodes: &'a [PlanNode],
    constants: &'a [PlanValue],
    cursor_limit: Option<usize>,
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

fn run_leaf(input: &str, trial: &LeafTrial<'_>, legacy: bool) -> serde_json::Value {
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
        constants: trial.constants.to_vec(),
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
        cursor_limit: trial.cursor_limit,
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
        before_eval_leaf(&mut evaluator, NodeId(0), start, 0)
    } else {
        evaluator.eval_inner(NodeId(0), start, 0)
    };
    let observation = ACTIVE_OBSERVATION.with(|cell| {
        let current = cell.replace(previous);
        current.map(|current| (current.trace, current.dropped_trace_events))
    });
    let shared = trial.constants.iter().find_map(|value| match value {
        PlanValue::Text(value) => Some(value),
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

fn values() -> Vec<PlanValue> {
    let shared: Arc<str> = "共有".into();
    vec![
        PlanValue::Unit,
        PlanValue::Bool(true),
        PlanValue::Int(i64::MIN),
        PlanValue::Text(shared.clone()),
        PlanValue::Tuple(vec![
            PlanValue::Text(shared.clone()),
            PlanValue::Text(shared.clone()),
        ]),
        PlanValue::List(vec![PlanValue::Text(shared.clone())]),
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Text(shared.clone())],
        },
        PlanValue::Record(BTreeMap::from([("text".into(), PlanValue::Text(shared))])),
    ]
}
fn failure_diagnostic() -> PlanDiagnostic {
    let mut diagnostic = PlanDiagnostic::expected("明示失敗", 17);
    diagnostic.code = "fixture.fail".into();
    diagnostic.message = Some("診断を保持".into());
    diagnostic.context.push("文脈".into());
    diagnostic.secondary_spans.push(SecondarySpan {
        source_id: Some("grammar".into()),
        span: ByteSpan { start: 2, end: 4 },
        label: "decl".into(),
    });
    diagnostic.notes.push("note".into());
    diagnostic
        .extensions
        .insert("fixture".into(), serde_json::json!({"key":42}));
    diagnostic.action = Some(RecoveryAction::Insert {
        token: "雪".into()
    });
    diagnostic
}
#[test]
fn retained_value_fail_constant_unknown_and_eof_cursor_windows_match_original() {
    let constants = values();
    let mut variants = constants
        .iter()
        .cloned()
        .map(|value| PlanNode::Value { value })
        .collect::<Vec<_>>();
    variants.extend((0..constants.len()).map(|index| PlanNode::Constant {
        index: index as u32,
    }));
    variants.push(PlanNode::Fail {
        diagnostic: Box::new(failure_diagnostic()),
    });
    variants.push(PlanNode::Eof);
    variants.push(PlanNode::Unknown);
    for node in variants {
        for input in ["", "a", "a?", "雪a", "(a)"] {
            for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                for mode in 0..3 {
                    for cursor_limit in [None, Some(0), Some(1), Some(usize::MAX)] {
                        for (max_steps, max_depth, observation, rollback) in [
                            (200, 100, false, false),
                            (0, 100, false, true),
                            (1, 100, true, true),
                            (200, 0, true, false),
                        ] {
                            let trial = LeafTrial {
                                nodes: std::slice::from_ref(&node),
                                constants: &constants,
                                cursor_limit,
                                callbacks: 7,
                                start,
                                mode,
                                outcome: 0,
                                max_steps,
                                max_depth,
                                max_items: 4,
                                repeated: 0,
                                observation,
                                rollback,
                            };
                            assert_eq!(run_leaf(input,&trial,false),run_leaf(input,&trial,true),"{node:?}/{input:?}/{start}/{mode}/{cursor_limit:?}/{max_steps}/{max_depth}/{observation}/{rollback}");
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn real_leaf_owned_payloads_rich_diagnostic_window_eof_and_private_bounds_are_reached() {
    let constants = values();
    let nodes = [PlanNode::Value {
        value: constants[4].clone(),
    }];
    let mut trial = LeafTrial {
        nodes: &nodes,
        constants: &constants,
        cursor_limit: None,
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
    let current = run_leaf("雪", &trial, false);
    assert_eq!(current, run_leaf("雪", &trial, true));
    assert_eq!(current[13], serde_json::json!([true, true]));
    assert_eq!(current[8]["steps"], 1);
    assert_eq!(current[9].as_array().unwrap().len(), 0);
    let constant = [PlanNode::Constant { index: 3 }];
    trial.nodes = &constant;
    let current = run_leaf("雪", &trial, false);
    assert_eq!(current, run_leaf("雪", &trial, true));
    assert_eq!(current[13], serde_json::json!([true]));
    let failed = [PlanNode::Fail {
        diagnostic: Box::new(failure_diagnostic()),
    }];
    trial.nodes = &failed;
    let current = run_leaf("雪", &trial, false);
    assert_eq!(current, run_leaf("雪", &trial, true));
    assert_eq!(
        serde_json::from_value::<PlanDiagnostic>(current[7][0].clone()).unwrap(),
        failure_diagnostic()
    );
    assert_eq!(current[1], 0);
    assert_eq!(current[6], false);
    let eof = [PlanNode::Eof];
    trial.nodes = &eof;
    trial.cursor_limit = Some(0);
    let current = run_leaf("雪", &trial, false);
    assert_eq!(current, run_leaf("雪", &trial, true));
    assert!(!current[0].is_null());
    trial.cursor_limit = None;
    let current = run_leaf("雪", &trial, false);
    assert_eq!(current, run_leaf("雪", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[7][0]["expected"][0], "eof");
    let unknown = [PlanNode::Unknown];
    trial.nodes = &unknown;
    let current = run_leaf("雪", &trial, false);
    assert_eq!(current, run_leaf("雪", &trial, true));
    assert_eq!(current[6], true);
    assert_eq!(current[7][0]["code"], "parse.plan.unknown_operation");
    trial.observation = false;
    let out_of_bounds = [PlanNode::Constant { index: u32::MAX }];
    trial.nodes = &out_of_bounds;
    let mut panics = Vec::new();
    for legacy in [false, true] {
        let result = std::panic::catch_unwind(|| run_leaf("雪", &trial, legacy));
        let payload = result.expect_err("private nonvalidated constant indexは旧同様panic");
        panics.push(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap(),
        );
    }
    assert_eq!(panics[0], panics[1]);
    assert!(panics[0].contains("index out of bounds"));
}
