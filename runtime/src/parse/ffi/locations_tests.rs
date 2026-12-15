//! Compares native ownership and rejection with the original position and Located implementations.
use super::*;
pub extern "C" fn before_reml_parse_position() -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::position().map(|position| {
            ParseValue(make_span(
                position.start.byte as i64,
                position.start.line as i64,
                position.start.column as i64,
                position.end.byte as i64,
                position.end.line as i64,
                position.end.column as i64,
            ))
        }),
        primitive_runtime_plan(PlanNode::Position),
    )
}

pub extern "C" fn before_reml_parse_location_map(
    item: *mut c_void,
    map: *mut c_void,
) -> *mut c_void {
    if item.is_null()
        || map.is_null()
        || unsafe { reml_get_type_tag(item) } != REML_TAG_RECORD
        || unsafe { reml_get_type_tag(map) } != REML_TAG_CLOSURE
        || record_field_count(item) != 3
        || source_metadata(item, false).as_deref() != Some("span\u{1f}synthetic\u{1f}value")
    {
        return std::ptr::null_mut();
    }
    let span = field_ptr(item, 0);
    let synthetic = field_ptr(item, 1);
    if span_from_value(span).is_none() || bool_from_value(synthetic).is_none() {
        return std::ptr::null_mut();
    }
    let mut args = [field_ptr(item, 2)];
    let value = unsafe { reml_call(map, 1, args.as_mut_ptr()) };
    let mut values = [span, synthetic, value];
    unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(value);
        record
    }
}

pub extern "C" fn before_reml_parse_location_merge(
    item: *mut c_void,
    span: *mut c_void,
) -> *mut c_void {
    if item.is_null()
        || span.is_null()
        || unsafe { reml_get_type_tag(item) } != REML_TAG_RECORD
        || record_field_count(item) != 3
        || source_metadata(item, false).as_deref() != Some("span\u{1f}synthetic\u{1f}value")
        || bool_from_value(field_ptr(item, 1)).is_none()
    {
        return std::ptr::null_mut();
    }
    let original_span = field_ptr(item, 0);
    let Some(original) = span_from_value(original_span) else {
        return std::ptr::null_mut();
    };
    let Some(other) = span_from_value(span) else {
        return std::ptr::null_mut();
    };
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
    let merged = make_span(
        start.byte as i64,
        start.line as i64,
        start.column as i64,
        end.byte as i64,
        end.line as i64,
        end.column as i64,
    );
    let mut values = [merged, field_ptr(item, 1), field_ptr(item, 2)];
    unsafe {
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        const SCHEMA: &[u8] = b"span\x1fsynthetic\x1fvalue";
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(merged);
        record
    }
}
use super::super::{
    reml_box_bool, reml_box_i64, reml_closure_new, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run, reml_string_t,
};
use std::sync::atomic::{AtomicUsize, Ordering};
static CALLS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn increment(_: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void {
    assert_eq!(argc, 1);
    CALLS.fetch_add(1, Ordering::SeqCst);
    unsafe { reml_box_i64(super::super::reml_unbox_i64(*argv) + 1) }
}
fn located(
    span: *mut c_void,
    marker: *mut c_void,
    value: *mut c_void,
    schema: bool,
) -> *mut c_void {
    let mut fields = [span, marker, value];
    unsafe {
        let record = reml_record_from(3, fields.as_mut_ptr());
        if schema {
            let names = b"span\x1fsynthetic\x1fvalue";
            reml_source_metadata_register_record(record, names.as_ptr(), names.len() as i64);
        }
        dec_ref(span);
        dec_ref(marker);
        dec_ref(value);
        record
    }
}
fn shown(value: *mut c_void) -> String {
    format!("{:?}", ParseValue(value))
}
#[test]
fn located_entries_match_legacy_carrier_rejection_single_callback_and_child_ownership() {
    CALLS.store(0, Ordering::SeqCst);
    let callback =
        unsafe { reml_closure_new(std::ptr::null_mut(), increment as *const () as *mut c_void) };
    let integer = unsafe { reml_box_i64(1) };
    let malformed = unsafe { reml_record_from(0, std::ptr::null_mut()) };
    let valid = located(
        make_span(2, 1, 3, 4, 1, 5),
        unsafe { reml_box_bool(0) },
        unsafe { reml_box_i64(41) },
        true,
    );
    let wrong_schema = located(
        make_span(2, 1, 3, 4, 1, 5),
        unsafe { reml_box_bool(0) },
        unsafe { reml_box_i64(41) },
        false,
    );
    let wrong_marker = located(
        make_span(2, 1, 3, 4, 1, 5),
        unsafe { reml_box_i64(1) },
        unsafe { reml_box_i64(41) },
        true,
    );
    let null_span = located(
        std::ptr::null_mut(),
        unsafe { reml_box_bool(0) },
        unsafe { reml_box_i64(41) },
        true,
    );
    for item in [
        std::ptr::null_mut(),
        integer,
        malformed,
        wrong_schema,
        wrong_marker,
        null_span,
    ] {
        for cb in [std::ptr::null_mut(), integer, callback] {
            assert!(before_reml_parse_location_map(item, cb).is_null());
            assert!(reml_parse_location_map(item, cb).is_null());
        }
        let span = make_span(1, 1, 2, 6, 2, 1);
        assert!(before_reml_parse_location_merge(item, span).is_null());
        assert!(reml_parse_location_merge(item, span).is_null());
        unsafe { dec_ref(span) };
    }
    let unreadable = std::ptr::dangling_mut::<c_void>();
    assert!(before_reml_parse_location_map(unreadable, std::ptr::null_mut()).is_null());
    assert!(reml_parse_location_map(unreadable, std::ptr::null_mut()).is_null());
    assert!(before_reml_parse_location_merge(std::ptr::null_mut(), unreadable).is_null());
    assert!(reml_parse_location_merge(std::ptr::null_mut(), unreadable).is_null());
    let mapped = [
        before_reml_parse_location_map(valid, callback),
        reml_parse_location_map(valid, callback),
    ];
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
    let mut results = Vec::from(mapped);
    for coords in [
        [1, 1, 2, 6, 2, 1],
        [2, 8, 9, 4, 8, 10],
        [3, 2, 1, 3, 2, 1],
        [8, 3, 4, 1, 1, 1],
    ] {
        let [a, b, c, d, e, f] = coords;
        let span = make_span(a, b, c, d, e, f);
        results.push(before_reml_parse_location_merge(valid, span));
        results.push(reml_parse_location_merge(valid, span));
        unsafe { dec_ref(span) };
    }
    for input in [
        integer,
        malformed,
        valid,
        wrong_schema,
        wrong_marker,
        null_span,
        callback,
    ] {
        unsafe { dec_ref(input) };
    }
    for pair in results.chunks(2) {
        assert!(!pair[0].is_null());
        assert_eq!(shown(pair[0]), shown(pair[1]));
        unsafe {
            dec_ref(pair[0]);
            dec_ref(pair[1]);
        }
    }
}
#[test]
fn position_matches_legacy_utf8_coordinates_config_and_native_result_ownership() {
    use crate::run_config::RunConfig;
    for text in ["", "あ", "x\r\nあ"] {
        for eof in [false, true] {
            let old = before_reml_parse_position();
            let new = reml_parse_position();
            assert_eq!(
                serde_json::to_value(
                    super::super::runtime_plans::runtime_plan_from_ptr(old)
                        .unwrap()
                        .plan()
                )
                .unwrap(),
                serde_json::to_value(
                    super::super::runtime_plans::runtime_plan_from_ptr(new)
                        .unwrap()
                        .plan()
                )
                .unwrap()
            );
            let source = text.to_owned();
            let input = reml_string_t {
                data: source.as_ptr(),
                length: source.len() as i64,
            };
            let cfg = RunConfig {
                require_eof: eof,
                ..RunConfig::default()
            };
            let results = [
                reml_parse_run(old, &input, (&cfg as *const RunConfig).cast()),
                reml_parse_run(new, &input, (&cfg as *const RunConfig).cast()),
            ];
            reml_parse_parser_release(old);
            reml_parse_parser_release(new);
            drop(source);
            assert_eq!(shown(results[0].value), shown(results[1].value));
            assert_eq!(
                format!(
                    "{:?}",
                    super::super::parse_error_ref_from_ptr(results[0].diagnostics.cast())
                ),
                format!(
                    "{:?}",
                    super::super::parse_error_ref_from_ptr(results[1].diagnostics.cast())
                )
            );
            for result in results {
                assert!(reml_parse_result_release(result));
            }
        }
    }
}
