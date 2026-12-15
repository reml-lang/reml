use crate::*;

fn before_end_cursor<H: CallbackHost>(evaluator: &Evaluator<'_, H>) -> usize {
    evaluator
        .cursor_limit
        .unwrap_or_else(|| evaluator.input.end_cursor())
        .min(evaluator.input.end_cursor())
}

fn before_step<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    offset: usize,
    depth: usize,
) -> Result<(), Reply> {
    evaluator.metrics.steps = evaluator.metrics.steps.saturating_add(1);
    evaluator.metrics.max_call_depth = evaluator.metrics.max_call_depth.max(depth);
    if evaluator.metrics.steps > evaluator.limits.max_steps {
        return Err(evaluator.resource("parse.resource.step_limit", offset));
    }
    if depth > evaluator.limits.max_call_depth {
        return Err(evaluator.resource("parse.resource.depth_limit", offset));
    }
    Ok(())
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

struct LimitTrial<'a> {
    nodes: &'a [PlanNode],
    constants: &'a [PlanValue],
    operation: u8,
    steps: u64,
    seen_depth: usize,
    depth: usize,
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

fn run_limit(input: &str, trial: &LimitTrial<'_>, legacy: bool) -> serde_json::Value {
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
            steps: trial.steps,
            max_call_depth: trial.seen_depth,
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
    let (result_cursor, reply) = if trial.operation == 0 {
        (
            Some(if legacy {
                before_end_cursor(&evaluator)
            } else {
                evaluator.end_cursor()
            }),
            Reply::success(PlanValue::Unit, start, start),
        )
    } else {
        let result = if legacy {
            before_step(&mut evaluator, start, trial.depth)
        } else {
            evaluator.step(start, trial.depth)
        };
        (
            None,
            result
                .err()
                .unwrap_or_else(|| Reply::success(PlanValue::Unit, start, start)),
        )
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
        text_sharing,
        result_cursor
    ])
}

#[test]
fn cursor_windows_and_step_depth_priority_saturation_match_original() {
    let nodes = [PlanNode::Value {
        value: PlanValue::Unit,
    }];
    let mut trial = LimitTrial {
        nodes: &nodes,
        constants: &[],
        operation: 0,
        steps: 0,
        seen_depth: 0,
        depth: 0,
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
    for input in ["", "a", "雪a"] {
        for mode in 0..3 {
            trial.mode = mode;
            for cursor_limit in [None, Some(0), Some(1), Some(usize::MAX)] {
                trial.cursor_limit = cursor_limit;
                assert_eq!(
                    run_limit(input, &trial, false),
                    run_limit(input, &trial, true)
                );
            }
        }
    }
    trial.operation = 1;
    for steps in [0, 1, u64::MAX] {
        for max_steps in [0, 1, u64::MAX] {
            for depth in [0, 2, usize::MAX] {
                for max_depth in [0, 1, usize::MAX] {
                    for seen_depth in [0, 2, usize::MAX] {
                        for mode in 0..3 {
                            trial.steps = steps;
                            trial.max_steps = max_steps;
                            trial.depth = depth;
                            trial.max_depth = max_depth;
                            trial.seen_depth = seen_depth;
                            trial.mode = mode;
                            trial.start = 1;
                            assert_eq!(
                                run_limit("雪a", &trial, false),
                                run_limit("雪a", &trial, true)
                            );
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn real_window_token_units_budget_priority_and_saturating_metrics_are_reached() {
    let nodes = [PlanNode::Value {
        value: PlanValue::Unit,
    }];
    let mut trial = LimitTrial {
        nodes: &nodes,
        constants: &[],
        operation: 0,
        steps: 0,
        seen_depth: 0,
        depth: 0,
        cursor_limit: None,
        callbacks: 7,
        start: 1,
        mode: 2,
        outcome: 0,
        max_steps: 0,
        max_depth: 0,
        max_items: 4,
        repeated: 0,
        observation: true,
        rollback: true,
    };
    let current = run_limit("雪a", &trial, false);
    assert_eq!(current, run_limit("雪a", &trial, true));
    assert_eq!(current[14], 2);
    trial.cursor_limit = Some(usize::MAX);
    assert_eq!(run_limit("雪a", &trial, false)[14], 2);
    trial.cursor_limit = Some(1);
    assert_eq!(run_limit("雪a", &trial, false)[14], 1);
    trial.operation = 1;
    trial.depth = 2;
    let current = run_limit("雪a", &trial, false);
    assert_eq!(current, run_limit("雪a", &trial, true));
    assert_eq!(current[6], true);
    assert_eq!(current[7][0]["code"], "parse.resource.step_limit");
    assert_eq!(current[7][0]["primary_span"]["start"], 3);
    assert_eq!(current[8]["steps"], 1);
    assert_eq!(current[8]["max_call_depth"], 2);
    trial.max_steps = u64::MAX;
    let current = run_limit("雪a", &trial, false);
    assert_eq!(current, run_limit("雪a", &trial, true));
    assert_eq!(current[7][0]["code"], "parse.resource.depth_limit");
    trial.max_depth = usize::MAX;
    trial.steps = u64::MAX;
    trial.seen_depth = usize::MAX;
    let current = run_limit("雪a", &trial, false);
    assert_eq!(current, run_limit("雪a", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[8]["steps"], u64::MAX);
    assert_eq!(current[8]["max_call_depth"], usize::MAX);
    assert_eq!(current[9].as_array().unwrap().len(), 0);
}
