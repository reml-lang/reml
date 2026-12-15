//! Compares budgets, EOF, diagnostics, and owned results with the original execution path.
use super::super::error_ownership::{parse_error_ref_from_ptr, structured_diagnostics_json};
use super::super::runtime_plans::primitive_runtime_plan;
use super::super::{
    parser_into_ptr_with_plan, reml_box_i64, reml_parse_parser_release, reml_parse_result_release,
    OwnedClosurePtr, OwnedValuePtr, ParseValue,
};
use super::*;
use crate::parse::combinator;
use reml_parse_plan::{compose_binary, NodeId, ParserRule, PlanEnvelope, PlanNode, ValueKind};
fn before_run_registered_plan_with_offset(
    parser: *mut reml_parse_parser_t,
    input: &str,
    config: &RunConfig,
    partial: bool,
) -> Option<(reml_parse_result_t, usize)> {
    let mut handle = runtime_plan_from_ptr(parser)?;
    let mut capabilities = BTreeSet::new();
    if !handle.callbacks().is_empty() {
        capabilities.insert("parse.callback.opaque".into());
    }
    if !handle.values().is_empty() {
        capabilities.insert("parse.value.opaque".into());
    }
    let verify_limits = PlanVerifyLimits {
        capabilities,
        ..PlanVerifyLimits::default()
    };
    let execution_limits = execution_limits(config);
    if let Some(entry_rule) = handle.entry_rule().filter(|_| !handle.rules().is_empty()) {
        let mut rule_plan = RuleParserPlan {
            version: RULE_PLAN_FORMAT_VERSION,
            entry_rule,
            input_kind: InputKind::Text,
            plan: handle.plan().clone(),
            rules: handle.rules().clone(),
        };
        if config.require_eof && !partial {
            let original_entry = rule_plan.entry_rule;
            let reference = NodeId(rule_plan.plan.nodes.len() as u32);
            rule_plan.plan.nodes.push(PlanNode::RuleRef {
                rule: original_entry,
            });
            let eof = NodeId(rule_plan.plan.nodes.len() as u32);
            rule_plan.plan.nodes.push(PlanNode::Eof);
            let root = NodeId(rule_plan.plan.nodes.len() as u32);
            rule_plan.plan.nodes.push(PlanNode::SkipRight {
                left: reference,
                right: eof,
            });
            let synthetic = RuleId(
                rule_plan
                    .rules
                    .iter()
                    .map(|rule| rule.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1),
            );
            rule_plan.rules.push(ParserRule {
                id: synthetic,
                name: "@require_eof".into(),
                input_kind: InputKind::Text,
                root: Some(root),
                output: ValueKind::Any,
                callback: None,
            });
            rule_plan.entry_rule = synthetic;
        }
        let result = execute_rule_plan(
            &rule_plan,
            input,
            &verify_limits,
            &execution_limits,
            &mut RuntimePlanCallbackHost::from_handle(&mut handle),
        );
        let offset = result.offset.min(input.len());
        return Some((project_runtime_plan_result(result, &handle, input), offset));
    }
    let plan = if config.require_eof && !partial {
        compose_binary(
            handle.plan().clone(),
            primitive_runtime_plan(PlanNode::Eof).into_plan(),
            |left, right| PlanNode::SkipRight { left, right },
        )
    } else {
        handle.plan().clone()
    };
    let result = execute_shared_plan(
        &plan,
        input,
        &verify_limits,
        &execution_limits,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    let offset = result.offset.min(input.len());
    Some((project_runtime_plan_result(result, &handle, input), offset))
}

fn before_run_registered_byte_plan(
    parser: *mut reml_parse_parser_t,
    input: &[u8],
    config: &RunConfig,
) -> Option<reml_parse_result_t> {
    let mut handle = runtime_plan_from_ptr(parser)?;
    let mut capabilities = BTreeSet::new();
    if !handle.callbacks().is_empty() {
        capabilities.insert("parse.callback.opaque".into());
    }
    if !handle.values().is_empty() {
        capabilities.insert("parse.value.opaque".into());
    }
    let verify_limits = PlanVerifyLimits {
        capabilities,
        ..PlanVerifyLimits::default()
    };
    let execution_limits = execution_limits(config);
    let plan = if config.require_eof {
        compose_binary(
            handle.plan().clone(),
            primitive_runtime_plan(PlanNode::Eof).into_plan(),
            |left, right| PlanNode::SkipRight { left, right },
        )
    } else {
        handle.plan().clone()
    };
    let result = execute_shared_byte_plan(
        &plan,
        input,
        &verify_limits,
        &execution_limits,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    );
    let placeholder = "\0".repeat(input.len());
    Some(project_runtime_plan_result(result, &handle, &placeholder))
}

fn before_runtime_observation_limits(
    handle: &RuntimePlanHandle,
    config: &RunConfig,
) -> (PlanVerifyLimits, PlanExecutionLimits) {
    let mut capabilities = BTreeSet::new();
    if !handle.callbacks().is_empty() {
        capabilities.insert("parse.callback.opaque".into());
    }
    if !handle.values().is_empty() {
        capabilities.insert("parse.value.opaque".into());
    }
    (
        PlanVerifyLimits {
            capabilities,
            ..PlanVerifyLimits::default()
        },
        execution_limits(config),
    )
}

fn observe(result: Option<reml_parse_result_t>, offset: usize) -> String {
    let Some(result) = result else {
        return "未登録".into();
    };
    let output = format!(
        "{offset}:{:?}:{:?}:{}",
        ParseValue(result.value),
        parse_error_ref_from_ptr(result.diagnostics.cast()),
        structured_diagnostics_json(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    output
}
fn observe_text(result: Option<(reml_parse_result_t, usize)>) -> String {
    match result {
        Some((result, offset)) => observe(Some(result), offset),
        None => observe(None, 0),
    }
}
fn configs() -> Vec<RunConfig> {
    let mut configs = vec![RunConfig::default()];
    for extension in [
        serde_json::json!({"max_steps": 0}),
        serde_json::json!({"max_input_bytes": 1}),
        serde_json::json!({"max_depth": 0}),
        serde_json::json!({"max_diagnostics": 0}),
    ] {
        let mut config = RunConfig::default();
        config.extensions.insert(
            "limits".into(),
            extension.as_object().cloned().unwrap_or_default(),
        );
        configs.push(config);
    }
    configs
}
#[test]
fn plan_execution_reports_invalid_limits_and_preserves_capability_and_lexical_profiles() {
    let mut handle = primitive_runtime_plan(PlanNode::Literal { text: "a".into() });
    for shape in 0..4 {
        if shape & 1 != 0 {
            handle.test_state_mut().callbacks.insert(
                "未解決callback".into(),
                OwnedClosurePtr::from_borrowed(std::ptr::null_mut()),
            );
        } else {
            handle.test_state_mut().callbacks.clear();
        }
        if shape & 2 != 0 {
            handle.test_state_mut().values.insert(
                "値".into(),
                OwnedValuePtr::from_owned(unsafe { reml_box_i64(42) }).unwrap(),
            );
        } else {
            handle.test_state_mut().values.clear();
        }
        for limits in [
            Value::Null,
            serde_json::json!({}),
            serde_json::json!({"max_steps": 0, "max_depth": 0, "max_ast_nodes": 2, "max_input_bytes": 3, "max_expected_items": 4, "max_context_depth": 5, "max_recovery_scan": 6}),
            serde_json::json!({"max_steps": -1, "max_depth": "wrong", "max_diagnostics": 7}),
            serde_json::json!({"max_diagnostics": 0}),
        ] {
            for recover in [
                Value::Null,
                serde_json::json!({"mode":"CoLLeCt", "max_diagnostics":9}),
                serde_json::json!({"mode":"fail_fast", "max_diagnostics": -1}),
            ] {
                for lex in [
                    Value::Null,
                    serde_json::json!({"profile":"ascii-compat"}),
                    serde_json::json!({"identifier_profile":"ascii-compat"}),
                    serde_json::json!({"profile":"unicode","identifier_profile":"ascii-compat"}),
                ] {
                    let mut config = RunConfig::default();
                    config.extensions.insert(
                        "limits".into(),
                        limits.clone().as_object().cloned().unwrap_or_default(),
                    );
                    config.extensions.insert(
                        "recover".into(),
                        recover.clone().as_object().cloned().unwrap_or_default(),
                    );
                    config
                        .extensions
                        .insert("lex".into(), lex.as_object().cloned().unwrap_or_default());
                    let (verify, binary) = before_runtime_observation_limits(&handle, &config);
                    assert_eq!(
                        (verify.clone(), binary.clone()),
                        runtime_observation_limits(&handle, &config)
                    );
                    assert_eq!(
                        verify,
                        verification_limits(
                            !handle.callbacks().is_empty(),
                            !handle.values().is_empty()
                        )
                    );
                    assert_eq!(binary, execution_limits(&config));
                    let text = execution_limits(&config);
                    assert_eq!(
                        text.configuration_failure().is_some(),
                        limits.get("max_steps") == Some(&Value::from(-1))
                    );
                    if let Some(value) = limits.get("max_ast_nodes").and_then(Value::as_u64) {
                        assert_eq!(text.max_ast_nodes, value);
                    }
                    assert_eq!(text.recovery_enabled, recovery_enabled(&config));
                    assert_eq!(text.ascii_whitespace_only, ascii_whitespace_only(&config));
                }
            }
        }
    }
}
#[test]
fn text_rule_partial_and_byte_plans_match_legacy_values_diagnostics_and_offsets() {
    for node in [
        PlanNode::Literal { text: "a".into() },
        PlanNode::Literal { text: "あ".into() },
        PlanNode::Unknown,
    ] {
        for rule_id in [None, Some(0), Some(u32::MAX)] {
            let mut handle = primitive_runtime_plan(node.clone());
            if let Some(id) = rule_id {
                handle.test_state_mut().rules.push(ParserRule {
                    id: RuleId(id),
                    name: "r".into(),
                    input_kind: InputKind::Text,
                    root: Some(NodeId(0)),
                    output: ValueKind::Any,
                    callback: None,
                });
                *handle.test_state_mut().entry_rule = Some(RuleId(id));
            }
            let parser = parser_into_ptr_with_plan(combinator::fail("未登録経路"), handle);
            for mut config in configs() {
                for require_eof in [false, true] {
                    config.require_eof = require_eof;
                    for partial in [false, true] {
                        for input in ["", "a", "ab", "あ", "あx", "\nあ"] {
                            assert_eq!(
                                observe_text(before_run_registered_plan_with_offset(
                                    parser, input, &config, partial
                                )),
                                observe_text(run_registered_plan_with_offset(
                                    parser, input, &config, partial
                                )),
                                "{rule_id:?}/{require_eof}/{partial}/{input:?}"
                            );
                        }
                    }
                }
            }
            reml_parse_parser_release(parser);
        }
    }
    for node in [
        PlanNode::ByteAny,
        PlanNode::ByteLiteral { byte: 42 },
        PlanNode::Unknown,
    ] {
        let parser =
            parser_into_ptr_with_plan(combinator::fail("byte専用"), primitive_runtime_plan(node));
        for mut config in configs() {
            for eof in [false, true] {
                config.require_eof = eof;
                for input in [&[][..], &[42][..], &[0, 42][..], &[42, 255][..]] {
                    assert_eq!(
                        observe(before_run_registered_byte_plan(parser, input, &config), 0),
                        observe(run_registered_byte_plan(parser, input, &config), 0)
                    );
                }
            }
        }
        reml_parse_parser_release(parser);
    }
    assert_eq!(
        observe_text(before_run_registered_plan_with_offset(
            std::ptr::null_mut(),
            "a",
            &RunConfig::default(),
            false
        )),
        observe_text(run_registered_plan_with_offset(
            std::ptr::null_mut(),
            "a",
            &RunConfig::default(),
            false
        ))
    );
}
#[test]
fn plan_execution_timing_comparison_preserves_owned_results() {
    use std::{hint::black_box, time::Instant};
    let parser = parser_into_ptr_with_plan(
        combinator::fail("未登録経路"),
        primitive_runtime_plan(PlanNode::Literal { text: "あ".into() }),
    );
    let config = RunConfig::default();
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut sums = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            for _ in 0..2000 {
                let result = if index == 0 {
                    before_run_registered_plan_with_offset(parser, "あ", &config, false)
                } else {
                    run_registered_plan_with_offset(parser, "あ", &config, false)
                };
                sums[index] += black_box(observe_text(result).len());
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(sums[0], sums[1]);
        println!(
            "CMR_PLAN_EXEC_PERF round={round} before_ns={} current_ns={} bytes={}",
            times[0], times[1], sums[0]
        );
    }
    reml_parse_parser_release(parser);
}

// Preserve the original fixture's private signature and use the new projection that takes only the value table.
fn project_runtime_plan_result(
    result: PlanEnvelope,
    handle: &RuntimePlanHandle,
    input: &str,
) -> reml_parse_result_t {
    super::project_runtime_plan_result(result, handle.values(), input)
}
