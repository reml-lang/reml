//! Compares diagnostics, native result ownership, and positions with the original projection.
use super::super::error_ownership::{parse_error_ref_from_ptr, structured_diagnostics_json};
use super::super::runtime_plans::primitive_runtime_plan;
use super::super::{
    dec_ref, reml_box_i64, reml_parse_result_release, reml_unbox_i64, ParseValue, RuntimePlanHandle,
};
use super::*;
use reml_parse_plan::PlanNode;
fn before_project_runtime_plan_result(
    result: PlanEnvelope,
    handle: &RuntimePlanHandle,
    input: &str,
) -> reml_parse_result_t {
    let structured_diagnostics = result.diagnostics.clone();
    let projection = result
        .value
        .map(|value| materialize_runtime_plan_result_value(value, handle.values()))
        .transpose();
    let value = projection
        .as_ref()
        .ok()
        .and_then(|value| *value)
        .unwrap_or(std::ptr::null_mut());
    let diagnostic = result
        .diagnostics
        .first()
        .map(|diagnostic| {
            let offset = diagnostic
                .primary_span
                .as_ref()
                .map(|span| span.start)
                .unwrap_or(result.offset);
            let mut safe_offset = offset.min(input.len());
            while !input.is_char_boundary(safe_offset) {
                safe_offset -= 1;
            }
            let prefix = input[..safe_offset]
                .replace("\r\n", "\n")
                .replace('\r', "\n");
            let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
            let column = prefix
                .rsplit_once('\n')
                .map(|(_, tail)| tail.chars().count() + 1)
                .unwrap_or_else(|| prefix.chars().count() + 1);
            let message = render_diagnostics_human(std::slice::from_ref(diagnostic));
            let mut error = ParseError::new(
                message,
                InputPosition {
                    byte: offset,
                    line,
                    column,
                },
            )
            .with_code(before_runtime_plan_diagnostic_code(&diagnostic.code))
            .with_expected_tokens(diagnostic.expected.iter().cloned())
            .with_extension(
                "parse.plan.diagnostic",
                serde_json::to_value(diagnostic).unwrap_or(Value::Null),
            );
            for note in &diagnostic.notes {
                error = error.with_note(note.clone());
            }
            error
        })
        .or_else(|| {
            projection.err().map(|error| {
                ParseError::new(
                    error.message,
                    InputPosition {
                        byte: result.offset,
                        line: 1,
                        column: 1,
                    },
                )
                .with_code(before_runtime_plan_diagnostic_code(&error.code))
            })
        });
    let diagnostics = diagnostic
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void;
    register_structured_diagnostics(diagnostics.cast(), structured_diagnostics);
    reml_parse_result_t { value, diagnostics }
}

fn before_runtime_parse_span_option_ptr(offset: usize, handle: &RuntimePlanHandle) -> *mut c_void {
    let byte = i64::try_from(offset).unwrap_or(i64::MAX);
    let column = byte.saturating_add(1);
    let position = || {
        PlanValue::Record(BTreeMap::from([
            ("byte".into(), PlanValue::Int(byte)),
            ("column".into(), PlanValue::Int(column)),
            ("line".into(), PlanValue::Int(1)),
        ]))
    };
    runtime_plan_value_to_ptr(
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Record(BTreeMap::from([
                ("end".into(), position()),
                (
                    "start".into(),
                    PlanValue::Record(BTreeMap::from([
                        ("byte".into(), PlanValue::Int(0)),
                        ("column".into(), PlanValue::Int(1)),
                        ("line".into(), PlanValue::Int(1)),
                    ])),
                ),
            ]))],
        },
        handle.values(),
    )
    .unwrap_or(std::ptr::null_mut())
}

fn before_runtime_plan_diagnostic_code(code: &str) -> &'static str {
    match code {
        "parse.expected" => "parse.expected",
        "parse.integer.out_of_range" => "parse.integer.out_of_range",
        "parse.binary.incomplete" => "parse.binary.incomplete",
        "parse.binary.bit_pattern_mismatch" => "parse.binary.bit_pattern_mismatch",
        "parse.binary.checksum_mismatch" => "parse.binary.checksum_mismatch",
        "parse.binary.offset_overflow" => "parse.binary.offset_overflow",
        "parse.binary.integer_overflow" => "parse.binary.integer_overflow",
        "parse.binary.length_overflow" => "parse.binary.length_overflow",
        "parse.binary.length_limit_exceeded" => "parse.binary.length_limit_exceeded",
        "parse.binary.magic_mismatch" => "parse.binary.magic_mismatch",
        "parse.binary.non_zero_padding" => "parse.binary.non_zero_padding",
        "parse.binary.substream_remaining" => "parse.binary.substream_remaining",
        "parse.binary.varint_incomplete" => "parse.binary.varint_incomplete",
        "parse.binary.varint_non_canonical" => "parse.binary.varint_non_canonical",
        "parse.binary.varint_overflow" => "parse.binary.varint_overflow",
        "parse.binary.varint_too_long" => "parse.binary.varint_too_long",
        "parse.plan.callback_capability_required" => "parse.plan.callback_capability_required",
        "parse.plan.callback_output_type_mismatch" => "parse.plan.callback_output_type_mismatch",
        "parse.plan.callback_unavailable" => "parse.plan.callback_unavailable",
        "parse.plan.constant_budget_exceeded" => "parse.plan.constant_budget_exceeded",
        "parse.plan.constant_out_of_bounds" => "parse.plan.constant_out_of_bounds",
        "parse.plan.cycle" => "parse.plan.cycle",
        "parse.plan.depth_budget_exceeded" => "parse.plan.depth_budget_exceeded",
        "parse.plan.edge_budget_exceeded" => "parse.plan.edge_budget_exceeded",
        "parse.plan.empty" => "parse.plan.empty",
        "parse.plan.invalid_bit_fields" => "parse.plan.invalid_bit_fields",
        "parse.plan.invalid_bit_pattern" => "parse.plan.invalid_bit_pattern",
        "parse.plan.invalid_bit_pattern_padding" => "parse.plan.invalid_bit_pattern_padding",
        "parse.plan.invalid_radix" => "parse.plan.invalid_radix",
        "parse.plan.invalid_repeat_bounds" => "parse.plan.invalid_repeat_bounds",
        "parse.plan.invalid_recovery_strategy" => "parse.plan.invalid_recovery_strategy",
        "parse.plan.input_kind_mismatch" => "parse.plan.input_kind_mismatch",
        "parse.plan.node_budget_exceeded" => "parse.plan.node_budget_exceeded",
        "parse.plan.node_out_of_bounds" => "parse.plan.node_out_of_bounds",
        "parse.plan.resource_limit_invalid" => "parse.plan.resource_limit_invalid",
        "parse.plan.source_map_budget_exceeded" => "parse.plan.source_map_budget_exceeded",
        "parse.plan.source_map_duplicate" => "parse.plan.source_map_duplicate",
        "parse.plan.source_map_invalid" => "parse.plan.source_map_invalid",
        "parse.plan.source_map_node_out_of_bounds" => "parse.plan.source_map_node_out_of_bounds",
        "parse.plan.type_mismatch" => "parse.plan.type_mismatch",
        "parse.plan.unknown_operation" => "parse.plan.unknown_operation",
        "parse.plan.value_capability_required" => "parse.plan.value_capability_required",
        "parse.plan.value_non_finite" => "parse.plan.value_non_finite",
        "parse.plan.version_unsupported" => "parse.plan.version_unsupported",
        "parse.recovered.default" => "parse.recovered.default",
        "parse.recovered.insert" => "parse.recovered.insert",
        "parse.recovered.delete" => "parse.recovered.delete",
        "parse.recovered.skip" => "parse.recovered.skip",
        "parse.repeat.empty_success" => "parse.repeat.empty_success",
        "parse.resource.depth_limit" => "parse.resource.depth_limit",
        "parse.resource.diagnostic_limit" => "parse.resource.diagnostic_limit",
        "parse.resource.input_limit" | "parser.budget.input_bytes" => "parser.budget.input_bytes",
        "parse.resource.repeat_limit" => "parse.resource.repeat_limit",
        "parse.resource.recovery_scan_limit" => "parse.resource.recovery_scan_limit",
        "parse.resource.step_limit" => "parse.resource.step_limit",
        _ => "parse.plan.failure",
    }
}

const OLD_CODES: &[&str] = &[
    "parse.expected",
    "parse.integer.out_of_range",
    "parse.binary.incomplete",
    "parse.binary.bit_pattern_mismatch",
    "parse.binary.checksum_mismatch",
    "parse.binary.offset_overflow",
    "parse.binary.integer_overflow",
    "parse.binary.length_overflow",
    "parse.binary.length_limit_exceeded",
    "parse.binary.magic_mismatch",
    "parse.binary.non_zero_padding",
    "parse.binary.substream_remaining",
    "parse.binary.varint_incomplete",
    "parse.binary.varint_non_canonical",
    "parse.binary.varint_overflow",
    "parse.binary.varint_too_long",
    "parse.plan.callback_capability_required",
    "parse.plan.callback_output_type_mismatch",
    "parse.plan.callback_unavailable",
    "parse.plan.constant_budget_exceeded",
    "parse.plan.constant_out_of_bounds",
    "parse.plan.cycle",
    "parse.plan.depth_budget_exceeded",
    "parse.plan.edge_budget_exceeded",
    "parse.plan.empty",
    "parse.plan.invalid_bit_fields",
    "parse.plan.invalid_bit_pattern",
    "parse.plan.invalid_bit_pattern_padding",
    "parse.plan.invalid_radix",
    "parse.plan.invalid_repeat_bounds",
    "parse.plan.invalid_recovery_strategy",
    "parse.plan.input_kind_mismatch",
    "parse.plan.node_budget_exceeded",
    "parse.plan.node_out_of_bounds",
    "parse.plan.resource_limit_invalid",
    "parse.plan.source_map_budget_exceeded",
    "parse.plan.source_map_duplicate",
    "parse.plan.source_map_invalid",
    "parse.plan.source_map_node_out_of_bounds",
    "parse.plan.type_mismatch",
    "parse.plan.unknown_operation",
    "parse.plan.value_capability_required",
    "parse.plan.value_non_finite",
    "parse.plan.version_unsupported",
    "parse.recovered.default",
    "parse.recovered.insert",
    "parse.recovered.delete",
    "parse.recovered.skip",
    "parse.repeat.empty_success",
    "parse.resource.depth_limit",
    "parse.resource.diagnostic_limit",
    "parse.resource.input_limit",
    "parser.budget.input_bytes",
    "parse.resource.repeat_limit",
    "parse.resource.recovery_scan_limit",
    "parse.resource.step_limit",
    "parse.plan.failure",
    "",
    "unknown",
    "PARSE.EXPECTED",
];
fn envelope(
    value: Option<PlanValue>,
    diagnostics: Vec<PlanDiagnostic>,
    offset: usize,
) -> PlanEnvelope {
    PlanEnvelope {
        schema: "reml.parse-plan/1".into(),
        status: reml_parse_plan::PlanStatus::Success,
        value,
        offset,
        consumed: true,
        committed: false,
        recovered: false,
        execution_started: true,
        diagnostics,
        metrics: reml_parse_plan::ExecutionMetrics::default(),
    }
}
fn observe(result: reml_parse_result_t) -> String {
    let output = format!(
        "{:?}:{:?}:{}",
        ParseValue(result.value),
        parse_error_ref_from_ptr(result.diagnostics.cast()),
        structured_diagnostics_json(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    output
}
fn diagnostic(code: &str, span: Option<usize>) -> PlanDiagnostic {
    serde_json::from_value(serde_json::json!({"code":code,"message":"位置と診断", "expected":["あ","x"], "notes":["最初","次"], "primary_span":span.map(|n| serde_json::json!({"start":n,"end":n}))})).unwrap()
}
#[test]
fn result_projection_matches_diagnostic_positions_priority_and_opaque_ownership() {
    let mut handle = primitive_runtime_plan(PlanNode::Value {
        value: PlanValue::Unit,
    });
    handle.test_state_mut().values.insert(
        "known".into(),
        OwnedValuePtr::from_owned(unsafe { reml_box_i64(42) }).unwrap(),
    );
    let values = [
        None,
        Some(PlanValue::Unit),
        Some(PlanValue::Bool(true)),
        Some(PlanValue::Char('あ')),
        Some(PlanValue::Int(-42)),
        Some(PlanValue::Float(0.5)),
        Some(PlanValue::Text("é😀".into())),
        Some(PlanValue::Variant {
            tag: "None".into(),
            values: vec![],
        }),
        Some(PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Int(5)],
        }),
        Some(PlanValue::Opaque {
            identity: "known".into(),
            capability: "parse.value.opaque".into(),
        }),
        Some(PlanValue::Opaque {
            identity: "missing".into(),
            capability: "parse.value.opaque".into(),
        }),
    ];
    for value in values {
        for input in ["", "あ", "é\n😀x", "a\r\nあ"] {
            for offset in [0, 1, 2, 3, 7, usize::MAX] {
                for diagnostics in [
                    vec![],
                    vec![diagnostic("parse.expected", None)],
                    vec![
                        diagnostic("未知code", Some(offset)),
                        diagnostic("parse.resource.step_limit", Some(0)),
                    ],
                ] {
                    let result = envelope(value.clone(), diagnostics, offset);
                    assert_eq!(
                        observe(before_project_runtime_plan_result(
                            result.clone(),
                            &handle,
                            input
                        )),
                        observe(project_runtime_plan_result(result, handle.values(), input)),
                        "input={input:?}/offset={offset}"
                    );
                }
            }
        }
    }
    assert_eq!(
        unsafe { reml_unbox_i64(handle.values()["known"].as_ptr()) },
        42
    );
}
#[test]
fn span_projection_and_stable_codes_match_legacy_mapping() {
    let handle = primitive_runtime_plan(PlanNode::Value {
        value: PlanValue::Unit,
    });
    for offset in [0, 1, 3, usize::MAX] {
        let before = before_runtime_parse_span_option_ptr(offset, &handle);
        let current = runtime_parse_span_option_ptr(offset, handle.values());
        assert_eq!(
            format!("{:?}", ParseValue(before)),
            format!("{:?}", ParseValue(current))
        );
        unsafe {
            dec_ref(before);
            dec_ref(current);
        }
    }
    for code in OLD_CODES {
        assert_eq!(
            before_runtime_plan_diagnostic_code(code),
            runtime_plan_diagnostic_code(code)
        );
    }
}
#[test]
fn result_projection_timing_comparison_preserves_native_results() {
    use std::{hint::black_box, time::Instant};
    let handle = primitive_runtime_plan(PlanNode::Value {
        value: PlanValue::Unit,
    });
    let result = envelope(Some(PlanValue::Text("あ😀".into())), vec![], 7);
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut sums = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            for _ in 0..2000 {
                let projected = if index == 0 {
                    before_project_runtime_plan_result(result.clone(), &handle, "あ😀")
                } else {
                    project_runtime_plan_result(result.clone(), handle.values(), "あ😀")
                };
                sums[index] += black_box(observe(projected).len());
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(sums[0], sums[1]);
        println!(
            "CMR_PLAN_RESULT_PERF round={round} before_ns={} current_ns={} bytes={}",
            times[0], times[1], sums[0]
        );
    }
}
