//! Compares native records, schemas, diagnostic snapshots, and child ownership with the five original operations.
use super::super::{
    field_ptr, inc_ref, list_nodes_from_value, materialize_parse_result_value,
    parse_error_into_ptr, record_field_count, reml_get_type_tag, reml_unbox_bool, reml_unbox_i64,
    source_metadata, string_from_value, unit_value,
};
use super::*;
fn before_make_parse_error_value(error: &ParseError) -> *mut c_void {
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

fn before_make_parse_result_record(
    result: reml_parse_result_t,
    input: &str,
    consumed_offset: Option<usize>,
) -> *mut c_void {
    let error = parse_error_ref_from_ptr(result.diagnostics.cast()).cloned();
    let mut diagnostics = unsafe { List_u002Eempty() };
    if let Some(error) = error.as_ref() {
        let value = before_make_parse_error_value(error);
        diagnostics = unsafe { list_push_back_owned_local(diagnostics, value) };
        unsafe { dec_ref(value) };
    }
    let legacy_error = error
        .as_ref()
        .map_or(std::ptr::null_mut(), before_make_parse_error_value);
    let recovered = unsafe { reml_box_bool(u8::from(!result.value.is_null() && error.is_some())) };
    let span = consumed_offset.map_or(std::ptr::null_mut(), |offset| {
        let position = before_input_position_at(input, offset);
        make_span(
            0,
            1,
            1,
            position.byte as i64,
            position.line as i64,
            position.column as i64,
        )
    });
    let mut fields = [diagnostics, legacy_error, recovered, span, result.value];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"diagnostics\x1flegacy_error\x1frecovered\x1fspan\x1fvalue";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(diagnostics);
        dec_ref(legacy_error);
        dec_ref(recovered);
        dec_ref(span);
        dec_ref(result.value);
    }
    reml_parse_error_release(result.diagnostics.cast());
    record
}

fn before_input_position_at(input: &str, offset: usize) -> InputPosition {
    let offset = offset.min(input.len());
    let boundary = (0..=offset)
        .rev()
        .find(|&i| input.is_char_boundary(i))
        .unwrap();
    let prefix = input[..boundary].replace("\r\n", "\n").replace('\r', "\n");
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = prefix
        .rsplit_once('\n')
        .map(|(_, tail)| tail.chars().count() + 1)
        .unwrap_or_else(|| prefix.chars().count() + 1);
    InputPosition {
        byte: offset,
        line,
        column,
    }
}

fn before_make_partial_input_value(input: &str, offset: usize) -> *mut c_void {
    let position = before_input_position_at(input, offset);
    let source = box_string_from_str(input).ptr();
    // Input has no public fields. This private carrier is read only by the runtime.
    let mut fields = [
        unsafe { reml_box_i64(position.byte as i64) },
        unsafe { reml_box_i64(position.column as i64) },
        unsafe { reml_box_i64(position.line as i64) },
        source,
    ];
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

fn before_make_partial_result_record(
    result: reml_parse_result_t,
    input: &str,
    consumed_offset: Option<usize>,
) -> *mut c_void {
    let rest = consumed_offset.map(|offset| before_make_partial_input_value(input, offset));
    let result = before_make_parse_result_record(result, input, consumed_offset);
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

fn snapshot(record: *mut c_void) -> serde_json::Value {
    assert_eq!(record_field_count(record), 2);
    let rest = field_ptr(record, 0);
    let result = field_ptr(record, 1);
    assert_eq!(record_field_count(result), 5);
    let rest = if rest.is_null() {
        serde_json::Value::Null
    } else {
        assert_eq!(record_field_count(rest), 4);
        serde_json::json!({"schema":source_metadata(rest,false),"byte":unsafe{reml_unbox_i64(field_ptr(rest,0))},"column":unsafe{reml_unbox_i64(field_ptr(rest,1))},"line":unsafe{reml_unbox_i64(field_ptr(rest,2))},"source":string_from_value(field_ptr(rest,3))})
    };
    let diagnostics = list_nodes_from_value(field_ptr(result, 0))
        .unwrap()
        .into_iter()
        .map(|ptr| unsafe { crate::time::carrier::error_diagnostic_snapshot(ptr) })
        .collect::<Vec<_>>();
    let legacy = unsafe { crate::time::carrier::error_diagnostic_snapshot(field_ptr(result, 1)) };
    let span = field_ptr(result, 3);
    let span = if span.is_null() {
        serde_json::Value::Null
    } else {
        serde_json::json!({"schema":source_metadata(span,false),"fields":(0..record_field_count(span) as usize).map(|i| { let position=field_ptr(span,i); serde_json::json!({"schema":source_metadata(position,false),"fields":(0..record_field_count(position) as usize).map(|j|unsafe{reml_unbox_i64(field_ptr(position,j))}).collect::<Vec<_>>()}) }).collect::<Vec<_>>()})
    };
    let value = field_ptr(result, 4);
    let value = if value.is_null() {
        serde_json::Value::Null
    } else {
        assert_ne!(value, unit_value().ptr());
        serde_json::json!({"tag":unsafe{reml_get_type_tag(value)},"count":record_field_count(value)})
    };
    serde_json::json!({"schema":source_metadata(record,false),"result_schema":source_metadata(result,false),"rest":rest,"diagnostics":diagnostics,"legacy":legacy,"recovered":unsafe{reml_unbox_bool(field_ptr(result,2))},"span":span,"value":value})
}
fn result(mode: usize) -> reml_parse_result_t {
    let value = if mode & 1 == 0 {
        materialize_parse_result_value(unit_value())
    } else {
        std::ptr::null_mut()
    };
    let error = ParseError::new(
        "入力診断 あ😀",
        InputPosition {
            byte: 3,
            line: 2,
            column: 4,
        },
    )
    .with_expected_tokens(["a", "あ"])
    .with_code("parse.test.result");
    let diagnostics = if mode & 2 != 0 {
        parse_error_into_ptr(error).cast()
    } else {
        std::ptr::null_mut()
    };
    reml_parse_result_t { value, diagnostics }
}
#[test]
fn result_record_preserves_remainder_schema_diagnostic_snapshot_and_span() {
    for input in ["", "a", "あ", "😀", "a\nあ", "\r\n😀", "e\u{301}\0x"] {
        let offsets = std::iter::once(None)
            .chain(input.char_indices().map(|(i, _)| Some(i)))
            .chain([Some(input.len()), Some(usize::MAX)]);
        for offset in offsets {
            for mode in 0..4 {
                let old = before_make_partial_result_record(result(mode), input, offset);
                let new = make_partial_result_record(result(mode), input, offset);
                assert_eq!(
                    snapshot(old),
                    snapshot(new),
                    "input={input:?},offset={offset:?},mode={mode}"
                );
                unsafe {
                    dec_ref(old);
                    dec_ref(new)
                };
            }
        }
    }
    for error in [
        ParseError::new(
            "",
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        ),
        ParseError::new(
            "あ😀\n",
            InputPosition {
                byte: 9,
                line: 3,
                column: 2,
            },
        )
        .with_expected_tokens(["x"])
        .with_code("parse.test.diagnostic"),
    ] {
        let old = before_make_parse_error_value(&error);
        let new = make_parse_error_value(&error);
        assert_eq!(
            unsafe { crate::time::carrier::error_diagnostic_snapshot(old) },
            unsafe { crate::time::carrier::error_diagnostic_snapshot(new) }
        );
        unsafe {
            dec_ref(old);
            dec_ref(new)
        };
    }
}
#[test]
fn position_mapping_preserves_utf8_byte_offsets_and_counts_crlf_once() {
    for input in ["", "abc", "あ😀", "a\r\nあ", "e\u{301}\n\0"] {
        for offset in (0..=input.len()).chain(std::iter::once(usize::MAX)) {
            assert_eq!(
                input_position_at(input, offset),
                before_input_position_at(input, offset)
            );
        }
    }
    assert_eq!(
        input_position_at("あ\r\n😀", 9),
        InputPosition {
            byte: 9,
            line: 2,
            column: 2
        }
    );
    assert_eq!(
        input_position_at("\r\n😀", 1),
        InputPosition {
            byte: 1,
            line: 2,
            column: 1
        }
    );
    assert_eq!(
        input_position_at("\r\n😀", 3),
        InputPosition {
            byte: 3,
            line: 2,
            column: 1
        }
    );
}
#[test]
fn result_children_and_long_remainder_outlive_parent_and_input_on_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for build in [
                before_make_partial_result_record,
                make_partial_result_record,
            ] {
                let input = "あ\n".repeat(16384);
                let parent = build(result(2), &input, Some(input.len()));
                drop(input);
                let rest = field_ptr(parent, 0);
                let value = field_ptr(parent, 1);
                unsafe {
                    inc_ref(rest);
                    inc_ref(value);
                    dec_ref(parent)
                };
                assert_eq!(
                    string_from_value(field_ptr(rest, 3)).unwrap(),
                    "あ\n".repeat(16384)
                );
                assert_eq!(unsafe { reml_unbox_i64(field_ptr(rest, 0)) }, 65536);
                assert!(!field_ptr(value, 4).is_null());
                assert_eq!(
                    unsafe { crate::time::carrier::error_diagnostic_snapshot(field_ptr(value, 1)) }
                        .unwrap()["message"],
                    "入力診断 あ😀"
                );
                assert_eq!(list_nodes_from_value(field_ptr(value, 0)).unwrap().len(), 1);
                unsafe {
                    dec_ref(rest);
                    dec_ref(value)
                };
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn result_construction_timing_comparison_preserves_child_ownership_and_spans() {
    use std::{hint::black_box, time::Instant};
    for mode in [0, 2, 3] {
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut rests = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let record = if i == 0 {
                        before_make_partial_result_record(result(mode), black_box("あx"), Some(3))
                    } else {
                        make_partial_result_record(result(mode), black_box("あx"), Some(3))
                    };
                    rests[i] += usize::from(!field_ptr(record, 0).is_null());
                    unsafe { dec_ref(record) };
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(rests[0], rests[1]);
            println!("CMR_RESULT_RECORD_PERF mode={mode} round={round} before_ns={} current_ns={} rests={}",elapsed[0],elapsed[1],rests[0]);
        }
    }
}
