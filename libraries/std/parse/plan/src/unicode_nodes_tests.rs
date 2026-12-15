use crate::*;
use unicode_segmentation::UnicodeSegmentation;

fn before_eval_grapheme<H: CallbackHost>(evaluator: &Evaluator<'_, H>, start: usize) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    match input[start..].graphemes(true).next() {
        Some(value) => Reply::success(PlanValue::Text(value.into()), start, start + value.len()),
        None => Reply::failure(evaluator.diagnostic("grapheme", start), start, start),
    }
}

fn before_eval_unicode_class<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    node: &PlanNode,
    start: usize,
) -> Reply {
    let PlanNode::UnicodeClass { value, ranges, .. } = node else {
        unreachable!("Unicode fixture");
    };

    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let Some(character) = input[start..].chars().next() else {
        return Reply::failure(
            evaluator.diagnostic(format!("Unicode class {value}"), start),
            start,
            start,
        );
    };
    let scalar = character as u32;
    let matches = ranges
        .binary_search_by(|range| {
            if range.end < scalar {
                std::cmp::Ordering::Less
            } else if range.start > scalar {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok();
    if matches {
        Reply::success(
            PlanValue::Char(character),
            start,
            start + character.len_utf8(),
        )
    } else {
        Reply::failure(
            evaluator.diagnostic(format!("Unicode class {value}"), start),
            start,
            start,
        )
    }
}

fn before_eval_forbid_bidi_controls<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    start: usize,
) -> Reply {
    let ExecutionInput::Text(input) = &evaluator.input else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let forbidden = input[start..].char_indices().find(|(_, character)| {
        matches!(
            *character as u32,
            0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
        )
    });
    if let Some((offset, _)) = forbidden {
        let cursor = start + offset;
        let mut diagnostic = evaluator.diagnostic("text without bidi controls", cursor);
        diagnostic.code = "parse.unicode.bidi_control_forbidden".into();
        diagnostic.message = Some("bidi control is forbidden".into());
        Reply::failure(diagnostic, start, start)
    } else {
        Reply::success(PlanValue::Unit, start, start)
    }
}

fn run(source: &str, node: &PlanNode, start: usize, mode: u8, legacy: bool) -> serde_json::Value {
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
    let output = lexer.tokenize("unicode fixture", source);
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
        (false, PlanNode::Grapheme) => evaluator.eval_grapheme(start),
        (true, PlanNode::Grapheme) => before_eval_grapheme(&evaluator, start),
        (false, PlanNode::UnicodeClass { value, ranges, .. }) => {
            evaluator.eval_unicode_class(value, ranges, start)
        }
        (true, PlanNode::UnicodeClass { .. }) => before_eval_unicode_class(&evaluator, node, start),
        (false, PlanNode::ForbidBidiControls) => evaluator.eval_forbid_bidi_controls(start),
        (true, PlanNode::ForbidBidiControls) => before_eval_forbid_bidi_controls(&evaluator, start),
        _ => unreachable!("Unicode fixtureのみ"),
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
fn graphemes_ranges_bidi_refusals_and_offsets_match_original_without_table_changes() {
    let mut nodes = vec![PlanNode::Grapheme, PlanNode::ForbidBidiControls];
    for ranges in [
        vec![],
        vec![lexer::ScalarRange {
            start: 0,
            end: 0x10ffff,
        }],
        vec![
            lexer::ScalarRange { start: 65, end: 90 },
            lexer::ScalarRange {
                start: 97,
                end: 122,
            },
        ],
        vec![lexer::ScalarRange {
            start: 0x1f980,
            end: 0x1f980,
        }],
        vec![
            lexer::ScalarRange {
                start: 100,
                end: 122,
            },
            lexer::ScalarRange { start: 65, end: 90 },
        ],
    ] {
        nodes.push(PlanNode::UnicodeClass {
            property: "fixture".into(),
            value: "class-label".into(),
            ranges,
        });
    }
    for source in [
        "",
        "aZ0",
        "雪🦀",
        "e\u{301}",
        "👩\u{200d}💻",
        "🇯🇵",
        "a\u{200e}b",
        "\u{200f}",
        "\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}",
        "\u{2066}\u{2067}\u{2068}\u{2069}",
        "\r\n",
    ] {
        for start in (0..=source.len()).filter(|start| source.is_char_boundary(*start)) {
            for mode in 0..3 {
                for node in &nodes {
                    assert_eq!(
                        run(source, node, start, mode, false),
                        run(source, node, start, mode, true),
                        "{source:?}/{node:?}/{start}/{mode}"
                    );
                }
            }
        }
    }
}
