use crate::*;

fn before_eval_till<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    end: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    if !matches!(evaluator.input, ExecutionInput::Text(_)) {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    }
    let mut cursor = start;
    loop {
        let mut ending = evaluator.eval(*end, cursor, depth + 1);
        if ending.is_success() {
            return Reply::success(
                PlanValue::Text(evaluator.input.source()[start..cursor].into()),
                start,
                cursor,
            );
        }
        if ending.committed || ending.resource_limited || ending.callback_failed {
            ending.consumed |= cursor > start;
            return ending;
        }
        let Some(next) = evaluator.input.next_cursor(cursor) else {
            return Reply::failure(
                evaluator.diagnostic("terminating parser", cursor),
                start,
                cursor,
            );
        };
        cursor = next;
    }
}

fn before_eval_sync_to<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    sync: &NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let mut cursor = start;
    let mut scanned = 0usize;
    loop {
        let mut synchronized = evaluator.eval(*sync, cursor, depth + 1);
        if synchronized.is_success() {
            if synchronized.offset == cursor {
                let mut diagnostic = evaluator.diagnostic("progressing sync parser", start);
                diagnostic.code = "parse.sync.empty_success".into();
                return Reply::failure(diagnostic, start, start);
            }
            synchronized.value = Some(PlanValue::Unit);
            synchronized.consumed = true;
            return synchronized;
        }
        if synchronized.consumed
            || synchronized.committed
            || synchronized.resource_limited
            || synchronized.callback_failed
        {
            synchronized.consumed |= cursor > start;
            return synchronized;
        }
        let Some(next) = evaluator.input.next_cursor(cursor) else {
            return Reply::failure(
                evaluator.diagnostic("synchronization point", cursor),
                start,
                cursor,
            );
        };
        scanned = scanned.saturating_add(next.saturating_sub(cursor));
        if scanned > evaluator.limits.max_recovery_scan {
            return evaluator.resource("parse.resource.recovery_scan_limit", cursor);
        }
        cursor = next;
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

struct ScanTrial {
    sync_mode: bool,
    limits: ExecutionLimits,
    start: usize,
    mode: u8,
    outcome: u8,
    count: u64,
    steps: u64,
}

fn run_scan_control(
    input: &str,
    nodes: &[PlanNode],
    trial: &ScanTrial,
    legacy: bool,
) -> serde_json::Value {
    let sync_mode = trial.sync_mode;
    let start = trial.start;
    let mode = trial.mode;
    let outcome = trial.outcome;
    let count = trial.count;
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
        nodes: nodes.to_vec(),
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = &trial.limits;
    let mut host = ScanHost {
        outcome,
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
        limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: trial.steps,
            callback_count: count,
            ..ExecutionMetrics::default()
        },
        cursor_limit: Some(0),
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = match (legacy, sync_mode) {
        (false, false) => evaluator.eval_till(NodeId(0), start, 0),
        (true, false) => before_eval_till(&mut evaluator, &NodeId(0), start, 0),
        (false, true) => evaluator.eval_sync_to(NodeId(0), start, 0),
        (true, true) => before_eval_sync_to(&mut evaluator, &NodeId(0), start, 0),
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
fn terminator_and_sync_scan_match_original_commit_failure_progress_and_budget() {
    let callback = CallbackRef::Named {
        symbol: "fixture.scan".into(),
        input: ValueKind::Char,
        output: ValueKind::Bool,
    };
    let variants = vec![
        vec![PlanNode::Literal { text: "a".into() }],
        vec![PlanNode::Literal { text: "雪".into() }],
        vec![PlanNode::Literal { text: "END".into() }],
        vec![PlanNode::Eof],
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
            PlanNode::Cut { child: NodeId(1) },
            PlanNode::Literal { text: "!".into() },
        ],
        vec![PlanNode::ByteAny],
        vec![PlanNode::TokenAny],
    ];
    for input in ["", "a", "aa!", "雪🦀aEND", "ba", "a\r\nb"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for sync_mode in [false, true] {
                    for outcome in 0..4 {
                        for (scan_limit, steps, max_steps, max_depth) in [
                            (usize::MAX, 0, u64::MAX, 100),
                            (0, 7, 200, 100),
                            (1, 7, 200, 100),
                            (3, 7, 200, 100),
                            (50, 2, 2, 100),
                            (50, 0, 200, 0),
                        ] {
                            for count in [0, u64::MAX] {
                                let trial = ScanTrial {
                                    sync_mode,
                                    start,
                                    mode,
                                    outcome,
                                    count,
                                    steps,
                                    limits: ExecutionLimits {
                                        max_recovery_scan: scan_limit,
                                        max_steps,
                                        max_call_depth: max_depth,
                                        ..ExecutionLimits::default()
                                    },
                                };
                                for nodes in &variants {
                                    assert_eq!(run_scan_control(input, nodes, &trial, false), run_scan_control(input, nodes, &trial, true), "{input:?}/{start}/{mode}/{sync_mode}/{outcome}/{scan_limit}/{steps}/{max_steps}/{max_depth}/{count}/{nodes:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
