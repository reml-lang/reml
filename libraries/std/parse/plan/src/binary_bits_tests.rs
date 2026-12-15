use crate::*;

fn before_bit_at(bytes: &[u8], bit: usize, order: BitOrder) -> u8 {
    let byte = bytes[bit / 8];
    let shift = match order {
        BitOrder::MsbFirst => 7 - (bit % 8),
        BitOrder::LsbFirst => bit % 8,
    };
    (byte >> shift) & 1
}

fn before_eval_bit_fields<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    widths: &[u8],
    order: BitOrder,
    require_zero_padding: bool,
    start: usize,
) -> Reply {
    let total_bits = widths
        .iter()
        .map(|width| usize::from(*width))
        .sum::<usize>();
    let byte_len = total_bits.div_ceil(8);
    let Some(end) = start.checked_add(byte_len) else {
        return evaluator.binary_failure("parse.binary.offset_overflow", start);
    };
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if end > evaluator.end_cursor() {
        return evaluator.binary_failure("parse.binary.incomplete", start);
    }
    let input = &bytes[start..end];
    if require_zero_padding
        && (total_bits..byte_len * 8).any(|bit| before_bit_at(input, bit, order) != 0)
    {
        return evaluator.binary_failure("parse.binary.non_zero_padding", start);
    }
    let mut cursor = 0usize;
    let mut values = Vec::with_capacity(widths.len());
    for width in widths {
        let mut value = 0i64;
        for _ in 0..*width {
            value = (value << 1) | i64::from(before_bit_at(input, cursor, order));
            cursor += 1;
        }
        values.push(PlanValue::Int(value));
    }
    Reply::success(PlanValue::List(values), start, end)
}

fn before_eval_bit_pattern<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    pattern: &[u8],
    width: u8,
    order: BitOrder,
    start: usize,
) -> Reply {
    let byte_len = usize::from(width).div_ceil(8);
    let Some(end) = start.checked_add(byte_len) else {
        return evaluator.binary_failure("parse.binary.offset_overflow", start);
    };
    let ExecutionInput::Bytes(bytes) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if end > evaluator.end_cursor() {
        return evaluator.binary_failure("parse.binary.incomplete", start);
    }
    let input = &bytes[start..end];
    if (0..usize::from(width))
        .any(|bit| before_bit_at(input, bit, order) != before_bit_at(pattern, bit, order))
    {
        return evaluator.binary_failure("parse.binary.bit_pattern_mismatch", start);
    }
    Reply::success(PlanValue::Unit, start, end)
}

fn run_binary_bits(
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
        (
            false,
            PlanNode::BitFields {
                widths,
                order,
                require_zero_padding,
            },
        ) => evaluator.eval_bit_fields(widths, *order, *require_zero_padding, start),
        (
            true,
            PlanNode::BitFields {
                widths,
                order,
                require_zero_padding,
            },
        ) => before_eval_bit_fields(&evaluator, widths, *order, *require_zero_padding, start),
        (
            false,
            PlanNode::BitPattern {
                bytes,
                width,
                order,
            },
        ) => evaluator.eval_bit_pattern(bytes, *width, *order, start),
        (
            true,
            PlanNode::BitPattern {
                bytes,
                width,
                order,
            },
        ) => before_eval_bit_pattern(&evaluator, bytes, *width, *order, start),
        _ => unreachable!("bit fixture"),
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
fn bit_fields_patterns_padding_and_cursors_match_original_for_both_orders() {
    let mut nodes = Vec::new();
    for order in [BitOrder::MsbFirst, BitOrder::LsbFirst] {
        for widths in [
            vec![],
            vec![0],
            vec![1],
            vec![2],
            vec![7],
            vec![8],
            vec![63],
            vec![1, 3, 4],
            vec![3, 6, 7],
        ] {
            for require_zero_padding in [false, true] {
                nodes.push(PlanNode::BitFields {
                    widths: widths.clone(),
                    order,
                    require_zero_padding,
                });
            }
        }
        for width in [0, 1, 7, 8, 9, 16, 63] {
            for value in [0, 255] {
                nodes.push(PlanNode::BitPattern {
                    bytes: vec![value; usize::from(width).div_ceil(8)],
                    width,
                    order,
                });
            }
        }
    }
    for input in [
        vec![],
        vec![0],
        vec![255],
        vec![170],
        vec![85],
        vec![170, 85],
        vec![0; 8],
        vec![255; 8],
        vec![170, 85, 0, 255, 1, 2, 3, 4, 5],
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
                            run_binary_bits(&input, node, start, mode, limit, false),
                            run_binary_bits(&input, node, start, mode, limit, true),
                            "{input:?}/{node:?}/{start}/{mode}/{limit:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn malformed_private_bit_parameters_keep_old_panic_and_truncation() {
    for order in [BitOrder::MsbFirst, BitOrder::LsbFirst] {
        let nodes = [
            PlanNode::BitPattern {
                bytes: vec![0],
                width: 9,
                order,
            },
            PlanNode::BitFields {
                widths: vec![255],
                order,
                require_zero_padding: false,
            },
        ];
        for node in nodes {
            let expected_panic = matches!(&node, PlanNode::BitPattern { .. });
            let actual = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_binary_bits(&[0; 32], &node, 0, 1, None, false)
            }));
            let old = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_binary_bits(&[0; 32], &node, 0, 1, None, true)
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
                _ => panic!("private bit境界が変わった"),
            }
        }
    }
}
