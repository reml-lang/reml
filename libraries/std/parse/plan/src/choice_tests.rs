use crate::*;

fn before_eval_choice<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    alternatives: &[NodeId],
    start: usize,
    depth: usize,
) -> Reply {
    let mut farthest: Option<Reply> = None;
    for alternative in alternatives {
        let reply = evaluator.eval(*alternative, start, depth + 1);
        if reply.is_success()
            || reply.consumed
            || reply.committed
            || reply.resource_limited
            || reply.callback_failed
        {
            return reply;
        }
        evaluator.metrics.backtrack_count = evaluator.metrics.backtrack_count.saturating_add(1);
        match farthest.as_mut() {
            Some(previous) if previous.offset == reply.offset => {
                for diagnostic in reply.diagnostics {
                    if let Some(existing) = previous.diagnostics.first_mut() {
                        existing.expected.extend(diagnostic.expected);
                        existing.expected.sort_unstable();
                        existing.expected.dedup();
                        while existing.expected.len() > evaluator.limits.max_expected_items {
                            existing.expected.pop();
                        }
                    }
                }
            }
            Some(previous) if previous.offset > reply.offset => {}
            _ => farthest = Some(reply),
        }
    }
    farthest
        .unwrap_or_else(|| Reply::failure(evaluator.diagnostic("alternative", start), start, start))
}

fn before_merge_choice_failure(
    farthest: &mut Option<Reply>,
    reply: Reply,
    max_expected_items: usize,
) {
    match farthest.as_mut() {
        Some(previous) if previous.offset == reply.offset => {
            for diagnostic in reply.diagnostics {
                if let Some(existing) = previous.diagnostics.first_mut() {
                    existing.expected.extend(diagnostic.expected);
                    existing.expected.sort_unstable();
                    existing.expected.dedup();
                    while existing.expected.len() > max_expected_items {
                        existing.expected.pop();
                    }
                }
            }
        }
        Some(previous) if previous.offset > reply.offset => {}
        _ => *farthest = Some(reply),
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

struct ChoiceTrial<'a> {
    nodes: &'a [PlanNode],
    alternatives: &'a [NodeId],
    start: usize,
    mode: u8,
    outcome: u8,
    max_expected: usize,
    max_steps: u64,
    max_depth: usize,
    backtracks: u64,
    rollback: bool,
}

fn run_choice(input: &str, trial: &ChoiceTrial<'_>, legacy: bool) -> serde_json::Value {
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
        max_expected_items: trial.max_expected,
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
            backtrack_count: trial.backtracks,
            ..ExecutionMetrics::default()
        },
        cursor_limit: Some(0),
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: trial.rollback,
        observation_active: false,
    };
    let reply = if legacy {
        before_eval_choice(&mut evaluator, trial.alternatives, start, 0)
    } else {
        evaluator.eval_choice(trial.alternatives, start, 0)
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
        evaluator.layout_rollback_required
    ])
}

#[test]
fn choice_stages_match_original_alternatives_early_failure_diagnostics_and_backtracks() {
    let fail = |label: &str| PlanNode::Fail {
        diagnostic: Box::new(PlanDiagnostic::expected(Cow::Owned(label.into()), 0)),
    };
    let callback = CallbackRef::Named {
        symbol: "fixture.choice".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let variants = vec![
        (vec![PlanNode::Eof], vec![]),
        (
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "z".into() },
            ],
            vec![NodeId(0), NodeId(1)],
        ),
        (
            vec![fail("z"), fail("a"), fail("z")],
            vec![NodeId(0), NodeId(1), NodeId(2)],
        ),
        (
            vec![
                PlanNode::Attempt { child: NodeId(1) },
                PlanNode::Then {
                    left: NodeId(2),
                    right: NodeId(3),
                },
                PlanNode::Item,
                PlanNode::Literal { text: "?".into() },
                fail("near"),
            ],
            vec![NodeId(0), NodeId(4)],
        ),
        (
            vec![
                PlanNode::Cut { child: NodeId(1) },
                fail("commit"),
                fail("later"),
            ],
            vec![NodeId(0), NodeId(2)],
        ),
        (
            vec![
                PlanNode::Satisfy {
                    callback,
                    expected: "callback".into(),
                },
                fail("later"),
            ],
            vec![NodeId(0), NodeId(1)],
        ),
    ];
    for input in ["", "a", "b", "雪a", "🦀?", "a\n"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..4 {
                    for (max_expected, max_steps, max_depth) in [
                        (0, 100, 100),
                        (1, 100, 100),
                        (3, 100, 100),
                        (3, 0, 100),
                        (3, 100, 0),
                    ] {
                        for backtracks in [0, u64::MAX] {
                            for rollback in [false, true] {
                                for (nodes, alternatives) in &variants {
                                    let trial = ChoiceTrial {
                                        nodes,
                                        alternatives,
                                        start,
                                        mode,
                                        outcome,
                                        max_expected,
                                        max_steps,
                                        max_depth,
                                        backtracks,
                                        rollback,
                                    };
                                    assert_eq!(run_choice(input, &trial, false), run_choice(input, &trial, true), "{input:?}/{start}/{mode}/{outcome}/{max_expected}/{max_steps}/{max_depth}/{backtracks}/{rollback}/{nodes:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn failure(offset: usize, flags: u8, diagnostics: usize) -> Reply {
    let mut reply = Reply::failure(PlanDiagnostic::expected("fixture", offset), offset, offset);
    reply.diagnostics.clear();
    for index in 0..diagnostics {
        let mut diagnostic = PlanDiagnostic::expected("fixture", offset);
        diagnostic.code = format!("fixture.{index}").into();
        diagnostic.expected = ["z", "a", "z", "雪"]
            .into_iter()
            .map(Cow::Borrowed)
            .collect();
        diagnostic.context.push(format!("ctx.{index}").into());
        reply.diagnostics.push(diagnostic);
    }
    reply.consumed = flags & 1 != 0;
    reply.committed = flags & 2 != 0;
    reply.recovered = flags & 4 != 0;
    reply.callback_failed = flags & 8 != 0;
    reply.resource_limited = flags & 16 != 0;
    reply
}

#[test]
fn pure_choice_merge_preserves_farthest_flags_first_diagnostic_and_expected_truncation() {
    for previous_offset in [None, Some(0), Some(1), Some(2)] {
        for next_offset in [0, 1, 2] {
            for previous_flags in [0, 4, 31] {
                for next_flags in [0, 4, 31] {
                    for previous_diagnostics in [0, 1, 2] {
                        for next_diagnostics in [0, 1, 2] {
                            for maximum in [0, 1, 3, usize::MAX] {
                                let mut current = previous_offset.map(|offset| {
                                    failure(offset, previous_flags, previous_diagnostics)
                                });
                                let mut old = current.clone();
                                super::merge_choice_failure(
                                    &mut current,
                                    failure(next_offset, next_flags, next_diagnostics),
                                    maximum,
                                );
                                before_merge_choice_failure(
                                    &mut old,
                                    failure(next_offset, next_flags, next_diagnostics),
                                    maximum,
                                );
                                assert_eq!(format!("{current:?}"), format!("{old:?}"));
                            }
                        }
                    }
                }
            }
        }
    }
}
