use crate::*;

fn before_eval<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    node: NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    if !evaluator.layout_rollback_required {
        return evaluator.eval_inner(node, start, depth);
    }
    let layout = evaluator.layout.clone();
    let reply = evaluator.eval_inner(node, start, depth);
    if !reply.is_success() {
        evaluator.layout = layout;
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

struct EvaluationTrial<'a> {
    nodes: &'a [PlanNode],
    child: NodeId,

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

fn run_evaluation(input: &str, trial: &EvaluationTrial<'_>, legacy: bool) -> serde_json::Value {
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
        before_eval(&mut evaluator, trial.child, start, 0)
    } else {
        evaluator.eval(trial.child, start, 0)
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
fn evaluator_owned_state_layout_success_failure_budget_and_trace_match_original() {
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
                            (200, 100, true, true),
                            (0, 100, true, true),
                            (200, 0, true, false),
                        ] {
                            let trial = EvaluationTrial {
                                nodes: &nodes,
                                child,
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
                            assert_eq!(run_evaluation(input,&trial,false),run_evaluation(input,&trial,true),"{family}/{input:?}/{start}/{mode}/{outcome}/{max_steps}/{max_depth}/{observation}/{rollback}");
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn evaluator_real_layout_mutation_rollback_and_success_keep_original_state() {
    let shared: Arc<str> = "共有".into();
    let mut nodes = Vec::new();
    let child = append_child(&mut nodes, 10, &shared);
    let mut trial = EvaluationTrial {
        nodes: &nodes,
        child,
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
    let current = run_evaluation("  a", &trial, false);
    assert_eq!(current, run_evaluation("  a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[3], true);
    assert_ne!(current[10], format!("{:?}", LayoutRuntimeState::default()));
    trial.rollback = true;
    let current = run_evaluation("  a", &trial, false);
    assert_eq!(current, run_evaluation("  a", &trial, true));
    assert!(current[0].is_null());
    assert_eq!(current[10], format!("{:?}", LayoutRuntimeState::default()));
    let mut success = Vec::new();
    trial.child = append_child(&mut success, 9, &shared);
    trial.nodes = &success;
    let current = run_evaluation("  a", &trial, false);
    assert_eq!(current, run_evaluation("  a", &trial, true));
    assert!(!current[0].is_null());
    assert_eq!(current[1], 2);
    assert_ne!(current[10], format!("{:?}", LayoutRuntimeState::default()));
    trial.max_steps = 0;
    let current = run_evaluation("  a", &trial, false);
    assert_eq!(current, run_evaluation("  a", &trial, true));
    assert_eq!(current[6], true);
    assert_eq!(current[10], format!("{:?}", LayoutRuntimeState::default()));
}
#[test]
fn evaluator_host_panic_keeps_prior_layout_mutation_as_original() {
    struct PanicHost;
    impl CallbackHost for PanicHost {
        fn invoke(&mut self, _: &CallbackRef, _: PlanValue) -> Result<PlanValue, CallbackError> {
            panic!("fixture.host.panic")
        }
    }
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: vec![
            PlanNode::Then {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::LayoutToken {
                profile: LayoutProfile {
                    indent_token: "IN".into(),
                    dedent_token: "OUT".into(),
                    newline_token: "NL".into(),
                    offside: true,
                    allow_mixed_tabs: false,
                },
                token: "IN".into(),
            },
            PlanNode::Map {
                child: NodeId(3),
                callback: CallbackRef::Named {
                    symbol: "panic".into(),
                    input: ValueKind::Any,
                    output: ValueKind::Any,
                },
            },
            PlanNode::Value {
                value: PlanValue::Unit,
            },
        ],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits::default();
    let mut results = Vec::new();
    for legacy in [false, true] {
        let mut host = PanicHost;
        let mut evaluator = Evaluator {
            plan: &plan,
            rule_plan: None,
            input: ExecutionInput::Text("  a"),
            limits: &limits,
            host: &mut host,
            metrics: ExecutionMetrics::default(),
            cursor_limit: None,
            layout: LayoutRuntimeState::default(),
            layout_rollback_required: true,
            observation_active: false,
        };
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if legacy {
                before_eval(&mut evaluator, NodeId(0), 0, 0)
            } else {
                evaluator.eval(NodeId(0), 0, 0)
            }
        }));
        let payload = outcome.expect_err("host panicにRAII rollbackを追加しない");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"fixture.host.panic"));
        assert!(evaluator.layout.profile.is_some());
        assert_eq!(evaluator.layout.stack, vec![0, 2]);
        assert_eq!(evaluator.metrics.callback_count, 1);
        results.push((format!("{:?}", evaluator.layout), evaluator.metrics));
    }
    assert_eq!(results[0], results[1]);
}
