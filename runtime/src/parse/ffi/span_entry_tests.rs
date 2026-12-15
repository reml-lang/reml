//! Compares rejection for all coordinates, zero origin, and native schemas with the original public Span API.
use super::*;
pub extern "C" fn before_reml_parse_span_new(
    start_byte: i64,
    start_line: i64,
    start_column: i64,
    end_byte: i64,
    end_line: i64,
    end_column: i64,
) -> *mut c_void {
    if [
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
    {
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

pub extern "C" fn before_reml_parse_span_empty() -> *mut c_void {
    make_span(0, 0, 0, 0, 0, 0)
}
use super::super::{source_metadata, ParseValue};
fn compare(c: [i64; 6]) {
    let a = before_reml_parse_span_new(c[0], c[1], c[2], c[3], c[4], c[5]);
    let b = reml_parse_span_new(c[0], c[1], c[2], c[3], c[4], c[5]);
    assert_eq!(a.is_null(), b.is_null());
    if a.is_null() {
        return;
    }
    assert_eq!(span_from_value(a), span_from_value(b));
    assert_eq!(
        format!("{:?}", ParseValue(a)),
        format!("{:?}", ParseValue(b))
    );
    assert_eq!(source_metadata(a, false), source_metadata(b, false));
    assert_eq!(source_metadata(b, false).as_deref(), Some("end\u{1f}start"));
    unsafe {
        dec_ref(a);
        dec_ref(b)
    };
}
#[test]
fn public_span_preserves_six_coordinates_signed_values_byte_order_and_max_endpoints() {
    for a in [0, 1, i64::MAX] {
        for b in [0, 1, i64::MAX] {
            for c in [0, 1, i64::MAX] {
                for d in [0, 1, i64::MAX] {
                    for e in [0, 1, i64::MAX] {
                        for f in [0, 1, i64::MAX] {
                            compare([a, b, c, d, e, f]);
                        }
                    }
                }
            }
        }
    }
    for index in 0..6 {
        for bad in [i64::MIN, -1] {
            let mut c = [1; 6];
            c[index] = bad;
            compare(c);
        }
    }
    compare([2, 1, 8, 5, 0, 0]);
    compare([5, 1, 1, 2, 3, 2]);
}
#[test]
fn empty_span_uses_the_source_origin_and_owns_transferred_children() {
    let a = before_reml_parse_span_empty();
    let b = reml_parse_span_empty();
    assert_eq!(span_from_value(a).unwrap().start.line, 0);
    let span = span_from_value(b).unwrap();
    assert_eq!(
        [
            span.start.byte,
            span.start.line,
            span.start.column,
            span.end.byte,
            span.end.line,
            span.end.column
        ],
        [0, 1, 1, 0, 1, 1]
    );
    let start = field_ptr(b, 1);
    unsafe {
        super::super::inc_ref(start);
        dec_ref(a);
        dec_ref(b)
    };
    let position = input_position_from_value(start).unwrap();
    assert_eq!([position.byte, position.line, position.column], [0, 1, 1]);
    unsafe { dec_ref(start) };
}
