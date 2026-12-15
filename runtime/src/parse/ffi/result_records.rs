//! Builds native diagnostic, ParseResult, and unconsumed Input records and releases local child owners.
use super::result_ownership::{reml_parse_result_span, reml_private_parse_result_recovered_v1};
use super::{
    box_string_from_str, dec_ref, field_ptr, list_push_back_owned_local, make_span,
    parse_error_ref_from_ptr, reml_box_bool, reml_box_i64, reml_parse_error_release,
    reml_parse_result_t, reml_private_diagnostic_register, reml_record_from,
    reml_source_metadata_register_record, reml_string_t, string_value_from_str, List_u002Eempty,
};
use crate::parse::combinator::{InputPosition, ParseError};
use reml_parse_plan::lexer::SourcePosition;
use std::ffi::c_void;

#[no_mangle]
pub extern "C" fn reml_private_parse_record_first_message_v1(result: *mut c_void) -> reml_string_t {
    // ParseResult's legacy_error field owns the first diagnostic snapshot.
    let error = field_ptr(result, 1);
    let snapshot = unsafe { crate::time::carrier::error_diagnostic_snapshot(error) };
    let message = snapshot
        .as_ref()
        .and_then(|diagnostic| diagnostic.get("message"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    string_value_from_str(message)
}

pub(crate) fn make_parse_error_value(error: &ParseError) -> *mut c_void {
    let mut fields: [*mut c_void; 0] = [];
    let record = unsafe { reml_record_from(0, fields.as_mut_ptr()) };
    let diagnostic = error.to_guard_diagnostic();
    let snapshot = serde_json::json!({
        "code": diagnostic.code,
        "domain": diagnostic.domain,
        "severity": diagnostic.severity,
        "message": diagnostic.message,
        "notes": diagnostic.notes.iter().map(|note| &note.message).collect::<Vec<_>>(),
        "extensions": diagnostic.extensions,
        "audit_metadata": diagnostic.audit_metadata,
    })
    .to_string();
    unsafe {
        reml_private_diagnostic_register(record, snapshot.as_ptr(), snapshot.len() as i64);
    }
    record
}

fn make_parse_result_record(
    result: reml_parse_result_t,
    input: &str,
    consumed_offset: Option<usize>,
) -> *mut c_void {
    let span = make_result_span(input, consumed_offset);
    let record = parse_result_record_with_span(result, span);
    unsafe {
        dec_ref(span);
        dec_ref(result.value);
    }
    reml_parse_error_release(result.diagnostics.cast());
    record
}

pub(super) fn stream_parse_result_record(result: reml_parse_result_t) -> *mut c_void {
    parse_result_record_with_span(result, reml_parse_result_span(result))
}

fn parse_result_record_with_span(result: reml_parse_result_t, span: *mut c_void) -> *mut c_void {
    let error = parse_error_ref_from_ptr(result.diagnostics.cast()).cloned();
    let mut diagnostics = unsafe { List_u002Eempty() };
    if let Some(error) = error.as_ref() {
        let value = make_parse_error_value(error);
        diagnostics = unsafe { list_push_back_owned_local(diagnostics, value) };
        unsafe { dec_ref(value) };
    }
    let legacy_error = error
        .as_ref()
        .map_or(std::ptr::null_mut(), make_parse_error_value);
    let recovered =
        unsafe { reml_box_bool(u8::from(reml_private_parse_result_recovered_v1(result))) };
    let mut fields = [diagnostics, legacy_error, recovered, span, result.value];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"diagnostics\x1flegacy_error\x1frecovered\x1fspan\x1fvalue";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(diagnostics);
        dec_ref(legacy_error);
        dec_ref(recovered);
    }
    record
}
pub(super) fn make_result_span(input: &str, consumed_offset: Option<usize>) -> *mut c_void {
    consumed_offset.map_or(std::ptr::null_mut(), |offset| {
        let position = input_position_at(input, offset);
        make_span(
            0,
            1,
            1,
            position.byte as i64,
            position.line as i64,
            position.column as i64,
        )
    })
}
fn input_position_at(input: &str, offset: usize) -> InputPosition {
    SourcePosition::at(input, offset).into()
}

fn make_partial_input_value(input: &str, offset: usize) -> *mut c_void {
    let position = input_position_at(input, offset);
    let source = box_string_from_str(input).ptr();
    // Input has no public fields. This private carrier is read only by the runtime.
    let fields = [
        unsafe { reml_box_i64(position.byte as i64) },
        unsafe { reml_box_i64(position.column as i64) },
        unsafe { reml_box_i64(position.line as i64) },
        source,
    ];
    finish_partial_input(fields)
}
fn finish_partial_input(mut fields: [*mut c_void; 4]) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"__byte_offset\x1f__column\x1f__line\x1f__source";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        for field in fields {
            dec_ref(field);
        }
    }
    record
}
pub(super) fn make_partial_result_record(
    result: reml_parse_result_t,
    input: &str,
    consumed_offset: Option<usize>,
) -> *mut c_void {
    let rest = consumed_offset.map(|offset| make_partial_input_value(input, offset));
    let result = make_parse_result_record(result, input, consumed_offset);
    // ParseResultWithRest layout is lexicographic: ["rest", "result"].
    let mut fields = [rest.unwrap_or(std::ptr::null_mut()), result];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"rest\x1fresult";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(fields[0]);
        dec_ref(fields[1]);
    }
    record
}
#[cfg(test)]
#[path = "result_records_tests.rs"]
mod tests;
