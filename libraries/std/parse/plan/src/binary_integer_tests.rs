use crate::*;

fn before_eval_unsigned<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    width: u8,
    endian: Endianness,
    start: usize,
) -> Reply {
    let (value, end) = match before_read_unsigned_u64(evaluator, width, endian, start) {
        Ok(value) => value,
        Err(reply) => return reply,
    };
    if value > i64::MAX as u64 {
        return evaluator.binary_failure("parse.binary.integer_overflow", start);
    }
    Reply::success(PlanValue::Int(value as i64), start, end)
}

fn before_read_unsigned_u64<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    width: u8,
    endian: Endianness,
    start: usize,
) -> Result<(u64, usize), Reply> {
    let width = usize::from(width);
    let Some(end) = start.checked_add(width) else {
        return Err(evaluator.binary_failure("parse.binary.offset_overflow", start));
    };
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return Err(evaluator.resource("parse.plan.input_kind_mismatch", start));
    };
    if end > evaluator.end_cursor() {
        return Err(evaluator.binary_failure("parse.binary.incomplete", start));
    }
    let mut value = 0u64;
    match endian {
        Endianness::Big => {
            for byte in &bytes[start..end] {
                value = (value << 8) | u64::from(*byte);
            }
        }
        Endianness::Little => {
            for (shift, byte) in bytes[start..end].iter().enumerate() {
                value |= u64::from(*byte) << (shift * 8);
            }
        }
    }
    Ok((value, end))
}

fn before_eval_signed<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    width: u8,
    endian: Endianness,
    start: usize,
) -> Reply {
    let (value, end) = match before_read_unsigned_u64(evaluator, width, endian, start) {
        Ok(value) => value,
        Err(reply) => return reply,
    };
    let bits = u32::from(width) * 8;
    let signed = if bits == 64 {
        value as i64
    } else {
        let shift = 64 - bits;
        ((value << shift) as i64) >> shift
    };
    Reply::success(PlanValue::Int(signed), start, end)
}

fn before_eval_unsigned_wide<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    width: u8,
    endian: Endianness,
    start: usize,
) -> Reply {
    let (value, end) = match before_read_unsigned_u64(evaluator, width, endian, start) {
        Ok(value) => value,
        Err(reply) => return reply,
    };
    Reply::success(before_binary_uint_value(value), start, end)
}

fn before_binary_uint_value(value: u64) -> PlanValue {
    let mut bytes = value.to_be_bytes().to_vec();
    if value == 0 {
        bytes = vec![0];
    } else {
        let first = bytes.iter().position(|byte| *byte != 0).unwrap_or(7);
        bytes.drain(..first);
    }
    let bit_width = if value == 0 {
        0
    } else {
        64 - i64::from(value.leading_zeros())
    };
    PlanValue::Record(BTreeMap::from([
        ("bit_width".into(), PlanValue::Int(bit_width)),
        ("bytes_be".into(), PlanValue::Bytes(bytes)),
    ]))
}

fn run_binary_integer(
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
        (false, PlanNode::Unsigned { width, endian }) => {
            evaluator.eval_unsigned(*width, *endian, start)
        }
        (true, PlanNode::Unsigned { width, endian }) => {
            before_eval_unsigned(&evaluator, *width, *endian, start)
        }
        (false, PlanNode::Signed { width, endian }) => {
            evaluator.eval_signed(*width, *endian, start)
        }
        (true, PlanNode::Signed { width, endian }) => {
            before_eval_signed(&evaluator, *width, *endian, start)
        }
        (false, PlanNode::UnsignedWide { width, endian }) => {
            evaluator.eval_unsigned_wide(*width, *endian, start)
        }
        (true, PlanNode::UnsignedWide { width, endian }) => {
            before_eval_unsigned_wide(&evaluator, *width, *endian, start)
        }
        _ => unreachable!("整数fixture"),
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
fn binary_integer_stages_match_original_endian_sign_overflow_and_cursor_limits() {
    let mut nodes = Vec::new();
    for width in [1, 2, 4, 8] {
        for endian in [Endianness::Big, Endianness::Little] {
            nodes.extend([
                PlanNode::Unsigned { width, endian },
                PlanNode::Signed { width, endian },
                PlanNode::UnsignedWide { width, endian },
            ]);
        }
    }
    for input in [
        vec![],
        vec![0],
        vec![127],
        vec![128],
        vec![255],
        vec![0; 8],
        vec![255; 8],
        vec![0, 128, 255, 1, 2, 3, 4, 5, 6, 7, 8],
        vec![128, 0, 0, 0, 0, 0, 0, 0],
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
                            run_binary_integer(&input, node, start, mode, limit, false),
                            run_binary_integer(&input, node, start, mode, limit, true),
                            "{input:?}/{node:?}/{start}/{mode}/{limit:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn invalid_private_integer_widths_keep_original_panic_and_truncation_boundaries() {
    let input = [255; 16];
    for width in [0, 9] {
        for endian in [Endianness::Big, Endianness::Little] {
            for node in [
                PlanNode::Unsigned { width, endian },
                PlanNode::Signed { width, endian },
                PlanNode::UnsignedWide { width, endian },
            ] {
                let expected_panic = cfg!(debug_assertions)
                    && ((width == 0 && matches!(&node, PlanNode::Signed { .. }))
                        || (width == 9
                            && (endian == Endianness::Little
                                || matches!(&node, PlanNode::Signed { .. }))));
                let actual = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_binary_integer(&input, &node, 0, 1, None, false)
                }));
                let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_binary_integer(&input, &node, 0, 1, None, true)
                }));
                match (actual, old) {
                    (Ok(actual), Ok(old)) => {
                        assert!(!expected_panic);
                        assert_eq!(actual, old);
                    }
                    (Err(actual), Err(old)) => {
                        assert!(expected_panic);
                        assert_eq!(panic_message(actual), panic_message(old));
                    }
                    _ => panic!("private widthの挙動が変わった"),
                }
            }
        }
    }
}

#[test]
fn canonical_unsigned_record_projection_matches_original_without_host_dependency() {
    for value in [
        0,
        1,
        127,
        128,
        255,
        256,
        u32::MAX as u64,
        1 << 32,
        1 << 63,
        u64::MAX,
    ] {
        assert_eq!(
            super::binary_uint_value(value),
            before_binary_uint_value(value)
        );
    }
}
