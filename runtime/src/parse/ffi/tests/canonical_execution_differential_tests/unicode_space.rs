//! Existing Unicode whitespace outputs, rejection cases, and ownership.
use super::*;

pub(super) fn p50_parse_test_only_026_preserves_trace_trim_and_unicode_vspace_shared_plans() {
    let literal_text = string_arg("x");
    let literal = reml_std_parse_string_v1(&literal_text);
    let traced = reml_parse_trace(literal);
    reml_parse_parser_release(literal);
    let traced_plan = runtime_plan_from_ptr(traced).expect("trace keeps child plan");
    assert!(traced_plan
        .plan()
        .nodes
        .iter()
        .any(|node| matches!(node, PlanNode::Literal { text } if text == "x")));
    let traced_result =
        run_registered_plan(traced, "x", &RunConfig::default()).expect("trace shared plan runs");
    assert!(traced_result.diagnostics.is_null());
    assert_eq!(string_from_value(traced_result.value), Some("x".into()));
    unsafe { dec_ref(traced_result.value) };
    reml_parse_parser_release(traced);

    for reverse in [false, true] {
        let space = reml_std_parse_hspace0_v1();
        let body = reml_std_parse_string_v1(&literal_text);
        let parser = if reverse {
            reml_std_parse_trim_with_v1(body, space)
        } else {
            reml_std_parse_trim_v1(space, body)
        };
        reml_parse_parser_release(space);
        reml_parse_parser_release(body);
        let handle = runtime_plan_from_ptr(parser).expect("trim plan");
        assert!(handle
            .plan()
            .nodes
            .iter()
            .any(|node| matches!(node, PlanNode::SkipLeft { .. })));
        assert!(handle
            .plan()
            .nodes
            .iter()
            .any(|node| matches!(node, PlanNode::SkipRight { .. })));
        let result = run_registered_plan(parser, "  x  ", &RunConfig::default())
            .expect("trim shared plan runs");
        assert!(result.diagnostics.is_null());
        assert_eq!(string_from_value(result.value), Some("x".into()));
        unsafe { dec_ref(result.value) };
        reml_parse_parser_release(parser);
    }

    for (parser, property, value, input) in [
        (
            reml_std_parse_unicode_category_v1(&string_arg("uppercase-letter")),
            "general_category",
            "Lu",
            "A",
        ),
        (
            reml_std_parse_unicode_property_v1(&string_arg("white space")),
            "binary",
            "White_Space",
            "\u{3000}",
        ),
        (
            reml_std_parse_unicode_script_v1(&string_arg("hiragana")),
            "script",
            "Hiragana",
            "あ",
        ),
    ] {
        let handle = runtime_plan_from_ptr(parser).expect("Unicode shared plan");
        assert!(handle.plan().nodes.iter().any(|node| matches!(
            node,
            PlanNode::UnicodeClass {
                property: actual_property,
                value: actual_value,
                ..
            } if actual_property == property && actual_value == value
        )));
        let result = run_registered_plan(parser, input, &RunConfig::default())
            .expect("Unicode shared plan runs");
        assert!(result.diagnostics.is_null());
        unsafe { dec_ref(result.value) };
        reml_parse_parser_release(parser);
    }

    let unknown = reml_std_parse_unicode_script_v1(&string_arg("unknown-script"));
    let unknown_plan = runtime_plan_from_ptr(unknown).expect("unknown Unicode fail plan");
    assert!(unknown_plan.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::Fail { diagnostic }
            if diagnostic.code.as_ref() == "parse.unicode_script.unknown_name"
    )));
    let result = run_registered_plan(unknown, "A", &RunConfig::default())
        .expect("unknown Unicode name has fail plan");
    let error = parse_error_ref_from_ptr(result.diagnostics.cast()).expect("unknown diagnostic");
    assert_eq!(error.code, Some("parse.plan.failure"));
    assert_eq!(error.position.byte, 0);
    reml_parse_error_release(result.diagnostics.cast());
    reml_parse_parser_release(unknown);

    let vspace = reml_std_parse_vspace0_v1();
    let handle = runtime_plan_from_ptr(vspace).expect("vspace0 shared plan");
    assert!(handle.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::Whitespace {
            class: WhitespaceClass::Vertical,
            min: 0
        }
    )));
    for input in ["", "\r", "\n", "\r\n"] {
        let result = run_registered_plan(vspace, input, &RunConfig::default())
            .expect("vspace0 zero/CRLF shared plan runs");
        assert!(result.diagnostics.is_null(), "input={input:?}");
    }
    reml_parse_parser_release(vspace);
}

pub(super) fn p50_parse_test_only_019_whitespace_batches_match_shared_plan_boundaries() {
    let parser = reml_std_parse_whitespace_v1();
    let handle = runtime_plan_from_ptr(parser).expect("whitespace shared plan");
    assert!(handle.plan().nodes.iter().any(|node| matches!(
        node,
        PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 1
        }
    )));

    for input in [" \t\r\nx", "\u{3000}x"] {
        let reference = run(
            &parser_from_ptr(parser).expect("whitespace batch parser"),
            input,
            &RunConfig::default(),
        );
        assert!(reference.value.is_some(), "batch input={input:?}");
        assert_eq!(
            reference.span.expect("batch span").end.byte,
            input.len() - 1
        );

        let shared = run_registered_plan(parser, input, &RunConfig::default())
            .expect("whitespace shared plan runs");
        assert!(shared.diagnostics.is_null(), "shared input={input:?}");
        unsafe { dec_ref(shared.value) };
    }

    for input in ["", "x"] {
        let reference = run(
            &parser_from_ptr(parser).expect("whitespace batch parser"),
            input,
            &RunConfig::default(),
        );
        assert!(reference.value.is_none());
        let error = reference
            .diagnostics
            .first()
            .or(reference.legacy_error.as_ref())
            .expect("batch non-consuming failure");
        assert_eq!(error.position.byte, 0);

        let shared = run_registered_plan(parser, input, &RunConfig::default())
            .expect("whitespace shared failure");
        let error = parse_error_ref_from_ptr(shared.diagnostics.cast())
            .expect("shared non-consuming failure");
        assert_eq!(error.position.byte, 0);
        reml_parse_error_release(shared.diagnostics.cast());
    }

    let mut ascii = RunConfig::default();
    ascii.extensions.insert(
        "lex".into(),
        serde_json::Map::from_iter([(
            "profile".into(),
            serde_json::Value::String("ascii-compat".into()),
        )]),
    );
    let ascii_batch = run(
        &parser_from_ptr(parser).expect("whitespace batch parser"),
        "\u{3000}",
        &ascii,
    );
    assert!(
        ascii_batch.value.is_none(),
        "ascii-compat rejects Unicode-only whitespace in batch"
    );
    let ascii_shared =
        run_registered_plan(parser, "\u{3000}", &ascii).expect("whitespace ASCII shared failure");
    assert!(
        !ascii_shared.diagnostics.is_null(),
        "ascii-compat rejects Unicode-only whitespace in shared plan"
    );
    reml_parse_error_release(ascii_shared.diagnostics.cast());
    let ascii_success =
        run_registered_plan(parser, " \u{3000}", &ascii).expect("ASCII whitespace shared success");
    assert!(ascii_success.diagnostics.is_null());
    unsafe { dec_ref(ascii_success.value) };
    reml_parse_parser_release(parser);
}
