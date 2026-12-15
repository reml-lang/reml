use crate::binary_integer::binary_uint_value;
use crate::*;

fn before_decode_varint<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    max_bytes: u8,
    start: usize,
) -> Result<(u64, usize), Reply> {
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return Err(evaluator.resource("parse.plan.input_kind_mismatch", start));
    };
    let mut value = 0u64;
    for index in 0..usize::from(max_bytes) {
        let Some(offset) = start.checked_add(index) else {
            return Err(evaluator.binary_failure("parse.binary.offset_overflow", start));
        };
        if offset >= evaluator.end_cursor() {
            return Err(evaluator.binary_failure("parse.binary.varint_incomplete", offset));
        }
        let byte = bytes[offset];
        let payload = byte & 0x7f;
        if index == 9 && payload > 1 {
            return Err(evaluator.binary_failure("parse.binary.varint_overflow", offset));
        }
        value |= u64::from(payload) << (index * 7);
        if byte & 0x80 == 0 {
            if index > 0 && payload == 0 {
                return Err(evaluator.binary_failure("parse.binary.varint_non_canonical", offset));
            }
            return Ok((value, offset + 1));
        }
    }
    Err(evaluator.binary_failure(
        "parse.binary.varint_too_long",
        start + usize::from(max_bytes) - 1,
    ))
}

fn before_eval_varint<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    max_bytes: u8,
    output: VarintOutput,
    start: usize,
) -> Reply {
    let (value, end) = match before_decode_varint(evaluator, max_bytes, start) {
        Ok(value) => value,
        Err(reply) => return reply,
    };
    match output {
        VarintOutput::Int if value <= i64::MAX as u64 => {
            Reply::success(PlanValue::Int(value as i64), start, end)
        }
        VarintOutput::Int => evaluator.binary_failure("parse.binary.integer_overflow", start),
        VarintOutput::Wide => Reply::success(binary_uint_value(value), start, end),
    }
}

fn before_eval_zig_zag<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    max_bytes: u8,
    start: usize,
) -> Reply {
    let (value, end) = match before_decode_varint(evaluator, max_bytes, start) {
        Ok(value) => value,
        Err(reply) => return reply,
    };
    let signed = ((value >> 1) as i64) ^ -((value & 1) as i64);
    Reply::success(PlanValue::Int(signed), start, end)
}

fn run_binary_varint(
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
        (false, PlanNode::Varint { max_bytes, output }) => {
            evaluator.eval_varint(*max_bytes, *output, start)
        }
        (true, PlanNode::Varint { max_bytes, output }) => {
            before_eval_varint(&evaluator, *max_bytes, *output, start)
        }
        (false, PlanNode::ZigZag { max_bytes }) => evaluator.eval_zig_zag(*max_bytes, start),
        (true, PlanNode::ZigZag { max_bytes }) => {
            before_eval_zig_zag(&evaluator, *max_bytes, start)
        }
        _ => unreachable!("varint fixture"),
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
fn varint_and_zigzag_stages_match_original_canonical_overflow_incomplete_and_limits() {
    let mut nodes = Vec::new();
    for max_bytes in [1, 2, 5, 10] {
        for output in [VarintOutput::Int, VarintOutput::Wide] {
            nodes.push(PlanNode::Varint { max_bytes, output });
        }
        nodes.push(PlanNode::ZigZag { max_bytes });
    }
    let mut maximum = vec![255; 9];
    maximum.push(1);
    let mut overflow = vec![255; 9];
    overflow.push(2);
    let mut noncanonical = vec![128; 9];
    noncanonical.push(0);
    for input in [
        vec![],
        vec![0],
        vec![1],
        vec![127],
        vec![128],
        vec![255],
        vec![129, 1],
        vec![128, 0],
        vec![255, 127],
        maximum,
        overflow,
        noncanonical,
        vec![128; 10],
        vec![128; 11],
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
                            run_binary_varint(&input, node, start, mode, limit, false),
                            run_binary_varint(&input, node, start, mode, limit, true),
                            "{input:?}/{node:?}/{start}/{mode}/{limit:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn invalid_private_varint_lengths_keep_original_panic_and_failure_boundaries() {
    for max_bytes in [0, 11] {
        for start in [0, 1] {
            for node in [
                PlanNode::Varint {
                    max_bytes,
                    output: VarintOutput::Int,
                },
                PlanNode::Varint {
                    max_bytes,
                    output: VarintOutput::Wide,
                },
                PlanNode::ZigZag { max_bytes },
            ] {
                let expected_panic =
                    cfg!(debug_assertions) && (max_bytes == 11 || (max_bytes == 0 && start == 0));
                let actual = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_binary_varint(&[128; 16], &node, start, 1, None, false)
                }));
                let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run_binary_varint(&[128; 16], &node, start, 1, None, true)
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
                    _ => panic!("private varint長さの境界が変わった"),
                }
            }
        }
    }
}
