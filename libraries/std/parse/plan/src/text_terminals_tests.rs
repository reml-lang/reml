use super::case_fold;
use crate::*;

fn before_eval_text_literal<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    terms: &(String, String),
    start: usize,
) -> Reply {
    let (text, _) = terms;
    let Some(input) = (match &evaluator.input {
        ExecutionInput::Text(input) => Some(*input),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
    }) else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if start.saturating_add(text.len()) <= evaluator.end_cursor()
        && input[start..].starts_with(text)
    {
        Reply::success(
            PlanValue::Text(text.as_str().into()),
            start,
            start + text.len(),
        )
    } else {
        Reply::failure(
            evaluator.diagnostic(Cow::Owned(text.clone()), start),
            start,
            start,
        )
    }
}

fn before_eval_nested_delimited<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    terms: &(String, String),
    start: usize,
) -> Reply {
    let (open, close) = terms;
    let Some(input) = (match &evaluator.input {
        ExecutionInput::Text(input) => Some(*input),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
    }) else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    if open.is_empty() || close.is_empty() || !input[start..].starts_with(open) {
        return Reply::failure(
            evaluator.diagnostic(Cow::Owned(open.clone()), start),
            start,
            start,
        );
    }
    let mut cursor = start;
    let mut nesting = 0_usize;
    while cursor < evaluator.end_cursor() {
        let rest = &input[cursor..evaluator.end_cursor()];
        if rest.starts_with(open) {
            nesting = nesting.saturating_add(1);
            if nesting > 1 {
                evaluator.metrics.steps = evaluator.metrics.steps.saturating_add(1);
            }
            evaluator.metrics.max_call_depth = evaluator.metrics.max_call_depth.max(nesting);
            if evaluator.metrics.steps > evaluator.limits.max_steps {
                return evaluator.resource("parse.resource.step_limit", cursor);
            }
            if nesting > evaluator.limits.max_call_depth {
                let mut diagnostic = evaluator.diagnostic("nesting depth", cursor);
                diagnostic.code = "parse.resource.depth_limit".into();
                diagnostic.cause = DiagnosticCause::Resource;
                diagnostic.stage = Some("execution".into());
                let mut reply = Reply::failure(diagnostic, start, cursor);
                reply.resource_limited = true;
                return reply;
            }
            cursor += open.len();
            continue;
        }
        if rest.starts_with(close) {
            nesting = nesting.saturating_sub(1);
            cursor += close.len();
            if nesting == 0 {
                return Reply::success(PlanValue::Unit, start, cursor);
            }
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        cursor += ch.len_utf8();
    }
    Reply::failure(
        evaluator.diagnostic(Cow::Owned(close.clone()), cursor),
        start,
        cursor,
    )
}

fn run(
    input: &str,
    start: usize,
    cursor_limit: Option<usize>,
    limits: &ExecutionLimits,
    mode: (bool, bool, bool),
    terms: &(String, String),
) -> serde_json::Value {
    let (bytes, legacy, nested) = mode;
    let (open, close) = terms;
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: vec![PlanNode::Eof],
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    };
    let mut host = RejectCallbacks;
    let mut evaluator = Evaluator {
        plan: &plan,
        rule_plan: None,
        input: if bytes {
            ExecutionInput::Bytes(input.as_bytes())
        } else {
            ExecutionInput::Text(input)
        },
        limits,
        host: &mut host,
        metrics: ExecutionMetrics {
            steps: 1,
            max_call_depth: 1,
            ..ExecutionMetrics::default()
        },
        cursor_limit,
        layout: LayoutRuntimeState::default(),
        layout_rollback_required: false,
        observation_active: false,
    };
    let reply = match (legacy, nested) {
        (true, true) => before_eval_nested_delimited(&mut evaluator, terms, start),
        (false, true) => evaluator.eval_nested_delimited(open, close, start),
        (true, false) => before_eval_text_literal(&mut evaluator, terms, start),
        (false, false) => evaluator.eval_text_literal(open, start),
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
fn text_literal_and_nested_delimiters_preserve_values_budgets_and_failure_offsets() {
    for input in [
        "",
        "a",
        "雪🦀",
        "{a}",
        "{{a}}tail",
        "{{雪}}",
        "{",
        "{}}",
        "/*a/*b*/c*/",
        "\n{a}",
    ] {
        for (open, close) in [
            ("", "}"),
            ("{", ""),
            ("{", "}"),
            ("雪", "🦀"),
            ("/*", "*/"),
            ("a", "a"),
        ] {
            let terms = (open.to_owned(), close.to_owned());
            let (open, close) = &terms;
            for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                for max_steps in [0, 1, 2, 100] {
                    for max_call_depth in [0, 1, 2, 100] {
                        let limits = ExecutionLimits {
                            max_steps,
                            max_call_depth,
                            ..ExecutionLimits::default()
                        };
                        for cursor_limit in [None, Some(0), Some(input.len())] {
                            for bytes in [false, true] {
                                for nested in [false, true] {
                                    assert_eq!(run(input, start, cursor_limit, &limits, (bytes, false, nested), &terms),
                                        run(input, start, cursor_limit, &limits, (bytes, true, nested), &terms),
                                        "{input:?}/{open:?}/{close:?}/{start}/{max_steps}/{max_call_depth}/{cursor_limit:?}/{bytes}/{nested}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn deep_logical_nesting_keeps_iterative_cursor_and_precise_depth_boundary() {
    let input = format!("{}雪{}", "{".repeat(512), "}".repeat(512));
    let terms = ("{".to_owned(), "}".to_owned());
    for depth in [1, 32, 128, 512] {
        let limits = ExecutionLimits {
            max_steps: 1024,
            max_call_depth: depth,
            ..ExecutionLimits::default()
        };
        assert_eq!(
            run(&input, 0, None, &limits, (false, false, true), &terms),
            run(&input, 0, None, &limits, (false, true, true), &terms)
        );
    }
}

fn before_case<H: CallbackHost>(
    evaluator: &mut Evaluator<'_, H>,
    terms: &(String, String),
    start: usize,
) -> Reply {
    let (text, _) = terms;

    let Some(input) = (match &evaluator.input {
        ExecutionInput::Text(input) => Some(*input),
        ExecutionInput::Bytes(_) | ExecutionInput::Tokens { .. } => None,
    }) else {
        return evaluator.resource("parse.plan.input_kind_mismatch", start);
    };
    let expected = case_fold(text);
    let mut end = start;
    let mut matched = None;
    for ch in input[start..evaluator.end_cursor()].chars() {
        end += ch.len_utf8();
        let candidate = &input[start..end];
        let folded = case_fold(candidate);
        if folded == expected {
            matched = Some(candidate.to_owned());
            break;
        }
        if folded.len() > expected.len() {
            break;
        }
    }
    matched.map_or_else(
        || {
            Reply::failure(
                evaluator.diagnostic(Cow::Owned(text.clone()), start),
                start,
                start,
            )
        },
        |matched| Reply::success(PlanValue::Text(matched.into()), start, end),
    )
}

#[test]
fn case_folded_matching_preserves_original_source_value_utf8_and_stop_position() {
    for input in [
        "", "a", "STRASSE!", "Straße!", "ＡbC", "e\u{301}", "É", "雪🦀", "ßx",
    ] {
        for text in ["", "a", "strasse", "ss", "abc", "é", "雪", "🦀", "x"] {
            let terms = (text.to_owned(), String::new());
            for start in (0..=input.len()).filter(|start| input.is_char_boundary(*start)) {
                for end_cursor in (start..=input.len()).filter(|end| input.is_char_boundary(*end)) {
                    for bytes in [false, true] {
                        let run = |legacy| {
                            let plan = ParserPlan {
                                version: PLAN_FORMAT_VERSION,
                                root: NodeId(0),
                                nodes: vec![PlanNode::Eof],
                                constants: vec![],
                                source_map: vec![],
                                declared_limits: None,
                                metadata: Default::default(),
                            };
                            let mut host = RejectCallbacks;
                            let limits = ExecutionLimits::default();
                            let mut evaluator = Evaluator {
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
                                cursor_limit: Some(end_cursor),
                                layout: LayoutRuntimeState::default(),
                                layout_rollback_required: false,
                                observation_active: false,
                            };
                            let reply = if legacy {
                                before_case(&mut evaluator, &terms, start)
                            } else {
                                evaluator.eval_case_insensitive_literal(text, start)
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
                        };
                        assert_eq!(
                            run(false),
                            run(true),
                            "{input:?}/{text:?}/{start}/{end_cursor}/{bytes}"
                        );
                    }
                }
            }
        }
    }
    let owned =
        super::scan_case_folded_prefix("Straße!", &case_fold("STRASSE"), 0, "Straße!".len());
    assert_eq!(owned, (Some("Straße".to_owned()), "Straße".len()));
}
