//! Located carrier validation, callback and native child ownership, and span coordinate selection.
use super::runtime_plans::{parser_into_ptr_with_plan, primitive_runtime_plan};
use super::span_codec::{make_span, span_from_value};
use super::{
    bool_from_value, dec_ref, field_ptr, record_field_count, reml_get_type_tag,
    reml_parse_parser_t, reml_record_from, reml_source_metadata_register_record, source_metadata,
    ParseValue, REML_TAG_CLOSURE, REML_TAG_RECORD,
};
use crate::parse::combinator::{self, Span};
use reml_parse_plan::PlanNode;
use std::ffi::c_void;
fn position_value(position: Span) -> ParseValue {
    ParseValue(make_span(
        position.start.byte as i64,
        position.start.line as i64,
        position.start.column as i64,
        position.end.byte as i64,
        position.end.line as i64,
        position.end.column as i64,
    ))
}
/// Creates a parser that returns the current position.
#[export_name = "reml_std_parse_position"]
pub extern "C" fn reml_parse_position() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::position().map(position_value),
        primitive_runtime_plan(PlanNode::Position),
    )
}
struct MapInput {
    span: *mut c_void,
    synthetic: *mut c_void,
    value: *mut c_void,
}
fn map_input(item: *mut c_void, map: *mut c_void) -> Option<MapInput> {
    if item.is_null()
        || map.is_null()
        || unsafe { reml_get_type_tag(item) } != REML_TAG_RECORD
        || unsafe { reml_get_type_tag(map) } != REML_TAG_CLOSURE
        || record_field_count(item) != 3
        || source_metadata(item, false).as_deref() != Some("span\u{1f}synthetic\u{1f}value")
    {
        return None;
    }
    let span = field_ptr(item, 0);
    let synthetic = field_ptr(item, 1);
    if span_from_value(span).is_none() || bool_from_value(synthetic).is_none() {
        return None;
    }
    Some(MapInput {
        span,
        synthetic,
        value: field_ptr(item, 2),
    })
}
fn finish_mapped(span: *mut c_void, synthetic: *mut c_void, value: *mut c_void) -> *mut c_void {
    let mut values = [span, synthetic, value];
    unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(value);
        record
    }
}
#[export_name = "reml_std_parse_location_map"]
pub extern "C" fn reml_parse_location_map(item: *mut c_void, map: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(MapInput {
            span,
            synthetic,
            value: input,
        }) = map_input(item, map)
        else {
            return std::ptr::null_mut();
        };
        let mut args = [input];
        let value = unsafe { crate::callback::call(map, &mut args) };
        finish_mapped(span, synthetic, value)
    })
}
fn merge_inputs(item: *mut c_void, span: *mut c_void) -> Option<(Span, Span)> {
    if item.is_null()
        || span.is_null()
        || unsafe { reml_get_type_tag(item) } != REML_TAG_RECORD
        || record_field_count(item) != 3
        || source_metadata(item, false).as_deref() != Some("span\u{1f}synthetic\u{1f}value")
        || bool_from_value(field_ptr(item, 1)).is_none()
    {
        return None;
    }
    let original_span = field_ptr(item, 0);
    let original = span_from_value(original_span)?;
    let other = span_from_value(span)?;
    Some((original, other))
}
fn merged_span(original: Span, other: Span) -> *mut c_void {
    let start = if original.start.byte <= other.start.byte {
        original.start
    } else {
        other.start
    };
    let end = if original.end.byte >= other.end.byte {
        original.end
    } else {
        other.end
    };
    make_span(
        start.byte as i64,
        start.line as i64,
        start.column as i64,
        end.byte as i64,
        end.line as i64,
        end.column as i64,
    )
}
fn finish_merged(item: *mut c_void, merged: *mut c_void) -> *mut c_void {
    let mut values = [merged, field_ptr(item, 1), field_ptr(item, 2)];
    unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(merged);
        record
    }
}
#[export_name = "reml_std_parse_location_merge"]
pub extern "C" fn reml_parse_location_merge(item: *mut c_void, span: *mut c_void) -> *mut c_void {
    let Some((original, other)) = merge_inputs(item, span) else {
        return std::ptr::null_mut();
    };
    let merged = merged_span(original, other);
    finish_merged(item, merged)
}
