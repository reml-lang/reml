use crate::*;

fn before_eval_token_any<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    evaluator
        .input
        .token(start)
        .map(|token| Reply::success(before_token_value(evaluator, token), start, start + 1))
        .unwrap_or_else(|| Reply::failure(evaluator.diagnostic("token", start), start, start))
}

fn before_eval_token_kind<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::TokenKind { kind } = node else {
        unreachable!("token fixture");
    };
    evaluator
        .input
        .token(start)
        .filter(|token| token.token_kind() == Some(*kind))
        .map(|token| Reply::success(before_token_value(evaluator, token), start, start + 1))
        .unwrap_or_else(|| {
            Reply::failure(
                evaluator.diagnostic(format!("token kind {kind}"), start),
                start,
                start,
            )
        })
}

fn before_eval_token_lexeme<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::TokenLexeme { text } = node else {
        unreachable!("token fixture");
    };
    evaluator
        .input
        .token(start)
        .filter(|token| {
            evaluator
                .input
                .source()
                .get(token.lexeme_span().start..token.lexeme_span().end)
                == Some(text.as_str())
        })
        .map(|token| Reply::success(before_token_value(evaluator, token), start, start + 1))
        .unwrap_or_else(|| {
            Reply::failure(
                evaluator.diagnostic(Cow::Owned(text.clone()), start),
                start,
                start,
            )
        })
}

fn before_eval_token_view_any<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    start: usize,
) -> Reply {
    evaluator
        .input
        .token(start)
        .map(|token| Reply::success(before_token_view_value(evaluator, token), start, start + 1))
        .unwrap_or_else(|| Reply::failure(evaluator.diagnostic("token", start), start, start))
}

fn before_eval_token_view_kind<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::TokenViewKind { kind } = node else {
        unreachable!("token fixture");
    };
    evaluator
        .input
        .token(start)
        .filter(|token| token.token_kind() == Some(*kind))
        .map(|token| Reply::success(before_token_view_value(evaluator, token), start, start + 1))
        .unwrap_or_else(|| {
            Reply::failure(
                evaluator.diagnostic(format!("token kind {kind}"), start),
                start,
                start,
            )
        })
}

fn before_eval_token_view_lexeme<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::TokenViewLexeme { text } = node else {
        unreachable!("token fixture");
    };
    evaluator
        .input
        .token(start)
        .filter(|token| {
            evaluator
                .input
                .source()
                .get(token.lexeme_span().start..token.lexeme_span().end)
                == Some(text.as_str())
        })
        .map(|token| Reply::success(before_token_view_value(evaluator, token), start, start + 1))
        .unwrap_or_else(|| {
            Reply::failure(
                evaluator.diagnostic(Cow::Owned(text.clone()), start),
                start,
                start,
            )
        })
}

fn before_eval_token_position<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    start: usize,
) -> Reply {
    let Some(token) = evaluator.input.token(start) else {
        return Reply::failure(evaluator.diagnostic("token position", start), start, start);
    };
    let position = |position: lexer::SourcePosition| {
        PlanValue::Record(BTreeMap::from([
            ("byte".into(), PlanValue::Int(position.byte as i64)),
            ("column".into(), PlanValue::Int(position.column as i64)),
            ("line".into(), PlanValue::Int(position.line as i64)),
        ]))
    };
    Reply::success(
        PlanValue::Record(BTreeMap::from([
            ("end".into(), position(token.source_span().end)),
            ("start".into(), position(token.source_span().start)),
        ])),
        start,
        start,
    )
}

fn before_token_value<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    token: &lexer::LexToken,
) -> PlanValue {
    let source = evaluator.input.source();
    let lexeme = source
        .get(token.lexeme_span().start..token.lexeme_span().end)
        .unwrap_or_default();
    PlanValue::Text(lexeme.into())
}

fn before_token_view_value<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    token: &lexer::LexToken,
) -> PlanValue {
    let source = evaluator.input.source();
    let lexeme = source
        .get(token.lexeme_span().start..token.lexeme_span().end)
        .unwrap_or_default();
    let position = |position: lexer::SourcePosition| {
        PlanValue::Record(BTreeMap::from([
            ("byte".into(), PlanValue::Int(position.byte as i64)),
            ("column".into(), PlanValue::Int(position.column as i64)),
            ("line".into(), PlanValue::Int(position.line as i64)),
        ]))
    };
    let span = token.source_span();
    let kind = token.token_kind().map_or_else(
        || PlanValue::Variant {
            tag: "None".into(),
            values: Vec::new(),
        },
        |kind| PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Int(i64::from(kind))],
        },
    );
    let channel = match token.channel() {
        lexer::TokenChannel::Main => PlanValue::Text("main".into()),
        lexer::TokenChannel::Trivia => PlanValue::Text("trivia".into()),
        lexer::TokenChannel::Hidden => PlanValue::Text("hidden".into()),
        lexer::TokenChannel::Named(name) => PlanValue::Text(format!("named:{name}").into()),
    };
    PlanValue::Record(BTreeMap::from([
        ("channel".into(), channel),
        ("kind".into(), kind),
        ("lexeme".into(), PlanValue::Text(lexeme.into())),
        (
            "span".into(),
            PlanValue::Record(BTreeMap::from([
                ("end".into(), position(span.end)),
                ("start".into(), position(span.start)),
            ])),
        ),
    ]))
}

fn compiled() -> lexer_engine::CompiledLexer {
    use lexer::{
        LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
        LEXER_FORMAT_VERSION,
    };
    let rule = |name: &str, kind, text: &str, channel| LexerRule {
        name: name.into(),
        token_kind: kind,
        pattern: LexerPattern::Literal { text: text.into() },
        priority: 1,
        channel,
        active_modes: vec!["default".into()],
        mode_action: ModeAction::Stay,
    };
    lexer_engine::CompiledLexer::compile(LexerSpec {
        version: LEXER_FORMAT_VERSION,
        initial_mode: "default".into(),
        modes: vec!["default".into()],
        rules: vec![
            rule("snow", 1, "雪", TokenChannel::Main),
            rule("a", 2, "a", TokenChannel::Main),
            rule("space", 3, " ", TokenChannel::Trivia),
            rule("hidden", 4, ".", TokenChannel::Hidden),
            rule("named", 5, "x", TokenChannel::Named("extra".into())),
            rule("newline", 6, "\n", TokenChannel::Trivia),
        ],
        limits: LexerLimits::default(),
        metadata: Default::default(),
    })
    .unwrap()
}

fn run(
    output: &lexer_engine::LexerOutput,
    node: &PlanNode,
    start: usize,
    mode: u8,
    legacy: bool,
) -> serde_json::Value {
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
    let mut host = RejectCallbacks;
    let evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: match mode {
            0 => ExecutionInput::tokens(output),
            1 => ExecutionInput::Text(output.source()),
            _ => ExecutionInput::Bytes(output.source().as_bytes()),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 7,
            callback_count: 5,
            ..ExecutionMetrics::default()
        },
        cursor_limit: Some(0),
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = match (legacy, node) {
        (false, PlanNode::TokenAny) => evaluator.eval_token_any(start),
        (true, PlanNode::TokenAny) => before_eval_token_any(&evaluator, start),
        (false, PlanNode::TokenKind { kind }) => evaluator.eval_token_kind(*kind, start),
        (true, PlanNode::TokenKind { .. }) => before_eval_token_kind(&evaluator, node, start),
        (false, PlanNode::TokenLexeme { text }) => evaluator.eval_token_lexeme(text, start),
        (true, PlanNode::TokenLexeme { .. }) => before_eval_token_lexeme(&evaluator, node, start),
        (false, PlanNode::TokenViewAny) => evaluator.eval_token_view_any(start),
        (true, PlanNode::TokenViewAny) => before_eval_token_view_any(&evaluator, start),
        (false, PlanNode::TokenViewKind { kind }) => evaluator.eval_token_view_kind(*kind, start),
        (true, PlanNode::TokenViewKind { .. }) => {
            before_eval_token_view_kind(&evaluator, node, start)
        }
        (false, PlanNode::TokenViewLexeme { text }) => {
            evaluator.eval_token_view_lexeme(text, start)
        }
        (true, PlanNode::TokenViewLexeme { .. }) => {
            before_eval_token_view_lexeme(&evaluator, node, start)
        }
        (false, PlanNode::TokenPosition) => evaluator.eval_token_position(start),
        (true, PlanNode::TokenPosition) => before_eval_token_position(&evaluator, start),
        _ => unreachable!("token fixtureのみ"),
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
        evaluator.metrics
    ])
}

#[test]
fn token_selection_view_position_eof_and_wrong_kind_match_original() {
    let mut nodes = vec![
        PlanNode::TokenAny,
        PlanNode::TokenViewAny,
        PlanNode::TokenPosition,
    ];
    for kind in [0, 1, 2, 999] {
        nodes.extend([
            PlanNode::TokenKind { kind },
            PlanNode::TokenViewKind { kind },
        ]);
    }
    for text in ["", "a", "雪", "🦀", "wrong"] {
        nodes.extend([
            PlanNode::TokenLexeme { text: text.into() },
            PlanNode::TokenViewLexeme { text: text.into() },
        ]);
    }
    let lexer = compiled();
    for source in ["", "a", "雪 a", " .x雪\n a", "🦀", "a🦀雪"] {
        let output = lexer.tokenize("token fixture", source);
        for start in 0..=source.len() + 1 {
            for mode in 0..3 {
                for node in &nodes {
                    assert_eq!(
                        run(&output, node, start, mode, false),
                        run(&output, node, start, mode, true),
                        "{source:?}/{node:?}/{start}/{mode}"
                    );
                }
            }
        }
    }
}

#[test]
fn lossless_token_projection_keeps_channels_optional_kind_and_owned_source() {
    let lexer = compiled();
    let output = lexer.tokenize("lossless", " .x雪\n a🦀");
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
    let mut host = RejectCallbacks;
    let evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: ExecutionInput::tokens(&output),
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics::default(),
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let values: Vec<_> = output
        .lossless_tokens()
        .map(|token| {
            let value = super::token_value(output.source(), token);
            let view = super::token_view_value(output.source(), token);
            assert_eq!(value, before_token_value(&evaluator, token));
            assert_eq!(view, before_token_view_value(&evaluator, token));
            (value, view)
        })
        .collect();
    drop(evaluator);
    drop(output);
    assert!(!values.is_empty());
    assert!(values
        .iter()
        .any(|(value, _)| *value == PlanValue::Text("雪".into())));
}

fn before_decode<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    child: &crate::NodeId,
    callback: &CallbackRef,
    start: usize,
    depth: usize,
) -> Reply {
    let mut reply = evaluator.eval(*child, start, depth + 1);
    if let Some(token) = reply.value.take() {
        evaluator.metrics.callback_count = evaluator.metrics.callback_count.saturating_add(1);
        let expected = match callback {
            CallbackRef::Named { output, .. } | CallbackRef::OpaqueClosure { output, .. } => {
                *output
            }
        };
        let (value, diagnostic) = match evaluator.host.invoke(callback, token.clone()) {
            Ok(value) if expected == ValueKind::Any || expected == value.kind() => (
                PlanValue::Variant {
                    tag: "Some".into(),
                    values: vec![value],
                },
                PlanValue::Variant {
                    tag: "None".into(),
                    values: Vec::new(),
                },
            ),
            Ok(value) => (
                PlanValue::Variant {
                    tag: "None".into(),
                    values: Vec::new(),
                },
                PlanValue::Variant {
                    tag: "Some".into(),
                    values: vec![PlanValue::Record(BTreeMap::from([
                        (
                            "code".into(),
                            PlanValue::Text("parse.token.decode_output_type_mismatch".into()),
                        ),
                        (
                            "message".into(),
                            PlanValue::Text(format!("actual:{:?}", value.kind()).into()),
                        ),
                    ]))],
                },
            ),
            Err(error) => (
                PlanValue::Variant {
                    tag: "None".into(),
                    values: Vec::new(),
                },
                PlanValue::Variant {
                    tag: "Some".into(),
                    values: vec![PlanValue::Record(BTreeMap::from([
                        ("code".into(), PlanValue::Text(error.code.into())),
                        ("message".into(), PlanValue::Text(error.message.into())),
                    ]))],
                },
            ),
        };
        reply.value = Some(PlanValue::Record(BTreeMap::from([
            ("diagnostic".into(), diagnostic),
            ("token".into(), token),
            ("value".into(), value),
        ])));
    }
    reply
}

#[derive(Default)]
struct DecodeHost {
    calls: Vec<(CallbackRef, PlanValue)>,
    outcome: u8,
}
impl CallbackHost for DecodeHost {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        self.calls.push((callback.clone(), value.clone()));
        match self.outcome {
            0 => Ok(PlanValue::Int(42)),
            1 => Ok(PlanValue::Bool(false)),
            2 => Ok(value),
            _ => Err(CallbackError {
                code: "fixture.decode".into(),
                message: "decode拒否".into(),
            }),
        }
    }
}

fn run_decode(
    output: &lexer_engine::LexerOutput,
    child: NodeId,
    callback: &CallbackRef,
    config: (u8, u64, usize, u64, u8),
    legacy: bool,
) -> serde_json::Value {
    let (outcome, max_steps, max_call_depth, count, mode) = config;
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: vec![
            PlanNode::TokenViewAny,
            PlanNode::TokenKind { kind: 999 },
            PlanNode::Value {
                value: PlanValue::Text("雪🦀".into()),
            },
        ],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits {
        max_steps,
        max_call_depth,
        ..ExecutionLimits::default()
    };
    let mut host = DecodeHost {
        outcome,
        ..DecodeHost::default()
    };
    let mut evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: match mode {
            0 => ExecutionInput::tokens(output),
            1 => ExecutionInput::Text(output.source()),
            _ => ExecutionInput::Bytes(output.source().as_bytes()),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            callback_count: count,
            ..ExecutionMetrics::default()
        },
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = if legacy {
        before_decode(&mut evaluator, &child, callback, 0, 0)
    } else {
        evaluator.eval_token_decode(child, callback, 0, 0)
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
fn token_decode_preserves_wrapped_errors_child_failure_budget_and_callback_ownership() {
    let lexer = compiled();
    for source in ["", "雪"] {
        let output = lexer.tokenize("decode fixture", source);
        for expected in [ValueKind::Any, ValueKind::Int, ValueKind::Bool] {
            for callback in [
                CallbackRef::Named {
                    symbol: "fixture.decode".into(),
                    input: ValueKind::Record,
                    output: expected,
                },
                CallbackRef::OpaqueClosure {
                    identity: "fixture.decode.1".into(),
                    capability: "fixture.decode".into(),
                    input: ValueKind::Record,
                    output: expected,
                },
            ] {
                for outcome in 0..4 {
                    for max_steps in [0, 1, 100] {
                        for depth in [0, 100] {
                            for count in [0, u64::MAX] {
                                for mode in 0..3 {
                                    for child in [NodeId(0), NodeId(1), NodeId(2)] {
                                        let config = (outcome, max_steps, depth, count, mode);
                                        assert_eq!(run_decode(&output, child, &callback, config, false), run_decode(&output, child, &callback, config, true),
                                            "{source:?}/{callback:?}/{outcome}/{max_steps}/{depth}/{count}/{mode}/{child:?}");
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
