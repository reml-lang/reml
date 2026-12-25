//! Tests node results, composition, and callbacks with explicit expected values.
use crate::*;
use std::collections::BTreeMap;

struct Host(Result<PlanValue, &'static str>);

impl CallbackHost for Host {
    fn invoke(&mut self, _: &CallbackRef, _: PlanValue) -> Result<PlanValue, CallbackError> {
        self.0.clone().map_err(|code| CallbackError {
            code: code.into(),
            message: "rejected".into(),
        })
    }
}

fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(nodes.len() as u32 - 1),
        nodes,
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
}

fn literal(text: &str) -> PlanNode {
    PlanNode::Literal { text: text.into() }
}

fn run(plan: &ParserPlan, input: &str) -> PlanEnvelope {
    execute(
        plan,
        input,
        &VerifyLimits::default(),
        &ExecutionLimits::default(),
        &mut Host(Ok(PlanValue::Unit)),
    )
}

/// Runs `node` after the literal `a`, so each node starts at byte 1.
fn after_a(node: PlanNode, input: &str) -> (Option<PlanValue>, usize) {
    let result = run(
        &plan(vec![
            literal("a"),
            node,
            PlanNode::SkipLeft {
                left: NodeId(0),
                right: NodeId(1),
            },
        ]),
        input,
    );
    (result.value, result.offset)
}

fn some(value: PlanValue) -> PlanValue {
    PlanValue::Variant {
        tag: "Some".into(),
        values: vec![value],
    }
}

#[test]
fn text_nodes_return_scalars_positions_and_boundaries() {
    let chars = |negated| PlanNode::CharSet {
        chars: "雪b".into(),
        negated,
    };
    let bol = || PlanNode::Boundary {
        kind: TextBoundary::BeginningOfLine,
    };
    let eol = || PlanNode::Boundary {
        kind: TextBoundary::EndOfLine,
    };
    let none = PlanValue::Variant {
        tag: "None".into(),
        values: Vec::new(),
    };
    for (node, input, expected, end) in [
        (chars(false), "a雪", Some(PlanValue::Char('雪')), 4),
        (chars(true), "ac", Some(PlanValue::Char('c')), 2),
        (PlanNode::Column, "a", Some(PlanValue::Int(2)), 1),
        (PlanNode::Peek, "a雪", Some(some(PlanValue::Char('雪'))), 1),
        (PlanNode::Peek, "a", Some(none), 1),
        (
            PlanNode::TakeCodepoints { count: 2 },
            "a雪🦀x",
            Some(PlanValue::Text("雪🦀".into())),
            8,
        ),
        (
            PlanNode::TakeCodepoints { count: 0 },
            "ax",
            Some(PlanValue::Text("".into())),
            1,
        ),
        (eol(), "a\n", Some(PlanValue::Unit), 1),
        (eol(), "a", Some(PlanValue::Unit), 1),
    ] {
        assert_eq!(after_a(node.clone(), input), (expected, end), "{node:?}");
    }
    for (node, input) in [
        (chars(false), "ac"),
        (chars(true), "a雪"),
        (chars(false), "a"),
        (PlanNode::TakeCodepoints { count: 2 }, "a雪"),
        (bol(), "ab"),
        (eol(), "ab"),
    ] {
        assert_eq!(after_a(node.clone(), input).0, None, "{node:?}");
    }
    assert_eq!(run(&plan(vec![bol()]), "a").value, Some(PlanValue::Unit));
}

#[test]
fn remaining_bytes_counts_from_the_current_offset() {
    let plan = plan(vec![
        PlanNode::ByteAny,
        PlanNode::RemainingBytes,
        PlanNode::SkipLeft {
            left: NodeId(0),
            right: NodeId(1),
        },
    ]);
    let limits = (VerifyLimits::default(), ExecutionLimits::default());
    let mut host = Host(Ok(PlanValue::Unit));
    let result = execute_bytes(&plan, b"abc", &limits.0, &limits.1, &mut host);
    assert_eq!((result.value, result.offset), (Some(PlanValue::Int(2)), 1));
    let observed = execute_bytes_observed(
        &plan,
        b"abc",
        &limits.0,
        &limits.1,
        ObservationConfig::default(),
        &mut host,
    )
    .unwrap();
    assert!(observed.plan_valid);
    assert!(observed.plan_serialized_bytes > 0);
}

#[test]
fn token_nodes_skip_trivia_and_report_lexemes_and_spans() {
    use lexer::{
        LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
        LEXER_FORMAT_VERSION,
    };
    let rule = |name: &str, token_kind, text: &str, channel| LexerRule {
        name: name.into(),
        token_kind,
        pattern: LexerPattern::Literal { text: text.into() },
        priority: 1,
        channel,
        active_modes: vec!["default".into()],
        mode_action: ModeAction::Stay,
    };
    let tokens = lexer_engine::CompiledLexer::compile(LexerSpec {
        version: LEXER_FORMAT_VERSION,
        initial_mode: "default".into(),
        modes: vec!["default".into()],
        rules: vec![
            rule("snow", 1, "雪", TokenChannel::Main),
            rule("space", 3, " ", TokenChannel::Trivia),
        ],
        limits: LexerLimits::default(),
        metadata: Default::default(),
    })
    .unwrap()
    .tokenize("source", " 雪");
    let run = |node: PlanNode| {
        execute_tokens(
            &plan(vec![node]),
            &tokens,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host(Ok(PlanValue::Unit)),
        )
    };
    let snow = Some(PlanValue::Text("雪".into()));
    assert_eq!(run(PlanNode::TokenAny).value, snow);
    assert_eq!(run(PlanNode::TokenKind { kind: 1 }).value, snow);
    assert_eq!(run(PlanNode::TokenKind { kind: 3 }).value, None);
    for node in [
        PlanNode::TokenViewAny,
        PlanNode::TokenViewKind { kind: 1 },
        PlanNode::TokenViewLexeme { text: "雪".into() },
    ] {
        let Some(PlanValue::Record(view)) = run(node).value else {
            panic!("token view");
        };
        assert_eq!(view["channel"], PlanValue::Text("main".into()));
        assert_eq!(view["kind"], some(PlanValue::Int(1)));
        assert_eq!(view["lexeme"], PlanValue::Text("雪".into()));
    }
    let missing = PlanNode::TokenViewLexeme { text: "a".into() };
    assert_eq!(run(missing).value, None);
    let position = run(PlanNode::TokenPosition);
    assert!(!position.consumed);
    let Some(PlanValue::Record(span)) = position.value else {
        panic!("token position");
    };
    let PlanValue::Record(start) = &span["start"] else {
        panic!("start");
    };
    assert_eq!(start["byte"], PlanValue::Int(1));
}

#[test]
fn composition_relocates_child_nodes_and_keeps_the_tightest_limits() {
    let limited = |text: &str, steps, metadata: &str| {
        let mut child = compose_unary(plan(vec![literal(text)]), |child| PlanNode::Attempt {
            child,
        });
        child.declared_limits = Some(PlanResourceLimits {
            max_steps: steps,
            ..PlanResourceLimits::default()
        });
        child.metadata.insert("owner".into(), metadata.into());
        child
    };
    let pair = compose_binary(
        limited("a", Some(50), "left"),
        limited("b", Some(20), "right"),
        |left, right| PlanNode::Then { left, right },
    );
    assert_eq!(pair.nodes.len(), 5);
    assert_eq!(pair.root, NodeId(4));
    assert_eq!(pair.nodes[3], PlanNode::Attempt { child: NodeId(2) });
    assert_eq!(pair.declared_limits.as_ref().unwrap().max_steps, Some(20));
    assert_eq!(pair.metadata["owner"], "left");
    let result = run(&pair, "ab");
    assert_eq!(result.offset, 2, "{result:?}");
    assert_eq!(run(&pair, "aa").value, None);
}

#[test]
fn callback_failures_become_diagnostics_without_a_value() {
    let mapped = |output| {
        plan(vec![
            literal("a"),
            PlanNode::Map {
                child: NodeId(0),
                callback: CallbackRef::OpaqueClosure {
                    identity: "map".into(),
                    capability: "parse.callback.opaque".into(),
                    input: ValueKind::Text,
                    output,
                },
            },
        ])
    };
    let run = |capabilities: &[&str], result| {
        execute(
            &mapped(ValueKind::Int),
            "a",
            &VerifyLimits {
                capabilities: capabilities.iter().map(|name| (*name).into()).collect(),
                ..VerifyLimits::default()
            },
            &ExecutionLimits::default(),
            &mut Host(result),
        )
    };
    let allowed = ["parse.callback.opaque"];
    let success = run(&allowed, Ok(PlanValue::Int(7)));
    assert_eq!(success.value, Some(PlanValue::Int(7)));
    for (capabilities, result, code) in [
        (&allowed[..], Err("user.rejected"), "user.rejected"),
        (
            &allowed[..],
            Ok(PlanValue::Bool(true)),
            "parse.plan.callback_output_type_mismatch",
        ),
        (
            &[][..],
            Ok(PlanValue::Int(7)),
            "parse.plan.callback_capability_required",
        ),
    ] {
        let failure = run(capabilities, result);
        assert_eq!(failure.value, None);
        assert_eq!(failure.diagnostics[0].code, code);
    }
}
