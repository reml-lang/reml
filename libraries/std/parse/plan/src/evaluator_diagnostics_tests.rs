use crate::*;

fn before_diagnostic<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    expected: impl Into<Cow<'static, str>>,
    cursor: usize,
) -> PlanDiagnostic {
    let start = evaluator.input.byte_offset(cursor);
    let end_cursor = evaluator.input.next_cursor(cursor).unwrap_or(cursor);
    let end = evaluator.input.byte_offset(end_cursor);
    let unexpected = match &evaluator.input {
        ExecutionInput::Text(text) => text
            .get(start..end)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .or_else(|| Some("<eof>".into())),
        ExecutionInput::Bytes(bytes) => bytes
            .get(start)
            .map(|byte| format!("0x{byte:02x}"))
            .or_else(|| Some("<eof>".into())),
        ExecutionInput::Tokens { .. } => evaluator
            .input
            .token(cursor)
            .map(|token| {
                evaluator
                    .input
                    .source()
                    .get(token.lexeme_span().start..token.lexeme_span().end)
                    .unwrap_or_default()
                    .to_owned()
            })
            .or_else(|| Some("<eof>".into())),
    };
    let mut diagnostic = PlanDiagnostic::expected(expected, start);
    diagnostic.unexpected = unexpected;
    diagnostic.primary_span = Some(ByteSpan { start, end });
    diagnostic
}

fn before_resource<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    code: &str,
    cursor: usize,
) -> Reply {
    let mut reply = Reply::resource(code, cursor);
    reply.diagnostics[0] = PlanDiagnostic::resource(code, evaluator.input.byte_offset(cursor));
    reply
}

fn before_dynamic_callback_failure<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    error: CallbackError,
    start: usize,
    end: usize,
) -> Reply {
    let mut reply = Reply::failure(
        PlanDiagnostic {
            code: Cow::Owned(error.code),
            message: Some(error.message),
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Callback,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: evaluator.input.byte_offset(start),
                end: evaluator.input.byte_offset(end),
            }),
            action: None,
            stage: Some("callback".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        },
        start,
        end,
    );
    reply.callback_failed = true;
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

struct DiagnosticTrial<'a> {
    nodes: &'a [PlanNode],
    constants: &'a [PlanValue],
    operation: u8,
    expected: Cow<'static, str>,
    error: &'a CallbackError,
    end: usize,
    cursor_limit: Option<usize>,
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

fn run_diagnostic(input: &str, trial: &DiagnosticTrial<'_>, legacy: bool) -> serde_json::Value {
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
        constants: trial.constants.to_vec(),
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
    let evaluator = Evaluator {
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
        cursor_limit: trial.cursor_limit,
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
    let reply = match (legacy, trial.operation) {
        (true, 0) => Reply::failure(
            before_diagnostic(&evaluator, trial.expected.clone(), start),
            start,
            start,
        ),
        (false, 0) => Reply::failure(
            evaluator.diagnostic(trial.expected.clone(), start),
            start,
            start,
        ),
        (true, 1) => before_resource(&evaluator, &trial.error.code, start),
        (false, 1) => evaluator.resource(&trial.error.code, start),
        (true, _) => {
            before_dynamic_callback_failure(&evaluator, trial.error.clone(), start, trial.end)
        }
        (false, _) => evaluator.dynamic_callback_failure(trial.error.clone(), start, trial.end),
    };
    let observation = ACTIVE_OBSERVATION.with(|cell| {
        let current = cell.replace(previous);
        current.map(|current| (current.trace, current.dropped_trace_events))
    });
    let shared = trial.constants.iter().find_map(|value| match value {
        PlanValue::Text(value) => Some(value),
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

#[test]
fn evaluator_diagnostic_projection_resource_and_callback_ownership_match_original() {
    let nodes = [PlanNode::Value {
        value: PlanValue::Unit,
    }];
    let constants = [];
    for input in ["", "a", "a?", "(a)", "((雪))?", "a\n"] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for expected in [Cow::Borrowed("期待"), Cow::Owned("所有する期待".into())] {
                    for error in [
                        CallbackError {
                            code: "fixture.error".into(),
                            message: "失敗理由".into(),
                        },
                        CallbackError {
                            code: String::new(),
                            message: String::new(),
                        },
                    ] {
                        for observation in [false, true] {
                            for rollback in [false, true] {
                                for operation in 0..3 {
                                    let trial = DiagnosticTrial {
                                        nodes: &nodes,
                                        constants: &constants,
                                        cursor_limit: None,
                                        operation,
                                        expected: expected.clone(),
                                        error: &error,
                                        end: input.len(),
                                        callbacks: 7,
                                        start,
                                        mode,
                                        outcome: 0,
                                        max_steps: 200,
                                        max_depth: 100,
                                        max_items: 4,
                                        repeated: 0,
                                        observation,
                                        rollback,
                                    };
                                    assert_eq!(run_diagnostic(input,&trial,false),run_diagnostic(input,&trial,true),"{input:?}/{start}/{mode}/{expected:?}/{error:?}/{observation}/{rollback}/{operation}");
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
fn evaluator_real_byte_and_token_coordinates_unexpected_and_callback_flags_are_reached() {
    let nodes = [PlanNode::Value {
        value: PlanValue::Unit,
    }];
    let error = CallbackError {
        code: "fixture.error".into(),
        message: "失敗理由".into(),
    };
    let mut trial = DiagnosticTrial {
        nodes: &nodes,
        constants: &[],
        cursor_limit: None,
        operation: 0,
        expected: Cow::Borrowed("期待"),
        error: &error,
        end: 4,
        callbacks: 7,
        start: 0,
        mode: 0,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
        max_items: 4,
        repeated: 0,
        observation: true,
        rollback: true,
    };
    for (mode, start, unexpected, byte_start, byte_end) in [
        (0, 0, "雪", 0, 3),
        (0, 3, "a", 3, 4),
        (0, 4, "<eof>", 4, 4),
        (1, 0, "0xe9", 0, 1),
        (2, 0, "雪", 0, 3),
        (2, 1, "a", 3, 4),
        (2, 2, "<eof>", 4, 4),
    ] {
        trial.mode = mode;
        trial.start = start;
        let current = run_diagnostic("雪a", &trial, false);
        assert_eq!(current, run_diagnostic("雪a", &trial, true));
        assert_eq!(current[7][0]["unexpected"], unexpected);
        assert_eq!(current[7][0]["primary_span"]["start"], byte_start);
        assert_eq!(current[7][0]["primary_span"]["end"], byte_end);
        assert_eq!(current[9].as_array().unwrap().len(), 0);
        assert_eq!(current[8]["steps"], 0);
    }
    trial.mode = 2;
    trial.start = 1;
    trial.end = 2;
    trial.operation = 1;
    let current = run_diagnostic("雪a", &trial, false);
    assert_eq!(current, run_diagnostic("雪a", &trial, true));
    assert_eq!(current[6], true);
    assert_eq!(current[5], false);
    assert_eq!(current[7][0]["primary_span"]["start"], 3);
    trial.operation = 2;
    let current = run_diagnostic("雪a", &trial, false);
    assert_eq!(current, run_diagnostic("雪a", &trial, true));
    assert_eq!(current[5], true);
    assert_eq!(current[6], false);
    assert_eq!(current[1], 2);
    assert_eq!(
        current[7][0]["primary_span"],
        serde_json::json!({"start":3,"end":4})
    );
    assert_eq!(current[7][0]["message"], "失敗理由");
    assert_eq!(current[7][0]["stage"], "callback");
    assert_eq!(current[7][0]["cause"], "callback");
}
