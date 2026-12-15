use crate::*;

fn before_eval_length_prefixed<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    prefix_width: u8,
    endian: Endianness,
    max_length: u64,
    child: NodeId,
    start: usize,
    depth: usize,
) -> Reply {
    let prefix = evaluator.eval_unsigned(prefix_width, endian, start);
    let length = match prefix.value.as_ref() {
        Some(PlanValue::Int(length)) => *length,
        _ => return prefix,
    };
    let prefix_end = prefix.offset;
    let Ok(length) = u64::try_from(length) else {
        return evaluator.binary_failure("parse.binary.length_overflow", start);
    };
    if length > max_length {
        return evaluator.binary_failure("parse.binary.length_limit_exceeded", start);
    }
    let Ok(length) = usize::try_from(length) else {
        return evaluator.binary_failure("parse.binary.length_overflow", start);
    };
    let Some(body_end) = prefix_end.checked_add(length) else {
        return evaluator.binary_failure("parse.binary.offset_overflow", start);
    };
    if body_end > evaluator.end_cursor() {
        return evaluator.binary_failure("parse.binary.incomplete", prefix_end);
    }
    let previous_limit = evaluator.cursor_limit.replace(body_end);
    let mut child_reply = evaluator.eval(child, prefix_end, depth + 1);
    evaluator.cursor_limit = previous_limit;
    if child_reply.is_success() && child_reply.offset != body_end {
        return evaluator.binary_failure("parse.binary.substream_remaining", child_reply.offset);
    }
    if child_reply.is_success() {
        child_reply.offset = body_end;
        child_reply.consumed = body_end > start;
    }
    child_reply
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
        if self.outcome == 4 {
            panic!("fixture.window.panic");
        }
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

struct WindowTrial<'a> {
    nodes: &'a [PlanNode],
    prefix_width: u8,
    endian: Endianness,
    max_length: u64,
    start: usize,
    mode: u8,
    limit: Option<usize>,
    outcome: u8,
    max_steps: u64,
    max_depth: usize,
}

fn run_window(input: &[u8], trial: &WindowTrial<'_>, legacy: bool) -> serde_json::Value {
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
    let tokens = lexer.tokenize("byte fixture", "");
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
            0 => ExecutionInput::Text(""),
            1 => ExecutionInput::Bytes(input),
            _ => ExecutionInput::tokens(&tokens),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 0,
            callback_count: 7,
            ..ExecutionMetrics::default()
        },
        cursor_limit: trial.limit,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if legacy {
            before_eval_length_prefixed(
                &mut evaluator,
                trial.prefix_width,
                trial.endian,
                trial.max_length,
                NodeId(0),
                start,
                0,
            )
        } else {
            evaluator.eval_length_prefixed(
                trial.prefix_width,
                trial.endian,
                trial.max_length,
                NodeId(0),
                start,
                0,
            )
        }
    }));
    let reply = match reply {
        Ok(reply) => serde_json::json!([
            reply.value,
            reply.offset,
            reply.consumed,
            reply.committed,
            reply.recovered,
            reply.callback_failed,
            reply.resource_limited,
            reply.diagnostics
        ]),
        Err(payload) => {
            assert_eq!(trial.outcome, 4);
            serde_json::json!({ "panic": panic_message(payload) })
        }
    };
    serde_json::json!([
        reply,
        evaluator.cursor_limit,
        evaluator.metrics,
        evaluator.host.calls,
        format!("{:?}", evaluator.layout),
        evaluator.layout_rollback_required
    ])
}
fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).into()
    } else {
        panic!("未知panic payload")
    }
}

#[test]
fn length_prefixed_stages_match_original_windows_refusals_callbacks_and_restore() {
    let callback = CallbackRef::Named {
        symbol: "fixture.window".into(),
        input: ValueKind::Int,
        output: ValueKind::Int,
    };
    let variants = vec![
        vec![PlanNode::TakeBytes { length: 0 }],
        vec![PlanNode::TakeBytes { length: 1 }],
        vec![PlanNode::RemainingBytes],
        vec![PlanNode::Eof],
        vec![
            PlanNode::Then {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::ByteAny,
            PlanNode::Eof,
        ],
        vec![
            PlanNode::Map {
                child: NodeId(1),
                callback,
            },
            PlanNode::ByteAny,
        ],
        vec![
            PlanNode::LengthPrefixed {
                prefix_width: 1,
                endian: Endianness::Big,
                max_length: 20,
                child: NodeId(1),
            },
            PlanNode::TakeBytes { length: 1 },
        ],
    ];
    for input in [
        vec![],
        vec![0],
        vec![1, 42],
        vec![2, 1, 42],
        vec![2, 42],
        vec![255; 8],
        vec![0, 1, 42],
        vec![3, 1, 42, 1],
    ] {
        for start in 0..=input.len() {
            for mode in 0..3 {
                for prefix_width in [1, 2, 8] {
                    for endian in [Endianness::Big, Endianness::Little] {
                        for (max_length, max_steps, max_depth) in
                            [(20, 200, 100), (0, 200, 100), (20, 0, 100), (20, 200, 0)]
                        {
                            for limit in [None, Some(start), Some(input.len().saturating_sub(1))] {
                                for outcome in 0..4 {
                                    for nodes in &variants {
                                        let trial = WindowTrial {
                                            nodes,
                                            prefix_width,
                                            endian,
                                            max_length,
                                            start,
                                            mode,
                                            limit,
                                            outcome,
                                            max_steps,
                                            max_depth,
                                        };
                                        assert_eq!(run_window(&input, &trial, false), run_window(&input, &trial, true), "{input:?}/{start}/{mode}/{prefix_width}/{endian:?}/{max_length}/{max_steps}/{max_depth}/{limit:?}/{outcome}/{nodes:?}");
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
fn nested_window_success_and_callback_panic_keep_original_limit_lifetime() {
    let nested = [
        PlanNode::LengthPrefixed {
            prefix_width: 1,
            endian: Endianness::Big,
            max_length: 20,
            child: NodeId(1),
        },
        PlanNode::TakeBytes { length: 1 },
    ];
    let trial = WindowTrial {
        nodes: &nested,
        prefix_width: 1,
        endian: Endianness::Big,
        max_length: 20,
        start: 0,
        mode: 1,
        limit: None,
        outcome: 0,
        max_steps: 200,
        max_depth: 100,
    };
    let current = run_window(&[2, 1, 42], &trial, false);
    assert_eq!(current, run_window(&[2, 1, 42], &trial, true));
    assert!(!current[0][0].is_null());
    assert!(current[1].is_null());
    let panic_child = [
        PlanNode::Map {
            child: NodeId(1),
            callback: CallbackRef::Named {
                symbol: "fixture.window".into(),
                input: ValueKind::Int,
                output: ValueKind::Int,
            },
        },
        PlanNode::ByteAny,
    ];
    let trial = WindowTrial {
        nodes: &panic_child,
        outcome: 4,
        ..trial
    };
    let current = run_window(&[1, 42], &trial, false);
    assert_eq!(current, run_window(&[1, 42], &trial, true));
    assert_eq!(current[0]["panic"], "fixture.window.panic");
    assert_eq!(current[1], 2);
}

#[test]
fn pure_window_bounds_preserve_conversion_limit_and_offset_refusal_priority() {
    assert_eq!(
        super::bounded_body_end(-1, 0, usize::MAX),
        Err("parse.binary.length_overflow")
    );
    assert_eq!(
        super::bounded_body_end(1, 0, usize::MAX),
        Err("parse.binary.length_limit_exceeded")
    );
    assert_eq!(
        super::bounded_body_end(1, 1, usize::MAX),
        Err("parse.binary.offset_overflow")
    );
    assert_eq!(super::bounded_body_end(0, 0, usize::MAX), Ok(usize::MAX));
}
