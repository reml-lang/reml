//! Projects registered plan results to native values, diagnostics, and locations using a read-only table of value owners.
use super::callback_carriers::OwnedValuePtr;
use super::error_ownership::{parse_error_into_ptr, register_structured_diagnostics};
use super::plan_value_projection::{
    materialize_runtime_plan_result_value, runtime_plan_value_to_ptr,
};
use super::reml_parse_result_t;
use crate::parse::combinator::{InputPosition, ParseError};
use reml_parse_plan::lexer::SourcePosition;
use reml_parse_plan::{
    render_diagnostics_human, CallbackError, PlanDiagnostic, PlanEnvelope, PlanValue,
};
use serde_json::Value;
use std::{collections::BTreeMap, ffi::c_void};

pub(super) fn project_runtime_plan_result(
    result: PlanEnvelope,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
    input: &str,
) -> reml_parse_result_t {
    let structured_diagnostics = result.diagnostics.clone();
    let projection = result
        .value
        .map(|value| materialize_runtime_plan_result_value(value, owned_values))
        .transpose();
    let value = projection
        .as_ref()
        .ok()
        .and_then(|value| *value)
        .unwrap_or(std::ptr::null_mut());
    let diagnostic = result
        .diagnostics
        .first()
        .map(|diagnostic| project_diagnostic(diagnostic, result.offset, input))
        .or_else(|| {
            projection
                .err()
                .map(|error| project_value_error(error, result.offset))
        });
    let diagnostics = diagnostic
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void;
    register_structured_diagnostics(diagnostics.cast(), structured_diagnostics);
    reml_parse_result_t { value, diagnostics }
}

fn diagnostic_text_position(input: &str, offset: usize) -> InputPosition {
    let mut position = InputPosition::from(SourcePosition::at(input, offset));
    // バイナリストリームには座標を計算する元テキストがない。
    position.byte = offset;
    position
}

pub(super) fn project_diagnostic(
    diagnostic: &PlanDiagnostic,
    result_offset: usize,
    input: &str,
) -> ParseError {
    let offset = diagnostic
        .primary_span
        .as_ref()
        .map(|span| span.start)
        .unwrap_or(result_offset);
    project_diagnostic_at(diagnostic, diagnostic_text_position(input, offset))
}

pub(super) fn project_diagnostic_at(
    diagnostic: &PlanDiagnostic,
    position: InputPosition,
) -> ParseError {
    let message = render_diagnostics_human(std::slice::from_ref(diagnostic));
    let mut error = ParseError::new(message, position)
        .with_code(runtime_plan_diagnostic_code(&diagnostic.code))
        .with_expected_tokens(diagnostic.expected.iter().cloned())
        .with_extension(
            "parse.plan.diagnostic",
            serde_json::to_value(diagnostic).unwrap_or(Value::Null),
        );
    for note in &diagnostic.notes {
        error = error.with_note(note.clone());
    }
    error
}

fn project_value_error(error: CallbackError, offset: usize) -> ParseError {
    ParseError::new(
        error.message,
        InputPosition {
            byte: offset,
            line: 1,
            column: 1,
        },
    )
    .with_code(runtime_plan_diagnostic_code(&error.code))
}

pub(super) fn runtime_parse_span_option_ptr(
    offset: usize,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> *mut c_void {
    runtime_parse_span_option_ptr_at(
        SourcePosition {
            byte: offset,
            line: 1,
            column: offset.saturating_add(1),
        },
        owned_values,
    )
}

pub(super) fn runtime_parse_span_option_ptr_at(
    end: SourcePosition,
    owned_values: &BTreeMap<String, OwnedValuePtr>,
) -> *mut c_void {
    let coordinate = |value| PlanValue::Int(i64::try_from(value).unwrap_or(i64::MAX));
    let position = || {
        PlanValue::Record(BTreeMap::from([
            ("byte".into(), coordinate(end.byte)),
            ("column".into(), coordinate(end.column)),
            ("line".into(), coordinate(end.line)),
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
        owned_values,
    )
    .unwrap_or(std::ptr::null_mut())
}
pub(super) fn runtime_plan_diagnostic_code(code: &str) -> &'static str {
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
        "parser.budget.ast_nodes" => "parser.budget.ast_nodes",
        "parser.budget.backtracks" => "parser.budget.backtracks",
        "parser.budget.memo_entries" => "parser.budget.memo_entries",
        "parse.resource.repeat_limit" => "parse.resource.repeat_limit",
        "parse.resource.recovery_scan_limit" => "parse.resource.recovery_scan_limit",
        "parse.resource.step_limit" => "parse.resource.step_limit",
        "parse.stream.v2.unsupported_plan" => "parse.stream.v2.unsupported_plan",
        _ => "parse.plan.failure",
    }
}

#[cfg(test)]
#[path = "plan_result_projection_tests.rs"]
mod tests;
