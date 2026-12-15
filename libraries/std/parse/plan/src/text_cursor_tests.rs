use crate::*;

fn before_eval_text_boundary<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::Boundary { kind } = node else {
        unreachable!("cursor fixture");
    };

    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let matches = match kind {
        TextBoundary::BeginningOfLine => evaluator.input.position(start).column == 1,
        TextBoundary::EndOfLine => {
            start == input.len()
                || input[start..].starts_with('\n')
                || input[start..].starts_with('\r')
        }
    };
    if matches {
        Reply::success(PlanValue::Unit, start, start)
    } else {
        let expected = match kind {
            TextBoundary::BeginningOfLine => "beginning of line",
            TextBoundary::EndOfLine => "end of line",
        };
        Reply::failure(
            evaluator.diagnostic(Cow::Borrowed(expected), start),
            start,
            start,
        )
    }
}

fn before_eval_line_ending<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let length = if input[start..].starts_with("\r\n") {
        2
    } else if input[start..].starts_with('\n') {
        1
    } else {
        0
    };
    if length == 0 {
        Reply::failure(evaluator.diagnostic("line ending", start), start, start)
    } else {
        Reply::success(PlanValue::Unit, start, start + length)
    }
}

fn before_eval_column<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    Reply::success(
        PlanValue::Int(evaluator.input.position(start).column as i64),
        start,
        start,
    )
}

fn before_eval_peek<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let value = input[start..].chars().next().map_or(
        PlanValue::Variant {
            tag: "None".into(),
            values: Vec::new(),
        },
        |value| PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Char(value)],
        },
    );
    Reply::success(value, start, start)
}

fn before_eval_whitespace<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::Whitespace { class, min } = node else {
        unreachable!("cursor fixture");
    };

    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let mut end = start;
    let mut count = 0_u32;
    for (offset, value) in input[start..].char_indices() {
        let matches = match class {
            WhitespaceClass::Any => {
                if evaluator.limits.ascii_whitespace_only {
                    value.is_ascii_whitespace()
                } else {
                    value.is_whitespace()
                }
            }
            WhitespaceClass::Horizontal => matches!(value, ' ' | '\t'),
            WhitespaceClass::Vertical => matches!(value, '\r' | '\n'),
        };
        if !matches {
            break;
        }
        end = start + offset + value.len_utf8();
        count = count.saturating_add(1);
    }
    if count < *min {
        Reply::failure(evaluator.diagnostic("whitespace", start), start, start)
    } else {
        Reply::success(PlanValue::Unit, start, end)
    }
}

fn before_eval_take_text<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::TakeText { bytes } = node else {
        unreachable!("cursor fixture");
    };

    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let Some(end) = start.checked_add(*bytes as usize) else {
        return evaluator.resource("parse.text.offset_overflow", start);
    };
    if end > input.len() {
        Reply::failure(evaluator.diagnostic("text bytes", start), start, start)
    } else if !input.is_char_boundary(end) {
        let mut diagnostic = evaluator.diagnostic("UTF-8 boundary", start);
        diagnostic.code = "parse.text.invalid_boundary".into();
        Reply::failure(diagnostic, start, start)
    } else {
        Reply::success(
            PlanValue::Bytes(input.as_bytes()[start..end].to_vec()),
            start,
            end,
        )
    }
}

fn before_eval_take_codepoints<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::TakeCodepoints { count } = node else {
        unreachable!("cursor fixture");
    };

    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let mut end = start;
    let mut seen = 0_u32;
    for (offset, value) in input[start..].char_indices() {
        end = start + offset + value.len_utf8();
        seen = seen.saturating_add(1);
        if seen == *count {
            break;
        }
    }
    if *count == 0 {
        end = start;
    } else if seen < *count {
        return Reply::failure(evaluator.diagnostic("codepoints", start), start, start);
    }
    Reply::success(PlanValue::Text(input[start..end].into()), start, end)
}

fn run(source: &str, node: &PlanNode, start: usize, config: (u8, bool, bool)) -> serde_json::Value {
    let (mode, ascii_whitespace_only, legacy) = config;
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
    let output = lexer.tokenize("cursor fixture", source);
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: vec![PlanNode::Eof],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let limits = ExecutionLimits {
        ascii_whitespace_only,
        ..ExecutionLimits::default()
    };
    let mut host = RejectCallbacks;
    let evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: match mode {
            0 => ExecutionInput::Text(source),
            1 => ExecutionInput::Bytes(source.as_bytes()),
            _ => ExecutionInput::tokens(&output),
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
        (false, PlanNode::Boundary { kind }) => evaluator.eval_text_boundary(*kind, start),
        (true, PlanNode::Boundary { .. }) => before_eval_text_boundary(&evaluator, node, start),
        (false, PlanNode::LineEnding) => evaluator.eval_line_ending(start),
        (true, PlanNode::LineEnding) => before_eval_line_ending(&evaluator, start),
        (false, PlanNode::Position) => evaluator.eval_position(start),
        (true, PlanNode::Position) => before_position(&evaluator, start),
        (false, PlanNode::Column) => evaluator.eval_column(start),
        (true, PlanNode::Column) => before_eval_column(&evaluator, start),
        (false, PlanNode::Peek) => evaluator.eval_peek(start),
        (true, PlanNode::Peek) => before_eval_peek(&evaluator, start),
        (false, PlanNode::Whitespace { class, min }) => {
            evaluator.eval_whitespace(*class, *min, start)
        }
        (true, PlanNode::Whitespace { .. }) => before_eval_whitespace(&evaluator, node, start),
        (false, PlanNode::TakeText { bytes }) => evaluator.eval_take_text(*bytes, start),
        (true, PlanNode::TakeText { .. }) => before_eval_take_text(&evaluator, node, start),
        (false, PlanNode::TakeCodepoints { count }) => {
            evaluator.eval_take_codepoints(*count, start)
        }
        (true, PlanNode::TakeCodepoints { .. }) => {
            before_eval_take_codepoints(&evaluator, node, start)
        }
        _ => unreachable!("cursor fixtureのみ"),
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
fn text_boundaries_whitespace_utf8_slices_and_zero_counts_match_original() {
    let mut nodes = vec![
        PlanNode::Boundary {
            kind: TextBoundary::BeginningOfLine,
        },
        PlanNode::Boundary {
            kind: TextBoundary::EndOfLine,
        },
        PlanNode::LineEnding,
        PlanNode::Column,
        PlanNode::Peek,
    ];
    for class in [
        WhitespaceClass::Any,
        WhitespaceClass::Horizontal,
        WhitespaceClass::Vertical,
    ] {
        for min in [0, 1, 3, u32::MAX] {
            nodes.push(PlanNode::Whitespace { class, min });
        }
    }
    for count in [0, 1, 2, 3, 4, u32::MAX] {
        nodes.extend([
            PlanNode::TakeText { bytes: count },
            PlanNode::TakeCodepoints { count },
        ]);
    }
    for source in [
        "",
        "a",
        "雪🦀",
        "\r\n",
        "a\n b\r",
        " \t\r\na",
        "\u{a0}\u{2003}a",
        "e\u{301}",
    ] {
        for start in (0..=source.len()).filter(|start| source.is_char_boundary(*start)) {
            for mode in 0..3 {
                for ascii in [false, true] {
                    for node in &nodes {
                        assert_eq!(
                            run(source, node, start, (mode, ascii, false)),
                            run(source, node, start, (mode, ascii, true)),
                            "{source:?}/{node:?}/{start}/{mode}/{ascii}"
                        );
                    }
                }
            }
        }
    }
}

fn before_position<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let current = evaluator.input.position(start);
    let position = PlanValue::Record(BTreeMap::from([
        ("byte".into(), PlanValue::Int(current.byte as i64)),
        ("column".into(), PlanValue::Int(current.column as i64)),
        ("line".into(), PlanValue::Int(current.line as i64)),
    ]));
    Reply::success(
        PlanValue::Record(BTreeMap::from([
            ("end".into(), position.clone()),
            ("start".into(), position),
        ])),
        start,
        start,
    )
}

#[test]
fn current_position_records_preserve_shared_fields_owned_clone_and_all_input_kinds() {
    for source in ["", "a", "雪🦀", "a\n b\r", "e\u{301}"] {
        for start in (0..=source.len()).filter(|start| source.is_char_boundary(*start)) {
            for mode in 0..3 {
                assert_eq!(
                    run(source, &PlanNode::Position, start, (mode, false, false)),
                    run(source, &PlanNode::Position, start, (mode, false, true)),
                    "{source:?}/{start}/{mode}"
                );
            }
        }
    }
}
