use crate::*;

fn before_eval_crc32<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    payload_length: u32,
    endian: Endianness,
    start: usize,
) -> Reply {
    let payload_length = payload_length as usize;
    let Some(payload_end) = start.checked_add(payload_length) else {
        return evaluator.binary_failure("parse.binary.offset_overflow", start);
    };
    let Some(end) = payload_end.checked_add(4) else {
        return evaluator.binary_failure("parse.binary.offset_overflow", start);
    };
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if end > evaluator.end_cursor() {
        return evaluator.binary_failure("parse.binary.incomplete", payload_end);
    }
    let mut crc = 0xffff_ffffu32;
    for byte in &bytes[start..payload_end] {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc = !crc;
    let expected = match endian {
        Endianness::Big => u32::from_be_bytes(bytes[payload_end..end].try_into().unwrap()),
        Endianness::Little => u32::from_le_bytes(bytes[payload_end..end].try_into().unwrap()),
    };
    if crc != expected {
        return evaluator.binary_failure("parse.binary.checksum_mismatch", payload_end);
    }
    Reply::success(
        PlanValue::Bytes(bytes[start..payload_end].to_vec()),
        start,
        end,
    )
}

fn run_binary_crc(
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
    let PlanNode::Crc32 {
        payload_length,
        endian,
    } = node
    else {
        unreachable!("CRC fixture");
    };
    let reply = if legacy {
        before_eval_crc32(&evaluator, *payload_length, *endian, start)
    } else {
        evaluator.eval_crc32(*payload_length, *endian, start)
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
fn crc32_stages_match_original_endian_payload_incomplete_checksum_and_limits() {
    let mut inputs = vec![vec![], vec![0], vec![0; 4], vec![255; 4], vec![0; 8]];
    // Fixed standard test vector. Its checksum generator is independent of the implementation under test.
    for (payload, crc) in [
        (b"".as_slice(), 0u32),
        (b"123456789".as_slice(), 0xcbf43926u32),
    ] {
        for endian in [Endianness::Big, Endianness::Little] {
            let mut bytes = payload.to_vec();
            bytes.extend(match endian {
                Endianness::Big => crc.to_be_bytes(),
                Endianness::Little => crc.to_le_bytes(),
            });
            let node = PlanNode::Crc32 {
                payload_length: payload.len() as u32,
                endian,
            };
            let current = run_binary_crc(&bytes, &node, 0, 1, None, false);
            let old = run_binary_crc(&bytes, &node, 0, 1, None, true);
            assert_eq!(current, old);
            assert!(!current[0].is_null());
            inputs.push(bytes.clone());
            *bytes.last_mut().unwrap() ^= 1;
            inputs.push(bytes);
        }
    }
    for input in inputs {
        for start in 0..=input.len() {
            for mode in 0..3 {
                for limit in [
                    None,
                    Some(0),
                    Some(start),
                    Some(input.len().saturating_sub(1)),
                    Some(usize::MAX),
                ] {
                    for payload_length in [0, 1, 3, 9, u32::MAX] {
                        for endian in [Endianness::Big, Endianness::Little] {
                            let node = PlanNode::Crc32 {
                                payload_length,
                                endian,
                            };
                            assert_eq!(
                                run_binary_crc(&input, &node, start, mode, limit, false),
                                run_binary_crc(&input, &node, start, mode, limit, true),
                                "{input:?}/{node:?}/{start}/{mode}/{limit:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn crc32_private_offset_overflow_keeps_original_panic_boundary() {
    for start in [usize::MAX - 3, usize::MAX] {
        let node = PlanNode::Crc32 {
            payload_length: 1,
            endian: Endianness::Big,
        };
        for mode in 0..3 {
            let actual = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_binary_crc(&[], &node, start, mode, None, false)
            }));
            let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_binary_crc(&[], &node, start, mode, None, true)
            }));
            match (actual, old) {
                (Ok(actual), Ok(old)) => assert_eq!(actual, old),
                (Err(actual), Err(old)) => assert_eq!(panic_message(actual), panic_message(old)),
                _ => panic!("private CRC offsetが変わった"),
            }
        }
    }
}
