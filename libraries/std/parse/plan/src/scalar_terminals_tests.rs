use crate::literal_scan::{
    parse_char_literal_at, parse_string_literal_at, scan_ascii_digits, scan_float_end,
    LiteralFailure,
};
use crate::*;

fn before_eval_float<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    match scan_float_end(input, start) {
        Some(end) => Reply::success(PlanValue::Text(input[start..end].into()), start, end),
        None => Reply::failure(
            evaluator.diagnostic("floating-point literal", start),
            start,
            start,
        ),
    }
}

fn before_eval_integer_auto<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let bytes = input.as_bytes();
    let (radix, digits_start) = match bytes.get(start..start.saturating_add(2)) {
        Some([b'0', b'x' | b'X']) => (16_u8, start + 2),
        Some([b'0', b'o' | b'O']) => (8_u8, start + 2),
        Some([b'0', b'b' | b'B']) => (2_u8, start + 2),
        _ => (10_u8, start),
    };
    let (end, digits) = scan_ascii_digits(bytes, digits_start, radix);
    if digits == 0 {
        Reply::failure(evaluator.diagnostic("integer literal", start), start, start)
    } else {
        Reply::success(
            PlanValue::Tuple(vec![
                PlanValue::Int(i64::from(radix)),
                PlanValue::Text(input[digits_start..end].into()),
            ]),
            start,
            end,
        )
    }
}

fn before_eval_string_literal<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    kind: &StringLiteralKind,
    start: usize,
) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    match parse_string_literal_at(input, start, kind) {
        Ok((value, end)) => Reply::success(PlanValue::Text(value.into()), start, end),
        Err(failure) => before_literal_failure(evaluator, failure, start),
    }
}

fn before_eval_char_literal<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    match parse_char_literal_at(input, start) {
        Ok((value, end)) => Reply::success(PlanValue::Char(value), start, end),
        Err(failure) => before_literal_failure(evaluator, failure, start),
    }
}

fn before_eval_integer<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    radix: u8,
    output: IntegerOutput,
    start: usize,
) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let bytes = input.as_bytes();
    let mut end = start;
    while end < bytes.len() && (bytes[end] as char).is_digit(u32::from(radix)) {
        end += 1;
    }
    if end == start {
        return Reply::failure(evaluator.diagnostic("integer", start), start, start);
    }
    if output == IntegerOutput::Text {
        return Reply::success(PlanValue::Text(input[start..end].into()), start, end);
    }
    match i64::from_str_radix(&input[start..end], u32::from(radix)) {
        Ok(value) => Reply::success(PlanValue::Int(value), start, end),
        Err(_) => Reply::failure(
            PlanDiagnostic {
                code: "parse.integer.out_of_range".into(),
                message: None,
                severity: DiagnosticSeverity::Error,
                cause: DiagnosticCause::Syntactic,
                unexpected: Some(input[start..end].into()),
                expected: SmallVec::new(),
                context: SmallVec::new(),
                secondary_spans: Vec::new(),
                primary_span: Some(ByteSpan { start, end }),
                action: None,
                stage: None,
                notes: Vec::new(),
                extensions: BTreeMap::new(),
                fix: None,
            },
            start,
            end,
        ),
    }
}

fn before_literal_failure<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    failure: LiteralFailure,
    start: usize,
) -> Reply {
    let mut diagnostic = evaluator.diagnostic(failure.expected, failure.offset);
    diagnostic.code = failure.code.into();
    diagnostic.cause = DiagnosticCause::Lexical;
    diagnostic.stage = Some("literal".into());
    if failure.code.ends_with("_unterminated") {
        diagnostic.primary_span = Some(ByteSpan {
            start: evaluator.input.byte_offset(start),
            end: evaluator.input.byte_offset(failure.offset),
        });
        Reply::failure(diagnostic, start, start)
    } else {
        Reply::failure(diagnostic, start, failure.offset)
    }
}

fn run(
    input: &str,
    node: &PlanNode,
    start: usize,
    cursor_limit: Option<usize>,
    bytes: bool,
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
        input: if bytes {
            ExecutionInput::Bytes(input.as_bytes())
        } else {
            ExecutionInput::Text(input)
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics::default(),
        cursor_limit,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = match (legacy, node) {
        (false, PlanNode::Integer { radix, output }) => {
            evaluator.eval_integer(*radix, *output, start)
        }
        (true, PlanNode::Integer { radix, output }) => {
            before_eval_integer(&evaluator, *radix, *output, start)
        }
        (false, PlanNode::Float) => evaluator.eval_float(start),
        (true, PlanNode::Float) => before_eval_float(&evaluator, start),
        (false, PlanNode::IntegerAuto) => evaluator.eval_integer_auto(start),
        (true, PlanNode::IntegerAuto) => before_eval_integer_auto(&evaluator, start),
        (false, PlanNode::StringLiteral { kind }) => evaluator.eval_string_literal(kind, start),
        (true, PlanNode::StringLiteral { kind }) => {
            before_eval_string_literal(&evaluator, kind, start)
        }
        (false, PlanNode::CharLiteral) => evaluator.eval_char_literal(start),
        (true, PlanNode::CharLiteral) => before_eval_char_literal(&evaluator, start),
        _ => unreachable!("scalar fixtureだけを使用する"),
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
fn scalar_values_refusals_offsets_and_lexical_spans_match_original() {
    let mut nodes = vec![
        PlanNode::Float,
        PlanNode::IntegerAuto,
        PlanNode::CharLiteral,
    ];
    for radix in [2, 10, 16, 36] {
        for output in [IntegerOutput::Int, IntegerOutput::Text] {
            nodes.push(PlanNode::Integer { radix, output });
        }
    }
    for kind in [
        StringLiteralKind::Escaped,
        StringLiteralKind::Raw { hashes: 0 },
        StringLiteralKind::Raw { hashes: 1 },
        StringLiteralKind::Multiline { dedent: false },
        StringLiteralKind::Multiline { dedent: true },
    ] {
        nodes.push(PlanNode::StringLiteral { kind });
    }
    for input in [
        "",
        "雪🦀",
        "123_456",
        "0xff",
        "0o77",
        "0b101",
        "0x",
        "1.2e-3",
        "+1.2",
        "1.e2",
        "1e+",
        "9223372036854775807",
        "9223372036854775808",
        "ffffffffffffffff",
        "-1",
        "\"雪\\u{41}\"",
        "\"\\u{}\"",
        "\"unterminated",
        "\"a\nb\"",
        "r#\"a\"#",
        "r#\"a",
        "\"\"\"\n  雪\n\"\"\"",
        "'🦀'",
        "''",
        "'ab'",
        "'\\q'",
        "'unterminated",
    ] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for cursor_limit in [None, Some(0), Some(input.len())] {
                for bytes in [false, true] {
                    for node in &nodes {
                        assert_eq!(
                            run(input, node, start, cursor_limit, bytes, false),
                            run(input, node, start, cursor_limit, bytes, true),
                            "{input:?}/{node:?}/{start}/{cursor_limit:?}/{bytes}"
                        );
                    }
                }
            }
        }
    }
}
