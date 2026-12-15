use super::*;

fn borrowed(value: &str) -> crate::parse::ffi::reml_string_t {
    crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}

unsafe fn owned_text(value: crate::parse::ffi::reml_string_t) -> String {
    let text = unsafe { runtime_string_from_abi(value) };
    unsafe { runtime_release_string_abi(value) };
    text
}

#[test]
fn utf8_search_preserves_scalar_boundaries_and_accepts_empty_pattern() {
    assert!(reml_runtime_std_text_contains_v1(
        borrowed("a🍣b"),
        borrowed("🍣")
    ));
    assert!(reml_runtime_std_text_contains_v1(
        borrowed("a🍣b"),
        borrowed("")
    ));
    assert!(reml_runtime_std_text_ends_with_v1(
        borrowed("a🍣"),
        borrowed("🍣")
    ));
    assert!(!reml_runtime_std_text_ends_with_v1(
        borrowed("a🍣b"),
        borrowed("🍣")
    ));
}

#[test]
fn format_preserves_canonical_and_special_float_representations() {
    unsafe {
        assert_eq!(
            owned_text(reml_runtime_std_text_convert_format_bool_v1(true)),
            "true"
        );
        assert_eq!(
            owned_text(reml_runtime_std_text_convert_format_int_v1(i64::MIN)),
            i64::MIN.to_string()
        );
        assert_eq!(
            owned_text(reml_runtime_std_text_convert_format_float_v1(-0.0)),
            "-0.0"
        );
        assert_eq!(
            owned_text(reml_runtime_std_text_convert_format_float_v1(42.0)),
            "42.0"
        );
        assert_eq!(
            owned_text(reml_runtime_std_text_convert_format_float_v1(f64::INFINITY)),
            "+Inf"
        );
    }
}

#[test]
fn parse_maps_success_invalid_overflow_and_nonfinite_to_result() {
    unsafe {
        let truth = reml_runtime_std_text_convert_parse_bool_v1(borrowed("true"));
        assert!(reml_is_ctor_tag(truth, RESULT_TAG_OK));
        assert!(reml_unbox_bool(reml_adt_payload(truth)));
        dec_ref(truth);

        let integer = reml_runtime_std_text_convert_parse_int_v1(borrowed("-42"));
        assert!(reml_is_ctor_tag(integer, RESULT_TAG_OK));
        assert_eq!(reml_unbox_i64(reml_adt_payload(integer)), -42);
        dec_ref(integer);

        let float = reml_runtime_std_text_convert_parse_float_v1(borrowed("1.25"));
        assert!(reml_is_ctor_tag(float, RESULT_TAG_OK));
        assert_eq!(reml_unbox_float(reml_adt_payload(float)), 1.25);
        dec_ref(float);

        for failure in [
            reml_runtime_std_text_convert_parse_bool_v1(borrowed("True")),
            reml_runtime_std_text_convert_parse_int_v1(borrowed("9223372036854775808")),
            reml_runtime_std_text_convert_parse_finite_float_v1(borrowed("NaN")),
            reml_runtime_std_text_convert_parse_float_v1(borrowed("1e9999")),
            reml_runtime_std_text_convert_parse_float_v1(borrowed(" 1.0")),
        ] {
            assert!(reml_is_ctor_tag(failure, RESULT_TAG_ERR));
            assert!(!reml_adt_payload(failure).is_null());
            dec_ref(failure);
        }
    }
}
