//! Compares nullability, type rejection, field order, and ownership with the four original position and span operations.
use super::super::{field_ptr, reml_box_bool, reml_tuple_from, reml_unbox_i64};
use super::*;
fn before_input_position_from_value(record: *mut c_void) -> Option<InputPosition> {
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

fn before_span_from_value(record: *mut c_void) -> Option<Span> {
    if record.is_null()
        || unsafe { reml_get_type_tag(record) } != REML_TAG_RECORD
        || record_field_count(record) != 2
    {
        return None;
    }
    let end = before_input_position_from_value(field_ptr(record, 0))?;
    let start = before_input_position_from_value(field_ptr(record, 1))?;
    Some(Span::new(start, end))
}

fn before_make_input_position(byte: i64, line: i64, column: i64) -> *mut c_void {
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

fn before_make_span(
    start_byte: i64,
    start_line: i64,
    start_column: i64,
    end_byte: i64,
    end_line: i64,
    end_column: i64,
) -> *mut c_void {
    let start = before_make_input_position(start_byte, start_line, start_column);
    let end = before_make_input_position(end_byte, end_line, end_column);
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

use super::super::{unit_value, ParseValue};
fn value_snapshot(raw: *mut std::ffi::c_void) -> String {
    serde_json::to_string(&value_tree(raw)).unwrap()
}
fn value_tree(raw: *mut std::ffi::c_void) -> serde_json::Value {
    use super::super::value_display::source_metadata;
    use super::super::{
        list_nodes_from_value, reml_adt_t, reml_array_t, reml_get_type_tag, reml_record_t,
        reml_unbox_float, REML_TAG_ADT, REML_TAG_ARRAY, REML_TAG_FLOAT, REML_TAG_LIST,
        REML_TAG_RECORD, REML_TAG_TUPLE,
    };
    if raw.is_null() {
        return serde_json::Value::Null;
    }
    if raw == unit_value().ptr() {
        return serde_json::json!(["internal-unit"]);
    }
    let tag = unsafe { reml_get_type_tag(raw) };
    match tag {
        0 | REML_TAG_LIST => {
            let children = list_nodes_from_value(raw)
                .unwrap()
                .into_iter()
                .map(value_tree)
                .collect::<Vec<_>>();
            serde_json::json!({"tag":tag,"kind":"list","children":children})
        }
        REML_TAG_ARRAY | REML_TAG_TUPLE => {
            let value = unsafe { &*raw.cast::<reml_array_t>() };
            assert!(value.len >= 0);
            let children = (0..value.len as usize)
                .map(|i| value_tree(unsafe { *value.items.add(i) }))
                .collect::<Vec<_>>();
            serde_json::json!({"tag":tag,"children":children})
        }
        REML_TAG_RECORD => {
            let value = unsafe { &*raw.cast::<reml_record_t>() };
            assert!(value.field_count >= 0);
            let children = (0..value.field_count as usize)
                .map(|i| value_tree(unsafe { *value.values.add(i) }))
                .collect::<Vec<_>>();
            serde_json::json!({"tag":tag,"schema":source_metadata(raw,false),"children":children})
        }
        REML_TAG_ADT => {
            let value = unsafe { &*raw.cast::<reml_adt_t>() };
            serde_json::json!({"tag":tag,"constructor":value.tag,"schema":source_metadata(raw,true),"payload":value_tree(value.payload)})
        }
        REML_TAG_FLOAT => {
            serde_json::json!({"tag":tag,"bits":unsafe{reml_unbox_float(raw)}.to_bits()})
        }
        _ => {
            let value = format!("{:?}", ParseValue(raw));
            assert!(
                !value.starts_with("ParseValue("),
                "未知tagをaddress除去で隠さない: {tag}"
            );
            serde_json::json!({"tag":tag,"value":value})
        }
    }
}

#[test]
fn position_and_span_match_legacy_schema_field_order_coordinates_and_rejection() {
    for coordinates in [
        [0, 0, 0, 0, 0, 0],
        [2, 1, 3, 4, 1, 5],
        [-1, 1, 1, 1, 1, 2],
        [4, 2, 2, 1, 1, 1],
        [i64::MAX, 1, 1, i64::MAX, 1, 1],
    ] {
        let [a, b, c, d, e, f] = coordinates;
        let old = before_make_span(a, b, c, d, e, f);
        let new = make_span(a, b, c, d, e, f);
        assert_eq!(value_snapshot(old), value_snapshot(new));
        assert_eq!(before_span_from_value(old), span_from_value(new));
        for i in 0..2 {
            assert_eq!(
                before_input_position_from_value(field_ptr(old, i)),
                input_position_from_value(field_ptr(new, i))
            );
        }
        unsafe {
            dec_ref(old);
            dec_ref(new);
        }
    }
    for coords in [
        [0, 0, 0],
        [2, 1, 3],
        [-1, 1, 1],
        [1, -1, 1],
        [1, 1, -1],
        [i64::MAX, i64::MAX, i64::MAX],
    ] {
        let [a, b, c] = coords;
        let old = before_make_input_position(a, b, c);
        let new = make_input_position(a, b, c);
        assert_eq!(value_snapshot(old), value_snapshot(new));
        assert_eq!(
            before_input_position_from_value(old),
            input_position_from_value(new)
        );
        unsafe {
            dec_ref(old);
            dec_ref(new);
        }
    }
}
fn record(children: Vec<*mut c_void>) -> *mut c_void {
    let mut children = children;
    let raw = unsafe { reml_record_from(children.len() as i64, children.as_mut_ptr()) };
    for child in children {
        unsafe { dec_ref(child) };
    }
    raw
}
#[test]
fn span_codec_matches_legacy_null_tag_field_count_negative_and_nested_type_rejection() {
    const CHILD_MODE: &str = "CMR_SPAN_WRONG_FIELD";
    if let Ok(mode) = std::env::var(CHILD_MODE) {
        let wrong_fields = record(vec![
            unsafe { reml_box_i64(1) },
            unsafe { reml_box_bool(0) },
            unsafe { reml_box_i64(1) },
        ]);
        if mode == "before" {
            let _ = before_input_position_from_value(wrong_fields);
        } else {
            let _ = input_position_from_value(wrong_fields);
        }
        panic!("型不一致の終了が起きなかった");
    }
    for mode in ["before", "current"] {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "parse::ffi::span_codec::tests::span_codec_matches_legacy_null_tag_field_count_negative_and_nested_type_rejection", "--nocapture"])
            .env(CHILD_MODE, mode)
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(1), "{mode}");
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );
        assert!(
            output.contains("i64 unbox type tag mismatch"),
            "{mode}: {output}"
        );
    }
    let scalar = unsafe { reml_box_i64(1) };
    let boolean = unsafe { reml_box_bool(0) };
    let wrong_count = record(vec![]);
    let short = record(vec![unsafe { reml_box_i64(1) }]);
    let two_scalars = record(vec![unsafe { reml_box_i64(1) }, unsafe { reml_box_i64(1) }]);
    for raw in [
        std::ptr::null_mut(),
        scalar,
        boolean,
        wrong_count,
        short,
        two_scalars,
    ] {
        assert_eq!(
            before_input_position_from_value(raw),
            input_position_from_value(raw)
        );
        assert!(input_position_from_value(raw).is_none());
        assert_eq!(before_span_from_value(raw), span_from_value(raw));
        assert!(span_from_value(raw).is_none());
        if !raw.is_null() {
            unsafe { dec_ref(raw) };
        }
    }
    // The tuple is a valid native value but fails the record check.
    let tuple = unsafe { reml_tuple_from(0, std::ptr::null_mut()) };
    assert!(span_from_value(tuple).is_none());
    assert!(before_span_from_value(tuple).is_none());
    unsafe { dec_ref(tuple) };
}
#[test]
fn position_and_span_transfer_preserves_local_release_order_and_nested_ownership() {
    for create in [
        before_make_span as fn(i64, i64, i64, i64, i64, i64) -> *mut c_void,
        make_span,
    ] {
        let span = create(2, 1, 3, 4, 1, 5);
        let parent = record(vec![span]);
        let span = field_ptr(parent, 0);
        let decoded = span_from_value(span).unwrap();
        assert_eq!(decoded.start.byte, 2);
        assert_eq!(decoded.end.byte, 4);
        assert_eq!(
            unsafe { reml_unbox_i64(field_ptr(field_ptr(span, 1), 0)) },
            2
        );
        assert_eq!(
            unsafe { reml_unbox_i64(field_ptr(field_ptr(span, 0), 0)) },
            4
        );
        assert_eq!(before_span_from_value(span), Some(decoded));
        unsafe { dec_ref(parent) };
    }
}
