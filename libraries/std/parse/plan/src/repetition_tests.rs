use crate::*;

fn before_eval_repeat<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: NodeId,
    min: u32,
    max: Option<u32>,
    discard: bool,
    start: usize,
    depth: usize,
) -> Reply {
    if max == Some(min) {
        let child_index = child.index().expect("verified");
        if matches!(
            &evaluator.plan.nodes[child_index],
            PlanNode::Literal { text } if !text.is_empty()
        ) && matches!(evaluator.input, ExecutionInput::Text(_))
        {
            let target = min as usize;
            let PlanNode::Literal { text } = &evaluator.plan.nodes[child_index] else {
                unreachable!("literal checked above")
            };
            let literal_value = Arc::<str>::from(text.as_str());
            let mut offset = start;
            let mut values = if discard {
                Vec::new()
            } else {
                Vec::with_capacity(target.min(evaluator.limits.max_repeat_items))
            };
            let mut count = 0usize;
            while count < target {
                if count >= evaluator.limits.max_repeat_items {
                    return evaluator.resource("parse.resource.repeat_limit", offset);
                }
                if let Err(reply) = evaluator.step(offset, depth + 1) {
                    return reply;
                }
                if evaluator.observation_active {
                    observe_trace(child, "literal", offset, depth + 1);
                }
                let PlanNode::Literal { text } = &evaluator.plan.nodes[child_index] else {
                    unreachable!("literal checked above")
                };
                let ExecutionInput::Text(input) = &evaluator.input else {
                    unreachable!("text input checked above")
                };
                if offset.saturating_add(text.len()) > evaluator.end_cursor()
                    || !input[offset..].starts_with(text)
                {
                    break;
                }
                if !discard {
                    values.push(PlanValue::Text(literal_value.clone()));
                }
                offset += text.len();
                count += 1;
                evaluator.metrics.repeat_item_count =
                    evaluator.metrics.repeat_item_count.saturating_add(1);
            }
            if count < target {
                return Reply::failure(
                    evaluator.diagnostic(format!("at least {min} repetitions"), offset),
                    start,
                    offset,
                );
            }
            return Reply::success(
                if discard {
                    PlanValue::Unit
                } else {
                    PlanValue::List(values)
                },
                start,
                offset,
            );
        }
    }
    let mut offset = start;
    let mut values = if discard {
        Vec::new()
    } else {
        Vec::with_capacity((max.unwrap_or(min) as usize).min(evaluator.limits.max_repeat_items))
    };
    let mut count = 0usize;
    let mut aggregate = Reply::success(PlanValue::Unit, start, start);
    aggregate.diagnostics.reserve(
        (max.unwrap_or(min) as usize)
            .min(evaluator.limits.max_repeat_items)
            .min(evaluator.limits.max_diagnostics),
    );
    loop {
        if max.is_some_and(|max| count >= max as usize) {
            break;
        }
        if count >= evaluator.limits.max_repeat_items {
            return evaluator.resource("parse.resource.repeat_limit", offset);
        }
        let mut reply = evaluator.eval(child, offset, depth + 1);
        if let Some(value) = reply.value.take() {
            if reply.offset == offset {
                return evaluator.resource("parse.repeat.empty_success", offset);
            }
            count += 1;
            evaluator.metrics.repeat_item_count =
                evaluator.metrics.repeat_item_count.saturating_add(1);
            if !discard {
                values.push(value);
            }
            offset = reply.offset;
            aggregate.inherit_suffix(reply);
            continue;
        }
        if reply.consumed || reply.committed || reply.resource_limited || reply.callback_failed {
            reply.inherit_prefix(aggregate);
            return reply;
        }
        break;
    }
    if count < min as usize {
        return Reply::failure(
            evaluator.diagnostic(format!("at least {min} repetitions"), offset),
            start,
            offset,
        );
    }
    aggregate.value = Some(if discard {
        PlanValue::Unit
    } else {
        PlanValue::List(values)
    });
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

struct RepeatTrial<'a> {
    nodes: &'a [PlanNode],
    min: u32,
    max: Option<u32>,
    discard: bool,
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

fn run_repeat(input: &str, trial: &RepeatTrial<'_>, legacy: bool) -> serde_json::Value {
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
        before_eval_repeat(
            &mut evaluator,
            NodeId(0),
            trial.min,
            trial.max,
            trial.discard,
            start,
            0,
        )
    } else {
        evaluator.eval_repeat(NodeId(0), trial.min, trial.max, trial.discard, start, 0)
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
fn fixed_literal_and_general_repeat_match_original_ownership_budget_callbacks_and_trace() {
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
                for outcome in 0..4 {
                    for (min, max) in [
                        (0, None),
                        (1, None),
                        (0, Some(0)),
                        (1, Some(1)),
                        (2, Some(2)),
                        (1, Some(3)),
                        (2, Some(1)),
                    ] {
                        for discard in [false, true] {
                            for (max_steps, max_depth, max_items) in [
                                (200, 100, 4),
                                (0, 100, 4),
                                (200, 0, 4),
                                (200, 100, 0),
                                (200, 100, 1),
                            ] {
                                for repeated in [0, u64::MAX] {
                                    for observation in [false, true] {
                                        for rollback in [false, true] {
                                            for nodes in &variants {
                                                let trial = RepeatTrial {
                                                    nodes,
                                                    min,
                                                    max,
                                                    discard,
                                                    start,
                                                    mode,
                                                    outcome,
                                                    max_steps,
                                                    max_depth,
                                                    max_items,
                                                    repeated,
                                                    observation,
                                                    rollback,
                                                };
                                                assert_eq!(run_repeat(input, &trial, false), run_repeat(input, &trial, true), "{input:?}/{start}/{mode}/{outcome}/{min}/{max:?}/{discard}/{max_steps}/{max_depth}/{max_items}/{repeated}/{observation}/{rollback}/{nodes:?}");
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
fn fixed_literal_repeat_has_real_success_and_shared_owned_text() {
    let nodes = [PlanNode::Literal { text: "a".into() }];
    let trial = RepeatTrial {
        nodes: &nodes,
        min: 3,
        max: Some(3),
        discard: false,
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
    let current = run_repeat("aaa", &trial, false);
    assert_eq!(current, run_repeat("aaa", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 3);
    assert_eq!(current[8]["repeat_item_count"], 3);
    assert_eq!(current[13], serde_json::json!([true, true, true]));
}
