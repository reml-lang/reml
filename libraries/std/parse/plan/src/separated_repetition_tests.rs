use crate::*;

fn before_eval_separated<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    item: NodeId,
    separator: NodeId,
    min: u32,
    allow_trailing: bool,
    start: usize,
    depth: usize,
) -> Reply {
    let mut first = evaluator.eval(item, start, depth + 1);
    let Some(first_value) = first.value.take() else {
        if min == 0 && !first.consumed && !first.committed {
            return Reply::success(PlanValue::List(Vec::new()), start, start);
        }
        return first;
    };
    if first.offset == start {
        return evaluator.resource("parse.repeat.empty_success", start);
    }
    let mut aggregate = first;
    let mut offset = aggregate.offset;
    let mut values = vec![first_value];
    loop {
        if values.len() >= evaluator.limits.max_repeat_items {
            return evaluator.resource("parse.resource.repeat_limit", offset);
        }
        let separator_reply = evaluator.eval(separator, offset, depth + 1);
        if !separator_reply.is_success() {
            if separator_reply.consumed
                || separator_reply.committed
                || separator_reply.resource_limited
                || separator_reply.callback_failed
            {
                return separator_reply;
            }
            break;
        }
        if separator_reply.offset == offset {
            return evaluator.resource("parse.repeat.empty_success", offset);
        }
        let mut item_reply = evaluator.eval(item, separator_reply.offset, depth + 1);
        if let Some(value) = item_reply.value.take() {
            if item_reply.offset == separator_reply.offset {
                return evaluator.resource("parse.repeat.empty_success", offset);
            }
            let next_offset = item_reply.offset;
            aggregate.inherit_suffix(separator_reply);
            aggregate.inherit_suffix(item_reply);
            values.push(value);
            offset = next_offset;
            continue;
        }
        if allow_trailing && !item_reply.consumed && !item_reply.committed {
            let next_offset = separator_reply.offset;
            aggregate.inherit_suffix(separator_reply);
            offset = next_offset;
            break;
        }
        item_reply.inherit_prefix(separator_reply);
        return item_reply;
    }
    if values.len() < min as usize {
        return Reply::failure(
            evaluator.diagnostic(format!("at least {min} separated items"), offset),
            start,
            offset,
        );
    }
    aggregate.value = Some(PlanValue::List(values));
    aggregate.offset = offset;
    aggregate.consumed |= offset > start;
    aggregate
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

struct SeparatedTrial<'a> {
    nodes: &'a [PlanNode],
    separator: NodeId,
    min: u32,
    allow_trailing: bool,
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

fn run_separated(input: &str, trial: &SeparatedTrial<'_>, legacy: bool) -> serde_json::Value {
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
        before_eval_separated(
            &mut evaluator,
            NodeId(0),
            trial.separator,
            trial.min,
            trial.allow_trailing,
            start,
            0,
        )
    } else {
        evaluator.eval_separated(
            NodeId(0),
            trial.separator,
            trial.min,
            trial.allow_trailing,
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
fn separated_first_scan_trailing_and_finish_match_original_reply_state_budget_and_trace() {
    let callback = CallbackRef::Named {
        symbol: "fixture.separated".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let variants = vec![
        vec![PlanNode::Literal { text: "a".into() }],
        vec![PlanNode::Item],
        vec![PlanNode::Value {
            value: PlanValue::Unit,
        }],
        vec![PlanNode::Satisfy {
            callback,
            expected: "predicate".into(),
        }],
        vec![
            PlanNode::Then {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::Item,
            PlanNode::Literal { text: "!".into() },
        ],
        vec![
            PlanNode::RecoverDefault {
                child: NodeId(1),
                until: NodeId(2),
                value: PlanValue::Text("fallback".into()),
                context: vec!["separated recovery".into()],
                strategy: RecoveryStrategy::Delete,
            },
            PlanNode::Literal { text: "x".into() },
            PlanNode::Literal { text: "?".into() },
        ],
    ];
    for input in ["", "a", "a,a", "a,a,", "a,a,?", "雪,雪"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..7 {
                    for min in [0, 1, 3] {
                        for allow_trailing in [false, true] {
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
                                            for separator_nodes in [
                                                vec![PlanNode::Literal { text: ",".into() }],
                                                vec![PlanNode::Value {
                                                    value: PlanValue::Unit,
                                                }],
                                                vec![
                                                    PlanNode::Cut {
                                                        child: NodeId(item_nodes.len() as u32 + 1),
                                                    },
                                                    PlanNode::Literal { text: ",".into() },
                                                ],
                                            ] {
                                                let separator = NodeId(item_nodes.len() as u32);
                                                let mut nodes = item_nodes.clone();
                                                nodes.extend(separator_nodes);
                                                let trial = SeparatedTrial {
                                                    nodes: &nodes,
                                                    separator,
                                                    min,
                                                    allow_trailing,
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
                                                assert_eq!(run_separated(input,&trial,false),run_separated(input,&trial,true),"{input:?}/{start}/{mode}/{outcome}/{min}/{allow_trailing}/{max_steps}/{max_depth}/{max_items}/{observation}/{rollback}/{nodes:?}");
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
fn separated_real_success_trailing_offset_and_minimum_failure_are_reached() {
    let nodes = [PlanNode::Item, PlanNode::Literal { text: ",".into() }];
    let mut trial = SeparatedTrial {
        nodes: &nodes,
        separator: NodeId(1),
        min: 1,
        allow_trailing: false,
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
    let current = run_separated("a,a", &trial, false);
    assert_eq!(current, run_separated("a,a", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 3);
    trial.allow_trailing = true;
    let current = run_separated("a,a,", &trial, false);
    assert_eq!(current, run_separated("a,a,", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 4);
    trial.min = 3;
    let failed = run_separated("a,a", &trial, false);
    assert_eq!(failed, run_separated("a,a", &trial, true));
    assert!(failed[0].is_null());
    assert_eq!(failed[1], 3);
}
