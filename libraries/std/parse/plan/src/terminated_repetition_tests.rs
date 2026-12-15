use crate::*;

fn before_eval_many_till<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    item: NodeId,
    end: NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut aggregate = Reply::success(PlanValue::List(Vec::new()), start, start);
    let mut values = Vec::new();
    let mut cursor = start;
    loop {
        let mut ending = evaluator.eval(end, cursor, depth + 1);
        if ending.is_success() {
            let offset = ending.offset;
            aggregate.inherit_suffix(ending);
            aggregate.value = Some(PlanValue::List(values));
            aggregate.offset = offset;
            aggregate.consumed |= offset > start;
            return aggregate;
        }
        if ending.consumed || ending.committed || ending.resource_limited || ending.callback_failed
        {
            ending.inherit_prefix(aggregate);
            return ending;
        }
        if values.len() >= evaluator.limits.max_repeat_items {
            return evaluator.resource("parse.resource.repeat_limit", cursor);
        }
        let mut next = evaluator.eval(item, cursor, depth + 1);
        let Some(value) = next.value.take() else {
            next.inherit_prefix(aggregate);
            return next;
        };
        if next.offset == cursor {
            return evaluator.resource("parse.repeat.empty_success", cursor);
        }
        cursor = next.offset;
        values.push(value);
        aggregate.inherit_suffix(next);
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

struct ManyTillTrial<'a> {
    nodes: &'a [PlanNode],
    end: NodeId,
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

fn run_many_till(input: &str, trial: &ManyTillTrial<'_>, legacy: bool) -> serde_json::Value {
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
        rules: vec![LexerRule {
            name: "a".into(),
            token_kind: 1,
            pattern: LexerPattern::Literal { text: "a".into() },
            priority: 1,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        }],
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
        before_eval_many_till(&mut evaluator, NodeId(0), trial.end, start, 0)
    } else {
        evaluator.eval_many_till(NodeId(0), trial.end, start, 0)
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
fn end_first_repetition_matches_original_reply_cleanup_state_budget_and_trace() {
    let callback = CallbackRef::Named {
        symbol: "fixture.repeat".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let variants = vec![
        vec![PlanNode::Literal { text: "a".into() }],
        vec![PlanNode::Literal { text: "雪".into() }],
        vec![PlanNode::Literal { text: "".into() }],
        vec![PlanNode::Item],
        vec![PlanNode::Value {
            value: PlanValue::Unit,
        }],
        vec![PlanNode::Satisfy {
            callback,
            expected: "predicate".into(),
        }],
        vec![
            PlanNode::Cut { child: NodeId(1) },
            PlanNode::Literal { text: "?".into() },
        ],
        vec![
            PlanNode::Then {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::Item,
            PlanNode::Literal { text: "?".into() },
        ],
    ];
    let mut variants = variants;
    variants.push(vec![
        PlanNode::RecoverDefault {
            child: NodeId(1),
            until: NodeId(2),
            value: PlanValue::Text("fallback".into()),
            context: vec!["repeat recovery".into()],
            strategy: RecoveryStrategy::Delete,
        },
        PlanNode::Literal { text: "x".into() },
        PlanNode::Literal { text: "?".into() },
    ]);
    for input in ["", "a", "aaab", "雪雪a", "🦀?", "a\n"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..7 {
                    for (max_steps, max_depth, max_items) in [
                        (200, 100, 4),
                        (0, 100, 4),
                        (200, 0, 4),
                        (200, 100, 0),
                        (200, 100, 1),
                    ] {
                        for observation in [false, true] {
                            for rollback in [false, true] {
                                for item_nodes in &variants {
                                    for end_nodes in [
                                        vec![PlanNode::Eof],
                                        vec![PlanNode::Literal { text: "?".into() }],
                                        vec![PlanNode::Value {
                                            value: PlanValue::Unit,
                                        }],
                                        vec![
                                            PlanNode::Cut {
                                                child: NodeId(item_nodes.len() as u32 + 1),
                                            },
                                            PlanNode::Literal { text: "?".into() },
                                        ],
                                    ] {
                                        let end = NodeId(item_nodes.len() as u32);
                                        let mut nodes = item_nodes.clone();
                                        nodes.extend(end_nodes);
                                        let trial = ManyTillTrial {
                                            nodes: &nodes,
                                            end,
                                            start,
                                            mode,
                                            outcome,
                                            max_steps,
                                            max_depth,
                                            max_items,
                                            repeated: 0,
                                            observation,
                                            rollback,
                                        };
                                        assert_eq!(run_many_till(input,&trial,false),run_many_till(input,&trial,true),"{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{max_items}/{observation}/{rollback}/{nodes:?}");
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
fn successful_many_till_consumes_end_and_allows_end_before_zero_item_budget() {
    let nodes = [PlanNode::Item, PlanNode::Literal { text: "?".into() }];
    let mut trial = ManyTillTrial {
        nodes: &nodes,
        end: NodeId(1),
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
    let current = run_many_till("ab?", &trial, false);
    assert_eq!(current, run_many_till("ab?", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 3);
    trial.max_items = 0;
    let current = run_many_till("?", &trial, false);
    assert_eq!(current, run_many_till("?", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 1);
}
