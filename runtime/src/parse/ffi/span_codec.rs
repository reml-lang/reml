//! Native position and span encoding, preserving the schema, field order, and local ownership transfers.
use super::{
    dec_ref, field_ptr, record_field_count, reml_box_i64, reml_get_type_tag, reml_record_from,
    reml_source_metadata_register_record, usize_from_value, REML_TAG_RECORD,
};
use crate::parse::combinator::{InputPosition, Span};
use std::ffi::c_void;
/// Converts an input position record to an `InputPosition`.
pub(super) fn input_position_from_value(record: *mut c_void) -> Option<InputPosition> {
    if record.is_null()
        || unsafe { reml_get_type_tag(record) } != REML_TAG_RECORD
        || record_field_count(record) != 3
    {
        return None;
    }
    let byte = usize_from_value(field_ptr(record, 0))?;
    let column = usize_from_value(field_ptr(record, 1))?;
    let line = usize_from_value(field_ptr(record, 2))?;
    Some(InputPosition { byte, line, column })
}

/// Converts a span record to a `Span`.
pub(super) fn span_from_value(record: *mut c_void) -> Option<Span> {
    if record.is_null()
        || unsafe { reml_get_type_tag(record) } != REML_TAG_RECORD
        || record_field_count(record) != 2
    {
        return None;
    }
    let end = input_position_from_value(field_ptr(record, 0))?;
    let start = input_position_from_value(field_ptr(record, 1))?;
    Some(Span::new(start, end))
}

/// Builds an input position record.
fn make_input_position(byte: i64, line: i64, column: i64) -> *mut c_void {
    unsafe {
        let byte_box = reml_box_i64(byte);
        let column_box = reml_box_i64(column);
        let line_box = reml_box_i64(line);
        // Record layout: ["byte", "column", "line"] (sorted by field name).
        let mut values = [byte_box, column_box, line_box];
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"byte\x1fcolumn\x1fline";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(byte_box);
        dec_ref(column_box);
        dec_ref(line_box);
        record
    }
}

/// Builds a span record.
pub(super) fn make_span(
    start_byte: i64,
    start_line: i64,
    start_column: i64,
    end_byte: i64,
    end_line: i64,
    end_column: i64,
) -> *mut c_void {
    let start = make_input_position(start_byte, start_line, start_column);
    let end = make_input_position(end_byte, end_line, end_column);
    // Record layout: ["end", "start"] (sorted by field name).
    let mut values = [end, start];
    unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"end\x1fstart";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(end);
        dec_ref(start);
        record
    }
}

fn invalid_coordinates(
    start_byte: i64,
    start_line: i64,
    start_column: i64,
    end_byte: i64,
    end_line: i64,
    end_column: i64,
) -> bool {
    [
        start_byte,
        start_line,
        start_column,
        end_byte,
        end_line,
        end_column,
    ]
    .into_iter()
    .any(|value| value < 0)
        || start_byte > end_byte
}
/// Creates a span record.
#[export_name = "reml_std_parse_span_new"]
pub extern "C" fn reml_parse_span_new(
    start_byte: i64,
    start_line: i64,
    start_column: i64,
    end_byte: i64,
    end_line: i64,
    end_column: i64,
) -> *mut c_void {
    if invalid_coordinates(
        start_byte,
        start_line,
        start_column,
        end_byte,
        end_line,
        end_column,
    ) {
        return std::ptr::null_mut();
    }
    make_span(
        start_byte,
        start_line,
        start_column,
        end_byte,
        end_line,
        end_column,
    )
}

/// Returns the empty span at byte 0, line 1, and column 1.
#[export_name = "reml_std_parse_span_empty"]
pub extern "C" fn reml_parse_span_empty() -> *mut c_void {
    make_span(0, 1, 1, 0, 1, 1)
}

#[cfg(test)]
#[path = "span_entry_tests.rs"]
mod entry_tests;
#[cfg(test)]
#[path = "span_codec_tests.rs"]
mod tests;
