//! Existing parser control outputs, rejection cases, and ownership.
use super::*;

pub(super) fn repeat_validates_none_sentinel_and_finite_bounds_and_preserves_shared_plan() {
    assert_eq!(
        super::super::reml_parse_repeat_max_option_to_i64(std::ptr::null_mut()),
        -1
    );
    let boxed_max = unsafe { super::super::reml_box_i64(3) };
    assert_eq!(
        super::super::reml_parse_repeat_max_option_to_i64(boxed_max),
        3
    );
    unsafe { dec_ref(boxed_max) };
    assert_eq!(super::super::repeat_bounds(0, -1), Some((0, None)));
    assert_eq!(super::super::repeat_bounds(1, 3), Some((1, Some(3))));
    assert_eq!(super::super::repeat_bounds(-1, -1), None);
    assert_eq!(super::super::repeat_bounds(2, 1), None);
    assert_eq!(super::super::repeat_bounds(0, -2), None);

    let item = reml_std_parse_string_v1(&string_arg("a"));
    let parser = reml_parse_repeat(item, 1, 2);
    let plan = runtime_plan_from_ptr(parser).expect("repeat shared plan");
    assert!(plan.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::Repeat {
            min: 1,
            max: Some(2),
            ..
        }
    )));
    assert_reference_equivalent(parser, "aa!");
    assert_reference_equivalent(parser, "!");
    assert!(reml_parse_repeat(item, -1, -1).is_null());
    assert!(reml_parse_repeat(item, 2, 1).is_null());
    assert!(reml_parse_repeat(item, 0, -2).is_null());

    let empty = super::super::reml_parse_ok();
    let empty_repeat = reml_parse_repeat(empty, 0, -1);
    let legacy = run(
        &parser_from_ptr(empty_repeat).expect("empty repeat parser"),
        "",
        &RunConfig::default(),
    );
    assert_eq!(
        legacy.diagnostics[0].code,
        Some("parse.repeat.empty_success")
    );
    let canonical = run_registered_plan(empty_repeat, "", &RunConfig::default())
        .expect("empty repeat shared plan");
    let canonical_error = parse_error_ref_from_ptr(canonical.diagnostics.cast())
        .expect("canonical empty repeat must fail");
    assert_eq!(canonical_error.code, Some("parse.repeat.empty_success"));
    assert!(super::super::reml_parse_result_release(canonical));

    reml_parse_parser_release(parser);
    reml_parse_parser_release(item);
    reml_parse_parser_release(empty_repeat);
    reml_parse_parser_release(empty);
}

pub(super) fn primitive_repetition_control_and_utf8_match_reference_execution() {
    let utf8 = "あ";
    let utf8_arg = string_arg(utf8);
    let literal = reml_std_parse_string_v1(&utf8_arg);
    assert_reference_equivalent(literal, "あx");
    assert_reference_equivalent(literal, "い");

    let digits = reml_std_parse_int10_v1();
    let repeated = reml_parse_many(digits);
    assert_reference_equivalent(repeated, "12x");
    assert_reference_equivalent(repeated, "x");

    let a_arg = string_arg("a");
    let b_arg = string_arg("b");
    let a = reml_std_parse_string_v1(&a_arg);
    let b = reml_std_parse_string_v1(&b_arg);
    let cut_a = reml_parse_cut(a);
    let committed = reml_parse_or(cut_a, b);
    assert_reference_equivalent(committed, "b");

    let attempt_a = reml_parse_attempt(a);
    let attempted = reml_parse_or(attempt_a, b);
    assert_reference_equivalent(attempted, "b");

    for parser in [
        literal, digits, repeated, a, b, cut_a, committed, attempt_a, attempted,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_001_attempt_bol_and_between_preserve_boundary_semantics() {
    let a = reml_std_parse_string_v1(&string_arg("a"));
    let b = reml_std_parse_string_v1(&string_arg("b"));
    let sequence = reml_parse_then(a, b);
    let attempted = reml_parse_attempt(sequence);
    let fallback = reml_std_parse_string_v1(&string_arg("a"));
    let choice = reml_parse_or(attempted, fallback);
    let backtracked = run(
        &parser_from_ptr(choice).expect("attempt choice"),
        "a",
        &RunConfig::default(),
    );
    assert!(backtracked.value.is_some());

    let bol = super::super::reml_std_parse_bol_v1();
    let start = run(
        &parser_from_ptr(bol).expect("bol parser"),
        "x",
        &RunConfig::default(),
    );
    assert!(start.value.is_some());
    let prefix = reml_std_parse_string_v1(&string_arg("x"));
    let not_bol = super::super::reml_parse_skip_l(prefix, bol);
    let middle = run(
        &parser_from_ptr(not_bol).expect("non-bol parser"),
        "x",
        &RunConfig::default(),
    );
    assert!(middle.value.is_none());
    let ending = super::super::reml_std_parse_line_ending_v1();
    let after_ending = super::super::reml_parse_skip_l(ending, bol);
    let next_line = run(
        &parser_from_ptr(after_ending).expect("bol after CRLF"),
        "\r\nx",
        &RunConfig::default(),
    );
    assert!(next_line.value.is_some());

    let open = reml_std_parse_string_v1(&string_arg("("));
    let body = reml_std_parse_string_v1(&string_arg("v"));
    let close = reml_std_parse_string_v1(&string_arg(")"));
    let between = reml_parse_between(open, body, close);
    let value = run(
        &parser_from_ptr(between).expect("between parser"),
        "(v)",
        &RunConfig::default(),
    );
    assert_eq!(
        value.value.and_then(|value| string_from_value(value.ptr())),
        Some("v".into())
    );

    for parser in [
        a,
        b,
        sequence,
        attempted,
        fallback,
        choice,
        bol,
        prefix,
        not_bol,
        ending,
        after_ending,
        open,
        body,
        close,
        between,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn between_lowers_to_shared_plan_and_preserves_middle_value() {
    let open_text = string_arg("(");
    let close_text = string_arg(")");
    let open = reml_std_parse_string_v1(&open_text);
    let middle = reml_std_parse_int10_v1();
    let close = reml_std_parse_string_v1(&close_text);
    let parser = reml_parse_between(open, middle, close);
    let handle = runtime_plan_from_ptr(parser).expect("registered between plan");
    let canonical = execute_shared_plan(
        handle.plan(),
        "(42)",
        &PlanVerifyLimits::default(),
        &PlanExecutionLimits::default(),
        &mut RejectCallbacks,
    );
    assert_eq!(canonical.value, Some(PlanValue::Text("42".into())));
    assert_eq!(canonical.offset, 4);

    for parser in [open, middle, close, parser] {
        reml_parse_parser_release(parser);
    }
}
