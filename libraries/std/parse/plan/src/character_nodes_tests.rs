use crate::*;

fn before_eval_item<H: CallbackHost>(evaluator: &mut Evaluator<'_, H>, start: usize) -> Reply {
    match &evaluator.input {
        ExecutionInput::Text(input) => input[start..]
            .chars()
            .next()
            .map(|value| Reply::success(PlanValue::Char(value), start, start + value.len_utf8()))
            .unwrap_or_else(|| Reply::failure(evaluator.diagnostic("item", start), start, start)),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => {
            evaluator.resource("parse.plan.input_kind_mismatch", start)
        }
    }
}

fn before_eval_char_set<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    chars: &str,
    negated: &bool,
    start: usize,
) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let Some(value) = input[start..].chars().next() else {
        return Reply::failure(evaluator.diagnostic("character set", start), start, start);
    };
    let contains = chars.chars().any(|candidate| candidate == value);
    if contains != *negated {
        Reply::success(PlanValue::Char(value), start, start + value.len_utf8())
    } else {
        Reply::failure(evaluator.diagnostic("character set", start), start, start)
    }
}

fn before_eval_satisfy<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::Satisfy { callback, expected } = node else {
        unreachable!("predicate fixture");
    };

    let Some(input) = (match &evaluator.input {
        ExecutionInput::Text(input) => Some(*input),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
    }) else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let Some(value) = input[start..].chars().next() else {
        return Reply::failure(
            evaluator.diagnostic(Cow::Owned(expected.clone()), start),
            start,
            start,
        );
    };
    evaluator.metrics.callback_count = evaluator.metrics.callback_count.saturating_add(1);
    match evaluator.host.invoke(callback, PlanValue::Char(value)) {
        Ok(PlanValue::Bool(true)) => {
            Reply::success(PlanValue::Char(value), start, start + value.len_utf8())
        }
        Ok(PlanValue::Bool(false)) => Reply::failure(
            evaluator.diagnostic(Cow::Owned(expected.clone()), start),
            start,
            start,
        ),
        Ok(_) => {
            let mut reply = evaluator.resource("parse.plan.callback_output_type_mismatch", start);
            reply.resource_limited = false;
            reply.callback_failed = true;
            reply
        }
        Err(error) => {
            let mut reply = evaluator.resource(&error.code, start);
            reply.resource_limited = false;
            reply.callback_failed = true;
            reply.diagnostics[0].context.push(error.message.into());
            reply.diagnostics[0].stage = Some("callback".into());
            reply
        }
    }
}

#[derive(Default)]
struct Host {
    calls: Vec<(CallbackRef, PlanValue)>,
    outcome: u8,
}
impl CallbackHost for Host {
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
                code: "fixture.predicate".into(),
                message: "文字を拒否".into(),
            }),
        }
    }
}

fn run(
    input: &str,
    node: &PlanNode,
    start: usize,
    mode: u8,
    outcome: u8,
    count: u64,
    legacy: bool,
) -> serde_json::Value {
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
        nodes: vec![PlanNode::Eof],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits::default();
    let mut host = Host {
        outcome,
        ..Host::default()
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
            steps: 7,
            callback_count: count,
            ..ExecutionMetrics::default()
        },
        cursor_limit: Some(0),
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = match (legacy, node) {
        (false, PlanNode::Item) => evaluator.eval_item(start),
        (true, PlanNode::Item) => before_eval_item(&mut evaluator, start),
        (false, PlanNode::CharSet { chars, negated }) => {
            evaluator.eval_char_set(chars, *negated, start)
        }
        (true, PlanNode::CharSet { chars, negated }) => {
            before_eval_char_set(&mut evaluator, chars, negated, start)
        }
        (false, PlanNode::Satisfy { callback, expected }) => {
            evaluator.eval_satisfy(callback, expected, start)
        }
        (true, PlanNode::Satisfy { .. }) => before_eval_satisfy(&mut evaluator, node, start),
        _ => unreachable!("文字fixtureのみ"),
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
        evaluator.host.calls
    ])
}

#[test]
fn character_consumption_predicate_calls_refusals_and_saturation_match_original() {
    let mut nodes = vec![PlanNode::Item];
    for chars in ["", "ab雪", "🦀"] {
        for negated in [false, true] {
            nodes.push(PlanNode::CharSet {
                chars: chars.into(),
                negated,
            });
        }
    }
    for callback in [
        CallbackRef::Named {
            symbol: "test.predicate".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
        CallbackRef::OpaqueClosure {
            identity: "fixture.1".into(),
            capability: "fixture.predicate".into(),
            input: ValueKind::Char,
            output: ValueKind::Bool,
        },
    ] {
        nodes.push(PlanNode::Satisfy {
            callback,
            expected: "受理する文字".into(),
        });
    }
    for input in ["", "a", "b", "雪", "🦀x", "a\nb"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..4 {
                    for count in [0, 7, u64::MAX] {
                        for node in &nodes {
                            assert_eq!(
                                run(input, node, start, mode, outcome, count, false),
                                run(input, node, start, mode, outcome, count, true),
                                "{input:?}/{node:?}/{start}/{mode}/{outcome}/{count}"
                            );
                        }
                    }
                }
            }
        }
    }
}

fn before_eval_take_while<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    callback: &CallbackRef,
    min: &u32,
    start: usize,
) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let mut end = start;
    let mut count = 0_u32;
    for (offset, value) in input[start..].char_indices() {
        evaluator.metrics.callback_count = evaluator.metrics.callback_count.saturating_add(1);
        match evaluator.host.invoke(callback, PlanValue::Char(value)) {
            Ok(PlanValue::Bool(true)) => {
                end = start + offset + value.len_utf8();
                count = count.saturating_add(1);
            }
            Ok(PlanValue::Bool(false)) => break,
            Ok(_) => {
                let mut reply =
                    evaluator.resource("parse.plan.callback_output_type_mismatch", start + offset);
                reply.resource_limited = false;
                reply.callback_failed = true;
                return reply;
            }
            Err(error) => {
                let mut reply = evaluator.resource(&error.code, start + offset);
                reply.resource_limited = false;
                reply.callback_failed = true;
                reply.diagnostics[0].message = Some(error.message);
                reply.diagnostics[0].stage = Some("callback".into());
                return reply;
            }
        }
    }
    if count < *min {
        Reply::failure(
            evaluator.diagnostic("matching character", start),
            start,
            start,
        )
    } else {
        Reply::success(PlanValue::Text(input[start..end].into()), start, end)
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

fn run_take_while(
    input: &str,
    node: &PlanNode,
    start: usize,
    mode: u8,
    outcome: u8,
    count: u64,
    legacy: bool,
) -> serde_json::Value {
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
        nodes: vec![PlanNode::Eof],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits::default();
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
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 7,
            callback_count: count,
            ..ExecutionMetrics::default()
        },
        cursor_limit: Some(0),
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let PlanNode::TakeWhile { callback, min } = node else {
        unreachable!("走査fixture");
    };
    let reply = if legacy {
        before_eval_take_while(&mut evaluator, callback, min, start)
    } else {
        evaluator.eval_take_while(callback, *min, start)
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
        evaluator.host.calls
    ])
}

#[test]
fn callback_text_scan_matches_original_calls_partial_failures_and_saturation() {
    for input in ["", "a", "ab雪", "雪🦀a1", "a\r\nb", "🦀🦀🦀", "1a"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for outcome in 0..8 {
                    for count in [0, 7, u64::MAX] {
                        for min in [0, 1, 2, 3, u32::MAX] {
                            for callback in [
                                CallbackRef::Named {
                                    symbol: "fixture.scan".into(),
                                    input: ValueKind::Char,
                                    output: ValueKind::Bool,
                                },
                                CallbackRef::OpaqueClosure {
                                    identity: "fixture.scan.1".into(),
                                    capability: "fixture.scan".into(),
                                    input: ValueKind::Char,
                                    output: ValueKind::Bool,
                                },
                            ] {
                                let node = PlanNode::TakeWhile { callback, min };
                                assert_eq!(
                                    run_take_while(
                                        input, &node, start, mode, outcome, count, false
                                    ),
                                    run_take_while(input, &node, start, mode, outcome, count, true),
                                    "{input:?}/{start}/{mode}/{outcome}/{count}/{min}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
