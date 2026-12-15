use super::*;
use crate::*;

fn before_execute<H: CallbackHost>(
    plan: &ParserPlan,
    input: &str,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    stream::StreamSession::from_complete_text(
        plan,
        input,
        verify_limits,
        execution_limits,
        stream::StreamingConfig::for_complete_input(input.len()),
    )
    .finish(host)
    .expect("fresh complete-input stream session must be finishable")
    .into_envelope()
}

fn before_execute_tokens<H: CallbackHost>(
    plan: &ParserPlan,
    input: &lexer_engine::LexerOutput,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    let mut envelope = execute_input(
        plan,
        ExecutionInput::tokens(input),
        verify_limits,
        execution_limits,
        host,
    );
    let mut lexical = lexical_diagnostics(input);
    if !lexical.is_empty() {
        lexical.append(&mut envelope.diagnostics);
        envelope.diagnostics = lexical;
        if envelope.status == PlanStatus::Success {
            envelope.status = PlanStatus::Failure;
        }
    }

    let diagnostic_limit = execution_limits.max_diagnostics.max(1);
    if envelope.diagnostics.len() > diagnostic_limit {
        envelope.diagnostics.truncate(diagnostic_limit);
        if let Some(last) = envelope.diagnostics.last_mut() {
            *last = PlanDiagnostic::resource("parse.resource.diagnostic_limit", envelope.offset);
        }
        envelope.status = PlanStatus::ResourceLimit;
    }
    envelope
}

fn before_execute_bytes<H: CallbackHost>(
    plan: &ParserPlan,
    input: &[u8],
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    stream::StreamSession::from_complete_bytes(
        plan,
        input,
        verify_limits,
        execution_limits,
        stream::StreamingConfig::for_complete_input(input.len()),
    )
    .finish(host)
    .expect("fresh complete-byte stream session must be finishable")
    .into_envelope()
}

fn before_execute_input<H: CallbackHost>(
    plan: &ParserPlan,
    input: ExecutionInput<'_>,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    if let Err(diagnostic) = verify(plan, verify_limits) {
        return PlanEnvelope::verification_failure(diagnostic.code);
    }
    if let Err(diagnostic) = verify_input_kind(plan, input.kind()) {
        let mut envelope = PlanEnvelope::verification_failure(diagnostic.code.clone());
        envelope.diagnostics = vec![diagnostic];
        return envelope;
    }
    before_execute_verified_input(plan, input, execution_limits, host, None, plan.root)
}

fn before_execute_verified_input<H: CallbackHost>(
    plan: &ParserPlan,
    input: ExecutionInput<'_>,
    execution_limits: &ExecutionLimits,
    host: &mut H,
    rule_plan: Option<&RuleParserPlan>,
    root: NodeId,
) -> PlanEnvelope {
    let effective_limits = if let Some(declared) = &plan.declared_limits {
        ExecutionLimits {
            max_input_bytes: declared
                .max_input_bytes
                .unwrap_or(execution_limits.max_input_bytes)
                .min(execution_limits.max_input_bytes),
            max_steps: declared
                .max_steps
                .unwrap_or(execution_limits.max_steps)
                .min(execution_limits.max_steps),
            max_call_depth: declared
                .max_call_depth
                .unwrap_or(execution_limits.max_call_depth)
                .min(execution_limits.max_call_depth),
            max_diagnostics: declared
                .max_diagnostics
                .unwrap_or(execution_limits.max_diagnostics)
                .min(execution_limits.max_diagnostics),
            max_repeat_items: declared
                .max_repeat_items
                .unwrap_or(execution_limits.max_repeat_items)
                .min(execution_limits.max_repeat_items),
            max_expected_items: declared
                .max_expected_items
                .unwrap_or(execution_limits.max_expected_items)
                .min(execution_limits.max_expected_items),
            max_context_depth: declared
                .max_context_depth
                .unwrap_or(execution_limits.max_context_depth)
                .min(execution_limits.max_context_depth),
            max_recovery_scan: declared
                .max_recovery_scan
                .unwrap_or(execution_limits.max_recovery_scan)
                .min(execution_limits.max_recovery_scan),
            recovery_enabled: execution_limits.recovery_enabled,
            ascii_whitespace_only: execution_limits.ascii_whitespace_only,
            ..Default::default()
        }
    } else {
        execution_limits.clone()
    };
    if input.byte_len() > effective_limits.max_input_bytes {
        return PlanEnvelope {
            schema: REPORT_SCHEMA.into(),
            status: PlanStatus::ResourceLimit,
            value: None,
            offset: 0,
            consumed: false,
            committed: false,
            recovered: false,
            execution_started: false,
            diagnostics: vec![PlanDiagnostic::resource("parser.budget.input_bytes", 0)],
            metrics: ExecutionMetrics::default(),
        };
    }
    let mut evaluator = Evaluator {
        plan,
        rule_plan,
        input,
        limits: &effective_limits,
        host,
        metrics: ExecutionMetrics::default(),
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: plan
            .nodes
            .iter()
            .any(|node| matches!(node, PlanNode::Layout { .. } | PlanNode::LayoutToken { .. })),
        observation_active: ACTIVE_OBSERVATION.with(|active| active.borrow().is_some()),
    };
    let mut reply = evaluator.eval(root, 0, 1);
    if let Some(rule_plan) = rule_plan {
        let entry = rule_plan
            .rules
            .iter()
            .find(|rule| rule.id == rule_plan.entry_rule)
            .expect("rule plan verified");
        if let Some(callback) = &entry.callback {
            if let Some(value) = reply.value.take() {
                evaluator.metrics.callback_count =
                    evaluator.metrics.callback_count.saturating_add(1);
                match evaluator.host.invoke(callback, value) {
                    Ok(value) => {
                        let expected = match callback {
                            CallbackRef::Named { output, .. }
                            | CallbackRef::OpaqueClosure { output, .. } => *output,
                        };
                        if expected != ValueKind::Any && expected != value.kind() {
                            reply.callback_failed = true;
                            reply.diagnostics.push(PlanDiagnostic {
                                code: "parse.plan.callback_output_type_mismatch".into(),
                                message: None,
                                severity: DiagnosticSeverity::Error,
                                cause: DiagnosticCause::Callback,
                                unexpected: None,
                                expected: SmallVec::new(),
                                context: SmallVec::from_buf(
                                    [format!("rule:{}", entry.name).into()],
                                ),
                                secondary_spans: Vec::new(),
                                primary_span: Some(ByteSpan {
                                    start: 0,
                                    end: evaluator.input.byte_offset(reply.offset),
                                }),
                                action: None,
                                stage: Some("callback".into()),
                                notes: Vec::new(),
                                extensions: BTreeMap::new(),
                                fix: None,
                            });
                        } else {
                            reply.value = Some(value);
                        }
                    }
                    Err(error) => {
                        reply.callback_failed = true;
                        reply.diagnostics.push(PlanDiagnostic {
                            code: Cow::Owned(error.code),
                            message: Some(error.message),
                            severity: DiagnosticSeverity::Error,
                            cause: DiagnosticCause::Callback,
                            unexpected: None,
                            expected: SmallVec::new(),
                            context: SmallVec::from_buf([format!("rule:{}", entry.name).into()]),
                            secondary_spans: Vec::new(),
                            primary_span: Some(ByteSpan {
                                start: 0,
                                end: evaluator.input.byte_offset(reply.offset),
                            }),
                            action: None,
                            stage: Some("callback".into()),
                            notes: Vec::new(),
                            extensions: BTreeMap::new(),
                            fix: None,
                        });
                    }
                }
            }
        }
    }
    let status = if reply.resource_limited {
        PlanStatus::ResourceLimit
    } else if reply.callback_failed {
        PlanStatus::CallbackFailure
    } else if reply.value.is_none() {
        PlanStatus::Failure
    } else if reply.recovered {
        PlanStatus::Recovered
    } else {
        PlanStatus::Success
    };
    let source_offset = evaluator.input.byte_offset(reply.offset);
    PlanEnvelope {
        schema: REPORT_SCHEMA.into(),
        status,
        value: reply.value,
        offset: source_offset,
        consumed: reply.consumed,
        committed: reply.committed,
        recovered: reply.recovered,
        execution_started: true,
        diagnostics: reply.diagnostics,
        metrics: evaluator.metrics,
    }
}

fn before_execute_rule_plan<H: CallbackHost>(
    rule_plan: &RuleParserPlan,
    input: &str,
    verify_limits: &VerifyLimits,
    execution_limits: &ExecutionLimits,
    host: &mut H,
) -> PlanEnvelope {
    if let Err(diagnostic) = verify_rule_plan(rule_plan, verify_limits) {
        return PlanEnvelope::verification_failure(diagnostic.code);
    }
    if rule_plan.input_kind != InputKind::Text {
        return PlanEnvelope::verification_failure("parse.plan.input_kind_mismatch");
    }
    let entry = rule_plan
        .rules
        .iter()
        .find(|rule| rule.id == rule_plan.entry_rule)
        .and_then(|rule| rule.root)
        .expect("rule plan verified");
    before_execute_verified_input(
        &rule_plan.plan,
        ExecutionInput::Text(input),
        execution_limits,
        host,
        Some(rule_plan),
        entry,
    )
}

fn before_apply_entry_callback<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    reply: &mut Reply,
    rule_plan: Option<&RuleParserPlan>,
) {
    if let Some(rule_plan) = rule_plan {
        let entry = rule_plan
            .rules
            .iter()
            .find(|rule| rule.id == rule_plan.entry_rule)
            .expect("rule plan verified");
        if let Some(callback) = &entry.callback {
            if let Some(value) = reply.value.take() {
                evaluator.metrics.callback_count =
                    evaluator.metrics.callback_count.saturating_add(1);
                match evaluator.host.invoke(callback, value) {
                    Ok(value) => {
                        let expected = match callback {
                            CallbackRef::Named { output, .. }
                            | CallbackRef::OpaqueClosure { output, .. } => *output,
                        };
                        if expected != ValueKind::Any && expected != value.kind() {
                            reply.callback_failed = true;
                            reply.diagnostics.push(PlanDiagnostic {
                                code: "parse.plan.callback_output_type_mismatch".into(),
                                message: None,
                                severity: DiagnosticSeverity::Error,
                                cause: DiagnosticCause::Callback,
                                unexpected: None,
                                expected: SmallVec::new(),
                                context: SmallVec::from_buf(
                                    [format!("rule:{}", entry.name).into()],
                                ),
                                secondary_spans: Vec::new(),
                                primary_span: Some(ByteSpan {
                                    start: 0,
                                    end: evaluator.input.byte_offset(reply.offset),
                                }),
                                action: None,
                                stage: Some("callback".into()),
                                notes: Vec::new(),
                                extensions: BTreeMap::new(),
                                fix: None,
                            });
                        } else {
                            reply.value = Some(value);
                        }
                    }
                    Err(error) => {
                        reply.callback_failed = true;
                        reply.diagnostics.push(PlanDiagnostic {
                            code: Cow::Owned(error.code),
                            message: Some(error.message),
                            severity: DiagnosticSeverity::Error,
                            cause: DiagnosticCause::Callback,
                            unexpected: None,
                            expected: SmallVec::new(),
                            context: SmallVec::from_buf([format!("rule:{}", entry.name).into()]),
                            secondary_spans: Vec::new(),
                            primary_span: Some(ByteSpan {
                                start: 0,
                                end: evaluator.input.byte_offset(reply.offset),
                            }),
                            action: None,
                            stage: Some("callback".into()),
                            notes: Vec::new(),
                            extensions: BTreeMap::new(),
                            fix: None,
                        });
                    }
                }
            }
        }
    }
}

fn before_finish_execution<H>(evaluator: Evaluator<'_, H>, reply: Reply) -> PlanEnvelope {
    let status = if reply.resource_limited {
        PlanStatus::ResourceLimit
    } else if reply.callback_failed {
        PlanStatus::CallbackFailure
    } else if reply.value.is_none() {
        PlanStatus::Failure
    } else if reply.recovered {
        PlanStatus::Recovered
    } else {
        PlanStatus::Success
    };
    let source_offset = evaluator.input.byte_offset(reply.offset);
    PlanEnvelope {
        schema: REPORT_SCHEMA.into(),
        status,
        value: reply.value,
        offset: source_offset,
        consumed: reply.consumed,
        committed: reply.committed,
        recovered: reply.recovered,
        execution_started: true,
        diagnostics: reply.diagnostics,
        metrics: evaluator.metrics,
    }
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

#[derive(Default)]
struct Host {
    calls: Vec<(CallbackRef, PlanValue)>,
    mode: u8,
}
impl CallbackHost for Host {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        self.calls.push((callback.clone(), value.clone()));
        match self.mode {
            0 => Ok(value),
            1 => Ok(PlanValue::Bool(true)),
            2 => Err(CallbackError {
                code: "入口拒否".into(),
                message: "失敗理由🦀".into(),
            }),
            _ => panic!("入口host panic"),
        }
    }
}
fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes,
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
}
fn declared(mode: u8) -> Option<PlanResourceLimits> {
    match mode {
        0 => None,
        1 => Some(PlanResourceLimits::default()),
        _ => Some(PlanResourceLimits {
            max_input_bytes: Some(2),
            max_steps: Some(1),
            max_call_depth: Some(1),
            max_diagnostics: Some(0),
            max_repeat_items: Some(1),
            max_expected_items: Some(0),
            max_context_depth: Some(0),
            max_recovery_scan: Some(0),
        }),
    }
}
fn limits(mode: u8) -> ExecutionLimits {
    match mode {
        0 => ExecutionLimits::default(),
        1 => ExecutionLimits {
            max_input_bytes: 0,
            ..ExecutionLimits::default()
        },
        2 => ExecutionLimits {
            max_steps: 0,
            max_call_depth: 0,
            max_diagnostics: 0,
            ..ExecutionLimits::default()
        },
        _ => ExecutionLimits {
            max_steps: 2,
            max_call_depth: 2,
            max_diagnostics: 1,
            max_repeat_items: 1,
            max_expected_items: 1,
            max_context_depth: 1,
            max_recovery_scan: 1,
            recovery_enabled: false,
            ascii_whitespace_only: true,
            ..ExecutionLimits::default()
        },
    }
}
fn callback(output: ValueKind, opaque: bool) -> CallbackRef {
    if opaque {
        CallbackRef::OpaqueClosure {
            identity: "entry opaque".into(),
            capability: "parse.pure".into(),
            input: ValueKind::Any,
            output,
        }
    } else {
        CallbackRef::Named {
            symbol: "entry".into(),
            input: ValueKind::Any,
            output,
        }
    }
}
fn rule_plan(callback: Option<CallbackRef>) -> RuleParserPlan {
    RuleParserPlan {
        version: RULE_PLAN_FORMAT_VERSION,
        entry_rule: RuleId(1),
        input_kind: InputKind::Text,
        plan: plan(vec![PlanNode::Literal { text: "雪".into() }]),
        rules: vec![ParserRule {
            id: RuleId(1),
            name: "入口🦀".into(),
            input_kind: InputKind::Text,
            root: Some(NodeId(0)),
            output: callback.as_ref().map_or(ValueKind::Text, |c| match c {
                CallbackRef::Named { output, .. } | CallbackRef::OpaqueClosure { output, .. } => {
                    *output
                }
            }),
            callback,
        }],
    }
}
fn paired_envelopes(before: PlanEnvelope, current: PlanEnvelope, left: Host, right: Host) {
    assert_eq!(current, before);
    assert_eq!(right.calls, left.calls);
}
#[test]
fn complete_input_matches_legacy_execution_budget_validation_and_callbacks() {
    let nodes = vec![
        vec![PlanNode::Literal { text: "雪".into() }],
        vec![PlanNode::ByteLiteral { byte: 0xE9 }],
        vec![PlanNode::Value {
            value: PlanValue::Bool(false),
        }],
        vec![PlanNode::Fail {
            diagnostic: Box::new(PlanDiagnostic::resource("必要", 0)),
        }],
        vec![
            PlanNode::Map {
                child: NodeId(1),
                callback: callback(ValueKind::Bool, false),
            },
            PlanNode::Literal { text: "雪".into() },
        ],
        vec![
            PlanNode::Then {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::Literal { text: "雪".into() },
            PlanNode::Eof,
        ],
        vec![PlanNode::Unknown],
    ];
    let mut count = 0;
    for nodes in nodes {
        for declaration in 0..3 {
            let mut parser = plan(nodes.clone());
            parser.declared_limits = declared(declaration);
            for source in ["", "雪", "雪x", "a", "🦀", "雪雪"] {
                for bytes in [false, true] {
                    for host_mode in 0..3 {
                        for budget in 0..4 {
                            for invalid in [false, true] {
                                let mut verification = VerifyLimits::default();
                                if invalid {
                                    verification.max_nodes = 0;
                                }
                                let input = || {
                                    if bytes {
                                        ExecutionInput::Bytes(source.as_bytes())
                                    } else {
                                        ExecutionInput::Text(source)
                                    }
                                };
                                let mut left = Host {
                                    mode: host_mode,
                                    ..Host::default()
                                };
                                let mut right = Host {
                                    mode: host_mode,
                                    ..Host::default()
                                };
                                paired_envelopes(
                                    before_execute_input(
                                        &parser,
                                        input(),
                                        &verification,
                                        &limits(budget),
                                        &mut left,
                                    ),
                                    execute_input(
                                        &parser,
                                        input(),
                                        &verification,
                                        &limits(budget),
                                        &mut right,
                                    ),
                                    left,
                                    right,
                                );
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 6048);
    // The public complete-input entry point delegates to the existing `StreamSession`.
    let parser = plan(vec![PlanNode::Literal { text: "雪".into() }]);
    for source in ["", "雪", "雪x"] {
        for budget in 0..4 {
            let mut left = Host::default();
            let mut right = Host::default();
            paired_envelopes(
                before_execute(
                    &parser,
                    source,
                    &VerifyLimits::default(),
                    &limits(budget),
                    &mut left,
                ),
                execute(
                    &parser,
                    source,
                    &VerifyLimits::default(),
                    &limits(budget),
                    &mut right,
                ),
                left,
                right,
            );
            let mut left = Host::default();
            let mut right = Host::default();
            paired_envelopes(
                before_execute_bytes(
                    &parser,
                    source.as_bytes(),
                    &VerifyLimits::default(),
                    &limits(budget),
                    &mut left,
                ),
                execute_bytes(
                    &parser,
                    source.as_bytes(),
                    &VerifyLimits::default(),
                    &limits(budget),
                    &mut right,
                ),
                left,
                right,
            );
        }
    }
}
#[test]
fn token_entry_preserves_lexing_before_evaluation_and_rejection_order() {
    let lexer = compiled();
    let mut count = 0;
    for source in ["", "雪", "a", "雪🦀", "🦀🦀", " .雪x\n"] {
        let input = lexer.tokenize("入口", source);
        for node in [
            PlanNode::TokenAny,
            PlanNode::TokenKind { kind: 1 },
            PlanNode::Value {
                value: PlanValue::Unit,
            },
        ] {
            for declaration in 0..3 {
                let mut parser = plan(vec![node.clone()]);
                parser.declared_limits = declared(declaration);
                for budget in 0..4 {
                    let mut left = Host::default();
                    let mut right = Host::default();
                    paired_envelopes(
                        before_execute_tokens(
                            &parser,
                            &input,
                            &VerifyLimits::default(),
                            &limits(budget),
                            &mut left,
                        ),
                        execute_tokens(
                            &parser,
                            &input,
                            &VerifyLimits::default(),
                            &limits(budget),
                            &mut right,
                        ),
                        left,
                        right,
                    );
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 216);
    let input = lexer.tokenize("入口", "🦀🦀");
    let parser = plan(vec![PlanNode::Value {
        value: PlanValue::Unit,
    }]);
    let result = execute_tokens(
        &parser,
        &input,
        &VerifyLimits::default(),
        &ExecutionLimits {
            max_diagnostics: 1,
            ..ExecutionLimits::default()
        },
        &mut Host::default(),
    );
    assert_eq!(result.status, PlanStatus::ResourceLimit);
    assert_eq!(result.diagnostics.len(), 1);
    assert_eq!(
        result.diagnostics[0].code,
        "parse.resource.diagnostic_limit"
    );
}
#[test]
fn entry_rule_preserves_output_type_host_and_pre_execution_budget_checks() {
    let mut count = 0;
    for output in [ValueKind::Any, ValueKind::Text, ValueKind::Bool] {
        for opaque in [false, true] {
            for has_callback in [false, true] {
                let mut parser = rule_plan(has_callback.then(|| callback(output, opaque)));
                for declaration in 0..3 {
                    parser.plan.declared_limits = declared(declaration);
                    for source in ["", "雪", "雪x", "a"] {
                        for mode in 0..3 {
                            for budget in 0..4 {
                                let mut left = Host {
                                    mode,
                                    ..Host::default()
                                };
                                let mut right = Host {
                                    mode,
                                    ..Host::default()
                                };
                                paired_envelopes(
                                    before_execute_rule_plan(
                                        &parser,
                                        source,
                                        &VerifyLimits::default(),
                                        &limits(budget),
                                        &mut left,
                                    ),
                                    execute_rule_plan(
                                        &parser,
                                        source,
                                        &VerifyLimits::default(),
                                        &limits(budget),
                                        &mut right,
                                    ),
                                    left,
                                    right,
                                );
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 1728);
    let parser = rule_plan(Some(callback(ValueKind::Bool, false)));
    let result = execute_rule_plan(
        &parser,
        "雪",
        &VerifyLimits::default(),
        &ExecutionLimits::default(),
        &mut Host::default(),
    );
    assert_eq!(result.status, PlanStatus::CallbackFailure);
    assert_eq!(result.metrics.callback_count, 1);
    assert!(result.value.is_none());
    assert_eq!(result.diagnostics[0].context[0].as_ref(), "rule:入口🦀");
    assert_eq!(
        result.diagnostics[0].primary_span,
        Some(ByteSpan { start: 0, end: 3 })
    );
    let result = execute_rule_plan(
        &parser,
        "雪",
        &VerifyLimits::default(),
        &ExecutionLimits::default(),
        &mut Host {
            mode: 2,
            ..Host::default()
        },
    );
    assert_eq!(result.status, PlanStatus::CallbackFailure);
    assert_eq!(result.diagnostics[0].message.as_deref(), Some("失敗理由🦀"));
    let result = execute_rule_plan(
        &parser,
        "雪",
        &VerifyLimits::default(),
        &limits(1),
        &mut Host::default(),
    );
    assert!(!result.execution_started);
    assert_eq!(result.metrics.callback_count, 0);
}
fn reply(flags: u8, value: bool) -> Reply {
    let mut reply = Reply::success(PlanValue::Text(std::sync::Arc::from("雪")), 0, 3);
    if !value {
        reply.value = None;
    }
    reply.consumed = flags & 1 != 0;
    reply.committed = flags & 2 != 0;
    reply.recovered = flags & 4 != 0;
    reply.callback_failed = flags & 8 != 0;
    reply.resource_limited = flags & 16 != 0;
    reply.diagnostics.push(PlanDiagnostic::resource("prior", 1));
    reply
}
#[test]
fn entry_callback_and_result_preserve_flag_precedence_saturation_and_panics() {
    let mut count = 0;
    for output in [ValueKind::Any, ValueKind::Bool, ValueKind::Text] {
        for opaque in [false, true] {
            let parser = rule_plan(Some(callback(output, opaque)));
            for flags in 0..32 {
                for has_value in [false, true] {
                    for mode in 0..3 {
                        for saturated in [false, true] {
                            let mut left = Host {
                                mode,
                                ..Host::default()
                            };
                            let mut right = Host {
                                mode,
                                ..Host::default()
                            };
                            let limits = ExecutionLimits::default();
                            let mut old_evaluator = initial_evaluator(
                                &parser.plan,
                                ExecutionInput::Text("雪"),
                                &limits,
                                &mut left,
                                Some(&parser),
                            );
                            let mut current_evaluator = initial_evaluator(
                                &parser.plan,
                                ExecutionInput::Text("雪"),
                                &limits,
                                &mut right,
                                Some(&parser),
                            );
                            old_evaluator.metrics.callback_count =
                                if saturated { u64::MAX } else { 0 };
                            current_evaluator.metrics.callback_count =
                                old_evaluator.metrics.callback_count;
                            let mut old_reply = reply(flags, has_value);
                            let mut current_reply = old_reply.clone();
                            before_apply_entry_callback(
                                &mut old_evaluator,
                                &mut old_reply,
                                Some(&parser),
                            );
                            apply_entry_callback(
                                &mut current_evaluator,
                                &mut current_reply,
                                Some(&parser),
                            );
                            paired_envelopes(
                                before_finish_execution(old_evaluator, old_reply),
                                finish_execution(current_evaluator, current_reply),
                                left,
                                right,
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 2304);
    // As before, read the value and update the count before calling the host. An entry host panic does not trigger additional restoration.
    let parser = rule_plan(Some(callback(ValueKind::Any, false)));
    let limits = ExecutionLimits::default();
    for legacy in [true, false] {
        let mut host = Host {
            mode: 3,
            ..Host::default()
        };
        let mut evaluator = initial_evaluator(
            &parser.plan,
            ExecutionInput::Text("雪"),
            &limits,
            &mut host,
            Some(&parser),
        );
        let mut result = reply(0, true);
        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if legacy {
                before_apply_entry_callback(&mut evaluator, &mut result, Some(&parser))
            } else {
                apply_entry_callback(&mut evaluator, &mut result, Some(&parser))
            }
        }));
        assert!(panic.is_err());
        assert_eq!(evaluator.metrics.callback_count, 1);
        assert!(result.value.is_none());
        assert!(!result.callback_failed);
        assert_eq!(result.diagnostics.len(), 1);
        drop(evaluator);
        assert_eq!(host.calls.len(), 1);
    }
}
