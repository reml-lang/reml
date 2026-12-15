use crate::*;
use std::collections::VecDeque;

fn before_eval_indent<H: CallbackHost>(
    evaluator: &Evaluator<'_, H>,
    column: u32,
    relation: IndentRelation,
    start: usize,
) -> Reply {
    let actual = evaluator.input.position(start).column;
    let target = column as usize;
    let matches = match relation {
        IndentRelation::Equal => actual == target,
        IndentRelation::Greater => actual > target,
    };
    if matches {
        Reply::success(PlanValue::Unit, start, start)
    } else {
        let expected = match relation {
            IndentRelation::Equal => format!("column == {target}"),
            IndentRelation::Greater => format!("column > {target}"),
        };
        let mut diagnostic = evaluator.diagnostic(Cow::Owned(expected.to_owned()), start);
        diagnostic.code = "parse.layout.indentation_mismatch".into();
        Reply::failure(diagnostic, start, start)
    }
}

fn before_configure_layout<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    profile: &LayoutProfile,
    start: usize,
) -> Reply {
    evaluator.layout = LayoutRuntimeState {
        profile: Some(profile.clone()),
        stack: vec![0],
        pending: VecDeque::new(),
        cursor: start,
    };
    Reply::success(PlanValue::Unit, start, start)
}

fn before_eval_layout_token<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    supplied_profile: &LayoutProfile,
    expected: &str,
    start: usize,
) -> Reply {
    let Some(input) = (match &evaluator.input {
        ExecutionInput::Text(input) => Some(*input),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
    }) else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let profile = evaluator
        .layout
        .profile
        .clone()
        .unwrap_or_else(|| supplied_profile.clone());
    if !profile.offside {
        let mut diagnostic = evaluator.diagnostic(Cow::Owned(expected.to_owned()), start);
        diagnostic.code = "parse.layout.disabled".into();
        return Reply::failure(diagnostic, start, start);
    }
    if evaluator
        .layout
        .profile
        .as_ref()
        .is_some_and(|active| active != supplied_profile)
    {
        let mut diagnostic = evaluator.diagnostic(Cow::Owned(expected.to_owned()), start);
        diagnostic.code = "parse.layout.profile_mismatch".into();
        return Reply::failure(diagnostic, start, start);
    }
    evaluator.layout.profile = Some(profile.clone());
    if evaluator.layout.pending.is_empty() {
        evaluator.layout.cursor = start;
        if start == evaluator.end_cursor() {
            while evaluator.layout.stack.len() > 1 {
                evaluator.layout.stack.pop();
                evaluator
                    .layout
                    .pending
                    .push_back(profile.dedent_token.clone());
            }
        } else {
            let mut cursor = start;
            if input[cursor..].starts_with("\r\n") {
                cursor += 2;
                evaluator
                    .layout
                    .pending
                    .push_back(profile.newline_token.clone());
            } else if input[cursor..].starts_with('\n') {
                cursor += 1;
                evaluator
                    .layout
                    .pending
                    .push_back(profile.newline_token.clone());
            }
            if evaluator.input.position(cursor).column == 1 {
                let mut spaces = 0usize;
                let mut tabs = 0usize;
                let mut bytes = 0usize;
                for ch in input[cursor..].chars() {
                    match ch {
                        ' ' => spaces += 1,
                        '\t' => tabs += 1,
                        _ => break,
                    }
                    bytes += ch.len_utf8();
                }
                if spaces > 0 && tabs > 0 && !profile.allow_mixed_tabs {
                    let mut diagnostic = evaluator.diagnostic("consistent indentation", cursor);
                    diagnostic.code = "parse.layout.mixed_indentation".into();
                    return Reply::failure(diagnostic, start, cursor);
                }
                cursor += bytes;
                let width = spaces.saturating_add(tabs);
                let current = *evaluator.layout.stack.last().unwrap_or(&0);
                if width > current {
                    evaluator.layout.stack.push(width);
                    evaluator
                        .layout
                        .pending
                        .push_back(profile.indent_token.clone());
                } else if width < current {
                    while evaluator
                        .layout
                        .stack
                        .last()
                        .is_some_and(|top| *top > width)
                    {
                        evaluator.layout.stack.pop();
                        evaluator
                            .layout
                            .pending
                            .push_back(profile.dedent_token.clone());
                    }
                    if evaluator.layout.stack.last().copied() != Some(width) {
                        let mut diagnostic =
                            evaluator.diagnostic("existing indentation level", cursor);
                        diagnostic.code = "parse.layout.inconsistent_dedent".into();
                        return Reply::failure(diagnostic, start, cursor);
                    }
                }
            }
            evaluator.layout.cursor = cursor;
        }
    }
    match evaluator.layout.pending.pop_front() {
        Some(actual) if actual == expected => {
            Reply::success(PlanValue::Unit, start, evaluator.layout.cursor)
        }
        Some(actual) => {
            let mut diagnostic = evaluator.diagnostic(Cow::Owned(expected.to_owned()), start);
            diagnostic.code = "parse.layout.unexpected_token".into();
            diagnostic.unexpected = Some(actual);
            Reply::failure(diagnostic, start, start)
        }
        None => {
            let mut diagnostic = evaluator.diagnostic(Cow::Owned(expected.to_owned()), start);
            diagnostic.code = "parse.layout.token_unavailable".into();
            Reply::failure(diagnostic, start, start)
        }
    }
}

struct LayoutTrial<'a> {
    node: &'a PlanNode,
    start: usize,
    mode: u8,
    state: u8,
    cursor_limit: Option<usize>,
}

fn run_layout(input: &str, trial: &LayoutTrial<'_>, legacy: bool) -> serde_json::Value {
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
    let tokens = lexer.tokenize("文字fixture", input);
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
    let mut evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: match mode {
            0 => ExecutionInput::Text(input),
            1 => ExecutionInput::Bytes(input.as_bytes()),
            _ => ExecutionInput::tokens(&tokens),
        },
        limits: &limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 7,
            callback_count: 7,
            ..ExecutionMetrics::default()
        },
        cursor_limit: trial.cursor_limit,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let active = match trial.node {
        PlanNode::Layout { profile } | PlanNode::LayoutToken { profile, .. } => {
            Some(profile.clone())
        }
        _ => None,
    };
    evaluator.layout = match trial.state {
        0 => LayoutRuntimeState::default(),
        1 => LayoutRuntimeState {
            profile: active,
            stack: vec![0, 2, 4],
            pending: VecDeque::new(),
            cursor: 77,
        },
        2 => LayoutRuntimeState {
            profile: active,
            stack: vec![0, 2],
            pending: VecDeque::from(["NL".into(), "OUT".into()]),
            cursor: input.len(),
        },
        3 => LayoutRuntimeState {
            profile: active,
            stack: vec![],
            pending: VecDeque::new(),
            cursor: 77,
        },
        4 => {
            let mut active = active;
            if let Some(profile) = &mut active {
                profile.indent_token = "different".into();
            }
            LayoutRuntimeState {
                profile: active,
                stack: vec![0],
                pending: VecDeque::new(),
                cursor: 77,
            }
        }
        _ => {
            let mut active = active;
            if let Some(profile) = &mut active {
                profile.offside = false;
            }
            LayoutRuntimeState {
                profile: active,
                stack: vec![0, 2],
                pending: VecDeque::new(),
                cursor: 77,
            }
        }
    };
    let reply = match (legacy, trial.node) {
        (false, PlanNode::Indent { column, relation }) => {
            evaluator.eval_indent(*column, *relation, start)
        }
        (true, PlanNode::Indent { column, relation }) => {
            before_eval_indent(&evaluator, *column, *relation, start)
        }
        (false, PlanNode::Layout { profile }) => evaluator.configure_layout(profile, start),
        (true, PlanNode::Layout { profile }) => {
            before_configure_layout(&mut evaluator, profile, start)
        }
        (false, PlanNode::LayoutToken { profile, token }) => {
            evaluator.eval_layout_token(profile, token, start)
        }
        (true, PlanNode::LayoutToken { profile, token }) => {
            before_eval_layout_token(&mut evaluator, profile, token, start)
        }
        _ => unreachable!("layout fixture"),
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
fn layout_stages_match_original_pending_stack_partial_errors_and_profile_priority() {
    let mut nodes = Vec::new();
    for column in [0, 1, 2, u32::MAX] {
        for relation in [IndentRelation::Equal, IndentRelation::Greater] {
            nodes.push(PlanNode::Indent { column, relation });
        }
    }
    for offside in [false, true] {
        for allow_mixed_tabs in [false, true] {
            let profile = LayoutProfile {
                indent_token: "IN".into(),
                dedent_token: "OUT".into(),
                newline_token: "NL".into(),
                offside,
                allow_mixed_tabs,
            };
            nodes.push(PlanNode::Layout {
                profile: profile.clone(),
            });
            for token in ["IN", "OUT", "NL", "unknown"] {
                nodes.push(PlanNode::LayoutToken {
                    profile: profile.clone(),
                    token: token.into(),
                });
            }
        }
    }
    for input in [
        "",
        "x",
        "  x",
        "\t x",
        "x\n x",
        "\r\n    雪",
        "\n  a\n b",
        "雪🦀\n",
        "\n\t\tx",
    ] {
        for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
            for mode in 0..3 {
                for state in 0..6 {
                    for cursor_limit in [None, Some(0), Some(start)] {
                        for node in &nodes {
                            let trial = LayoutTrial {
                                node,
                                start,
                                mode,
                                state,
                                cursor_limit,
                            };
                            assert_eq!(
                                run_layout(input, &trial, false),
                                run_layout(input, &trial, true),
                                "{input:?}/{start}/{mode}/{state}/{cursor_limit:?}/{node:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
