use crate::*;

fn before_eval_chain<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    term: NodeId,
    operator: NodeId,
    associativity: ChainAssociativity,
    start: usize,
    depth: usize,
) -> Reply {
    let mut first = evaluator.eval(term, start, depth + 1);
    let Some(first_value) = first.value.take() else {
        return first;
    };
    let mut aggregate = first;
    let mut cursor = aggregate.offset;
    let mut operands = vec![first_value];
    let mut operators = Vec::new();
    loop {
        if operators.len() >= evaluator.limits.max_repeat_items {
            return evaluator.resource("parse.resource.repeat_limit", cursor);
        }
        let mut parsed_operator = evaluator.eval(operator, cursor, depth + 1);
        let Some(callable) = parsed_operator.value.take() else {
            if parsed_operator.consumed
                || parsed_operator.committed
                || parsed_operator.resource_limited
                || parsed_operator.callback_failed
            {
                parsed_operator.inherit_prefix(aggregate);
                return parsed_operator;
            }
            break;
        };
        let after_operator = parsed_operator.offset;
        let mut parsed_term = evaluator.eval(term, after_operator, depth + 1);
        let Some(value) = parsed_term.value.take() else {
            parsed_term.inherit_prefix(parsed_operator);
            parsed_term.inherit_prefix(aggregate);
            return parsed_term;
        };
        if parsed_term.offset == cursor {
            return evaluator.resource("parse.repeat.empty_success", cursor);
        }
        cursor = parsed_term.offset;
        operators.push(callable);
        operands.push(value);
        aggregate.inherit_suffix(parsed_operator);
        aggregate.inherit_suffix(parsed_term);
    }

    let result = match associativity {
        ChainAssociativity::Left | ChainAssociativity::NonAssociative => {
            let mut values = operands.into_iter();
            let mut value = values.next().expect("chain has a first operand");
            if associativity == ChainAssociativity::NonAssociative && operators.len() > 1 {
                let mut diagnostic = evaluator.diagnostic("non-associative operator", cursor);
                diagnostic.code = "parse.operator.non_associative_chain".into();
                return Reply::failure(diagnostic, start, cursor);
            }
            for (operator, right) in operators.into_iter().zip(values) {
                evaluator.metrics.callback_count =
                    evaluator.metrics.callback_count.saturating_add(1);
                value = match evaluator.host.invoke_dynamic(operator, vec![value, right]) {
                    Ok(value) => value,
                    Err(error) => {
                        return evaluator.dynamic_callback_failure(error, start, cursor);
                    }
                };
            }
            value
        }
        ChainAssociativity::Right => {
            let mut value = operands.pop().expect("chain has a final operand");
            while let Some(operator) = operators.pop() {
                let left = operands.pop().expect("operator has a left operand");
                evaluator.metrics.callback_count =
                    evaluator.metrics.callback_count.saturating_add(1);
                value = match evaluator.host.invoke_dynamic(operator, vec![left, value]) {
                    Ok(value) => value,
                    Err(error) => {
                        return evaluator.dynamic_callback_failure(error, start, cursor);
                    }
                };
            }
            value
        }
        ChainAssociativity::OperatorTagged => unreachable!("従来の連鎖には結合規則のタグがない"),
    };
    aggregate.value = Some(result);
    aggregate.offset = cursor;
    aggregate.consumed |= cursor > start;
    aggregate
}

#[derive(Default)]
struct ChainHost {
    calls: Vec<(CallbackRef, PlanValue)>,
    outcome: u8,
    dynamic_calls: Vec<(PlanValue, Vec<PlanValue>)>,
}
impl CallbackHost for ChainHost {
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

    fn invoke_dynamic(
        &mut self,
        callable: PlanValue,
        arguments: Vec<PlanValue>,
    ) -> Result<PlanValue, CallbackError> {
        let prior = self.dynamic_calls.len();
        self.dynamic_calls.push((callable, arguments.clone()));
        match self.outcome {
            1 => Err(CallbackError {
                code: "fixture.chain".into(),
                message: "結合拒否".into(),
            }),
            2 if prior > 0 => Err(CallbackError {
                code: "fixture.chain.late".into(),
                message: "途中結合拒否".into(),
            }),
            3 => Ok(PlanValue::Unit),
            4 => Ok(PlanValue::List(arguments)),
            _ => match arguments.as_slice() {
                [PlanValue::Int(left), PlanValue::Int(right)] => Ok(PlanValue::Int(left - right)),
                _ => Err(CallbackError {
                    code: "fixture.chain.type".into(),
                    message: "Int対が必要".into(),
                }),
            },
        }
    }
}

struct ChainTrial<'a> {
    nodes: &'a [PlanNode],
    operator: NodeId,
    associativity: ChainAssociativity,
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

fn run_chain(input: &str, trial: &ChainTrial<'_>, legacy: bool) -> serde_json::Value {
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
    let mut host = ChainHost {
        outcome: trial.outcome,
        ..ChainHost::default()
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
        before_eval_chain(
            &mut evaluator,
            NodeId(0),
            trial.operator,
            trial.associativity,
            start,
            0,
        )
    } else {
        evaluator.eval_chain(NodeId(0), trial.operator, trial.associativity, start, 0)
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
        text_sharing,
        evaluator.host.dynamic_calls
    ])
}

#[test]
fn chain_scan_and_both_folds_match_original_reply_ownership_callbacks_and_trace() {
    let integer = || PlanNode::Integer {
        radix: 10,
        output: IntegerOutput::Int,
    };
    let variants = vec![
        vec![integer(), PlanNode::Literal { text: "+".into() }],
        vec![
            integer(),
            PlanNode::SkipLeft {
                left: NodeId(2),
                right: NodeId(3),
            },
            PlanNode::Literal { text: "+".into() },
            PlanNode::Value {
                value: PlanValue::Opaque {
                    identity: "subtract".into(),
                    capability: "test.dynamic".into(),
                },
            },
        ],
        vec![PlanNode::Item, PlanNode::Literal { text: "+".into() }],
        vec![
            PlanNode::Value {
                value: PlanValue::Unit,
            },
            PlanNode::Value {
                value: PlanValue::Unit,
            },
        ],
        vec![
            PlanNode::Cut { child: NodeId(2) },
            PlanNode::Literal { text: "+".into() },
            integer(),
        ],
        vec![
            integer(),
            PlanNode::Cut { child: NodeId(2) },
            PlanNode::Literal { text: "+".into() },
        ],
    ];
    for input in ["", "1", "1+", "1+2", "1+2+3", "1++2", "雪?", "a\n"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..5 {
                    for associativity in [
                        ChainAssociativity::Left,
                        ChainAssociativity::Right,
                        ChainAssociativity::NonAssociative,
                    ] {
                        for (max_steps, max_depth, max_items) in [
                            (200, 100, 4),
                            (0, 100, 4),
                            (200, 0, 4),
                            (200, 100, 0),
                            (200, 100, 1),
                        ] {
                            for callbacks in [7, u64::MAX] {
                                for observation in [false, true] {
                                    for rollback in [false, true] {
                                        for nodes in &variants {
                                            let trial = ChainTrial {
                                                nodes,
                                                operator: NodeId(1),
                                                associativity,
                                                callbacks,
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
                                            assert_eq!(run_chain(input,&trial,false),run_chain(input,&trial,true),"{input:?}/{start}/{mode}/{outcome}/{associativity:?}/{max_steps}/{max_depth}/{max_items}/{callbacks}/{observation}/{rollback}/{nodes:?}");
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
fn chain_executes_dynamic_folds_in_order_and_non_associative_rejection_precedes_callbacks() {
    let nodes = [
        PlanNode::Integer {
            radix: 10,
            output: IntegerOutput::Int,
        },
        PlanNode::Literal { text: "+".into() },
    ];
    let mut trial = ChainTrial {
        nodes: &nodes,
        operator: NodeId(1),
        associativity: ChainAssociativity::Left,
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
    let left = run_chain("10+3+2", &trial, false);
    assert_eq!(left, run_chain("10+3+2", &trial, true));
    assert_eq!(left[0], serde_json::to_value(PlanValue::Int(5)).unwrap());
    assert_eq!(left[1], 6);
    assert_eq!(left[14].as_array().unwrap().len(), 2);
    assert_eq!(left[8]["callback_count"], 9);
    trial.associativity = ChainAssociativity::Right;
    let right = run_chain("10+3+2", &trial, false);
    assert_eq!(right, run_chain("10+3+2", &trial, true));
    assert_eq!(right[0], serde_json::to_value(PlanValue::Int(9)).unwrap());
    assert_eq!(right[14].as_array().unwrap().len(), 2);
    trial.associativity = ChainAssociativity::NonAssociative;
    let failed = run_chain("10+3+2", &trial, false);
    assert_eq!(failed, run_chain("10+3+2", &trial, true));
    assert!(failed[0].is_null());
    assert_eq!(failed[7][0]["code"], "parse.operator.non_associative_chain");
    assert!(failed[14].as_array().unwrap().is_empty());
    assert_eq!(failed[8]["callback_count"], 7);
}

#[test]
fn tagged_chain_reports_the_following_operator_before_the_operand() {
    let mut nodes = vec![
        PlanNode::SkipLeft {
            left: NodeId(1),
            right: NodeId(2),
        },
        PlanNode::Literal { text: "雪".into() },
        PlanNode::Value {
            value: PlanValue::Int(3),
        },
        PlanNode::Choice {
            alternatives: vec![NodeId(4), NodeId(7), NodeId(10)],
        },
    ];
    for (tag, token) in [(0, "+"), (1, "^"), (2, "<")] {
        let tag_node = NodeId(nodes.len() as u32 + 1);
        nodes.push(PlanNode::Then {
            left: tag_node,
            right: NodeId(tag_node.0 + 1),
        });
        nodes.push(PlanNode::Value {
            value: PlanValue::Int(tag),
        });
        nodes.push(PlanNode::Literal { text: token.into() });
    }
    let trial = ChainTrial {
        nodes: &nodes,
        operator: NodeId(3),
        associativity: ChainAssociativity::OperatorTagged,
        callbacks: 0,
        start: 0,
        mode: 0,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
        max_items: 4,
        repeated: 0,
        observation: false,
        rollback: false,
    };
    for (input, code) in [
        ("雪+雪^", "parse.operator.associativity_conflict"),
        ("雪^雪+", "parse.operator.associativity_conflict"),
        ("雪<雪<", "parse.operator.non_associative_chain"),
        ("雪+雪<", "parse.operator.non_associative_chain"),
    ] {
        let failed = run_chain(input, &trial, false);
        assert!(failed[0].is_null());
        assert_eq!(failed[7][0]["code"], code);
        assert_eq!(failed[7][0]["primary_span"]["start"], 7);
        assert_eq!(failed[7][0]["notes"][0], ChainAssociativity::GROUPING_NOTE);
        assert!(failed[14].as_array().unwrap().is_empty());
    }
}
