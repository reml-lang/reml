use crate::*;

fn before_binary_failure<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    code: &str,
    offset: usize,
) -> Reply {
    let mut diagnostic = evaluator.diagnostic("binary input", offset);
    diagnostic.code = Cow::Owned(code.to_owned());
    diagnostic.cause = if code.ends_with("limit_exceeded") {
        DiagnosticCause::Resource
    } else {
        DiagnosticCause::Syntactic
    };
    diagnostic.stage = Some("binary".into());
    let mut reply = Reply::failure(diagnostic, offset, offset);
    reply.resource_limited = code.ends_with("limit_exceeded");
    reply
}

fn before_eval_byte_range<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    min: u8,
    max: u8,
    expected: impl Into<String>,
    start: usize,
) -> Reply {
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if start >= evaluator.end_cursor() {
        return before_binary_failure(evaluator, "parse.binary.incomplete", start);
    }
    let byte = bytes[start];
    if (min..=max).contains(&byte) {
        Reply::success(PlanValue::Int(i64::from(byte)), start, start + 1)
    } else {
        Reply::failure(
            evaluator.diagnostic(Cow::Owned(expected.into()), start),
            start,
            start,
        )
    }
}

fn before_eval_magic<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    expected: &[u8],
    start: usize,
) -> Reply {
    let Some(end) = start.checked_add(expected.len()) else {
        return before_binary_failure(evaluator, "parse.binary.offset_overflow", start);
    };
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if end > evaluator.end_cursor() {
        return before_binary_failure(evaluator, "parse.binary.incomplete", start);
    }
    if bytes[start..end] != *expected {
        return before_binary_failure(evaluator, "parse.binary.magic_mismatch", start);
    }
    Reply::success(PlanValue::Bytes(expected.to_vec()), start, end)
}

fn before_eval_take_bytes<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    length: &u32,
    start: usize,
) -> Reply {
    let length = *length as usize;
    let Some(end) = start.checked_add(length) else {
        return before_binary_failure(evaluator, "parse.binary.offset_overflow", start);
    };
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if end > evaluator.end_cursor() {
        before_binary_failure(evaluator, "parse.binary.incomplete", start)
    } else {
        Reply::success(PlanValue::Bytes(bytes[start..end].to_vec()), start, end)
    }
}

fn before_eval_remaining_bytes<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    start: usize,
) -> Reply {
    Reply::success(
        PlanValue::Int(evaluator.end_cursor().saturating_sub(start) as i64),
        start,
        start,
    )
}

fn run_binary_leaf(
    input: &[u8],
    node: &PlanNode,
    start: usize,
    mode: u8,
    limit: Option<usize>,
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
    let tokens = lexer.tokenize("byte fixture", "");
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
            0 => ExecutionInput::Text(""),
            1 => ExecutionInput::Bytes(input),
            _ => ExecutionInput::tokens(&tokens),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 7,
            callback_count: 7,
            ..ExecutionMetrics::default()
        },
        cursor_limit: limit,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = match (legacy, node) {
        (false, PlanNode::ByteAny) => evaluator.eval_byte_range(0, u8::MAX, "byte", start),
        (true, PlanNode::ByteAny) => before_eval_byte_range(&evaluator, 0, u8::MAX, "byte", start),
        (false, PlanNode::ByteLiteral { byte }) => {
            evaluator.eval_byte_range(*byte, *byte, format!("byte 0x{byte:02x}"), start)
        }
        (true, PlanNode::ByteLiteral { byte }) => before_eval_byte_range(
            &evaluator,
            *byte,
            *byte,
            format!("byte 0x{byte:02x}"),
            start,
        ),
        (false, PlanNode::ByteRange { min, max }) => {
            evaluator.eval_byte_range(*min, *max, format!("byte 0x{min:02x}..0x{max:02x}"), start)
        }
        (true, PlanNode::ByteRange { min, max }) => before_eval_byte_range(
            &evaluator,
            *min,
            *max,
            format!("byte 0x{min:02x}..0x{max:02x}"),
            start,
        ),
        (false, PlanNode::TakeBytes { length }) => evaluator.eval_take_bytes(*length, start),
        (true, PlanNode::TakeBytes { length }) => before_eval_take_bytes(&evaluator, length, start),
        (false, PlanNode::RemainingBytes) => evaluator.eval_remaining_bytes(start),
        (true, PlanNode::RemainingBytes) => before_eval_remaining_bytes(&evaluator, start),
        (false, PlanNode::Magic { bytes }) => evaluator.eval_magic(bytes, start),
        (true, PlanNode::Magic { bytes }) => before_eval_magic(&evaluator, bytes, start),
        _ => unreachable!("byte fixture"),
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
        format!("{:?}", evaluator.layout),
        evaluator.layout_rollback_required
    ])
}

#[test]
fn byte_leaves_match_original_boundaries_refusal_priority_and_owned_values() {
    let mut nodes = vec![PlanNode::ByteAny, PlanNode::RemainingBytes];
    for byte in [0, 1, 127, 128, 255] {
        nodes.push(PlanNode::ByteLiteral { byte });
    }
    for (min, max) in [(0, 255), (0, 127), (128, 255), (255, 0), (1, 1)] {
        nodes.push(PlanNode::ByteRange { min, max });
    }
    for length in [0, 1, 2, 4, u32::MAX] {
        nodes.push(PlanNode::TakeBytes { length });
    }
    for bytes in [
        vec![],
        vec![0],
        vec![1, 127],
        vec![128, 255],
        vec![0, 1, 2, 3, 4],
    ] {
        nodes.push(PlanNode::Magic { bytes });
    }
    for input in [
        vec![],
        vec![0],
        vec![1, 127],
        vec![128, 255],
        (0..=255).collect(),
    ] {
        for start in 0..=input.len() {
            for mode in 0..3 {
                for limit in [
                    None,
                    Some(0),
                    Some(start),
                    Some(input.len().saturating_sub(1)),
                    Some(usize::MAX),
                ] {
                    for node in &nodes {
                        assert_eq!(
                            run_binary_leaf(&input, node, start, mode, limit, false),
                            run_binary_leaf(&input, node, start, mode, limit, true),
                            "{input:?}/{node:?}/{start}/{mode}/{limit:?}"
                        );
                    }
                }
            }
        }
    }
    // Outside the public entry point, the old `next_cursor` overflows at `usize::MAX` and panics only with default debug checks.
    for node in [
        PlanNode::TakeBytes { length: 1 },
        PlanNode::Magic { bytes: vec![0] },
    ] {
        for mode in 0..3 {
            let actual = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_binary_leaf(&[], &node, usize::MAX, mode, None, false)
            }));
            let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_binary_leaf(&[], &node, usize::MAX, mode, None, true)
            }));
            match (actual, old) {
                (Ok(actual), Ok(old)) => {
                    assert!(mode == 0 || !cfg!(debug_assertions));
                    assert_eq!(actual, old);
                }
                (Err(actual), Err(old)) => {
                    assert!(mode != 0 && cfg!(debug_assertions));
                    assert_eq!(panic_message(actual), panic_message(old));
                }
                _ => panic!("private offset panic境界が変わった"),
            }
        }
    }
}

#[test]
fn binary_failure_projection_matches_original_codes_causes_and_stage() {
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
        input: ExecutionInput::Bytes(&[0, 128, 255]),
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics::default(),
        cursor_limit: None,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    for code in [
        "",
        "parse.binary.incomplete",
        "parse.binary.length_limit_exceeded",
        "prefix_limit_exceeded",
        "limit_exceeded_suffix",
        "parse.binary.offset_overflow",
    ] {
        for offset in [0, 1, 3, usize::MAX - 1] {
            let actual = evaluator.binary_failure(code, offset);
            let old = before_binary_failure(&evaluator, code, offset);
            assert_eq!(format!("{actual:?}"), format!("{old:?}"));
        }
    }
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
