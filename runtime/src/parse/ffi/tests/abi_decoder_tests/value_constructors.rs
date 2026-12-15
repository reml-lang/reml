//! Existing value constructor outputs, rejection rules, and ownership.
use super::*;

pub(super) fn explicit_parse_value_constructors_have_stable_shapes() {
    let span_value = super::super::reml_parse_span_new(2, 1, 3, 5, 1, 6);
    let span = span_from_value(span_value).expect("valid span");
    assert_eq!(span.start.byte, 2);
    assert_eq!(span.end.byte, 5);
    unsafe { dec_ref(span_value) };
    assert!(super::super::reml_parse_span_new(-1, 0, 0, 0, 0, 0).is_null());
    assert!(super::super::reml_parse_span_new(2, 0, 0, 1, 0, 0).is_null());

    let span_value = reml_parse_span_empty();
    let span = span_from_value(span_value).expect("empty span");
    assert_eq!(span.start.byte, 0);
    assert_eq!(span.start.line, 1);
    assert_eq!(span.start.column, 1);
    assert_eq!(span.end, span.start);
    unsafe { dec_ref(span_value) };

    let demand = reml_parse_stream_demand_hint();
    let demand_ref = unsafe { &*(demand as *const reml_adt_t) };
    assert_eq!(demand_ref.tag, 0);
    assert!(demand_ref.payload.is_null());
    unsafe { dec_ref(demand) };

    let payload = unsafe { super::super::reml_box_i64(42) };
    let outcome = reml_parse_stream_outcome(payload);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(outcome)),
        "complete"
    );
    let result = reml_parse_stream_to_result(outcome);
    assert_eq!(unsafe { reml_unbox_i64(result.value) }, 42);
    assert!(result.diagnostics.is_null());
    assert!(reml_parse_result_release(result));
    assert!(reml_parse_stream_outcome_release(outcome));
    unsafe { dec_ref(payload) };

    assert!(reml_parse_do_notation(std::ptr::null_mut()).is_null());
    assert_eq!(confusable_script('a'), Some("Latin"));
    assert_eq!(confusable_script('а'), Some("Cyrillic"));
    assert!(reml_parse_warn_confusable(&string_arg("aа")).is_null());
}
