//! Scalar conversion, pure float classification, and canonical and legacy parse error ABI projection.
use crate::{
    dec_ref, reml_box_bool, reml_box_float, reml_box_i64, reml_record_from,
    reml_result_err_payload, reml_result_ok_payload, runtime_box_string, runtime_string_from_abi,
    runtime_string_to_abi,
};
use reml_text_core::float_text;
use std::ffi::c_void;

fn p50_text_parse_error(code: &'static str, message: impl Into<String>) -> *mut c_void {
    let error = crate::parse::ParseError::new(
        message,
        crate::parse::InputPosition {
            byte: 0,
            line: 1,
            column: 1,
        },
    )
    .with_code(code);
    crate::parse::ffi::make_parse_error_value(&error)
}

fn p50_text_parse_failure(code: &'static str, message: impl Into<String>) -> *mut c_void {
    unsafe { reml_result_err_payload(p50_text_parse_error(code, message)) }
}

pub(crate) fn runtime_string_error_value(offset: i64, byte: u8, detail: &str) -> *mut c_void {
    unsafe {
        // LLVMの構造レコードはフィールド名順に配置する。
        let mut fields = [
            reml_box_i64(i64::from(byte)),
            runtime_box_string(detail),
            reml_box_i64(offset),
        ];
        let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            dec_ref(field);
        }
        record
    }
}

fn reml_runtime_parse_f64_result(value: crate::parse::ffi::reml_string_t) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    let first_byte = source.as_bytes().first().copied().unwrap_or(0);
    match source.parse::<f64>() {
        Ok(number) if number.is_finite() => unsafe {
            reml_result_ok_payload(reml_box_float(number))
        },
        Ok(_) => unsafe {
            reml_result_err_payload(runtime_string_error_value(
                0,
                first_byte,
                "non-finite float",
            ))
        },
        Err(error) => unsafe {
            reml_result_err_payload(runtime_string_error_value(
                0,
                first_byte,
                &error.to_string(),
            ))
        },
    }
}

#[export_name = "std_u002Eparse_u002EparseF64"]
pub extern "C" fn reml_runtime_std_parse_parse_f64(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    reml_runtime_parse_f64_result(value)
}

#[export_name = "std_u002Eparse_u002Eparse_f64"]
pub extern "C" fn reml_runtime_std_parse_parse_f64_canonical(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    reml_runtime_parse_f64_result(value)
}

#[export_name = "reml_std_text_from_int_v1"]
pub extern "C" fn reml_runtime_std_text_from_int_v1(
    value: i64,
) -> crate::parse::ffi::reml_string_t {
    unsafe { runtime_string_to_abi(&value.to_string()) }
}

#[export_name = "reml_std_text_convert_format_bool_v1"]
pub extern "C" fn reml_runtime_std_text_convert_format_bool_v1(
    value: bool,
) -> crate::parse::ffi::reml_string_t {
    unsafe { runtime_string_to_abi(if value { "true" } else { "false" }) }
}

#[export_name = "reml_std_text_convert_format_int_v1"]
pub extern "C" fn reml_runtime_std_text_convert_format_int_v1(
    value: i64,
) -> crate::parse::ffi::reml_string_t {
    unsafe { runtime_string_to_abi(&value.to_string()) }
}

#[export_name = "reml_std_text_convert_format_float_v1"]
pub extern "C" fn reml_runtime_std_text_convert_format_float_v1(
    value: f64,
) -> crate::parse::ffi::reml_string_t {
    unsafe { runtime_string_to_abi(&float_text::format_float(value)) }
}

#[export_name = "reml_std_text_convert_parse_bool_v1"]
pub extern "C" fn reml_runtime_std_text_convert_parse_bool_v1(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    match source.as_str() {
        "true" => unsafe { reml_result_ok_payload(reml_box_bool(1)) },
        "false" => unsafe { reml_result_ok_payload(reml_box_bool(0)) },
        _ => p50_text_parse_failure(
            "std.text.convert.invalid_bool",
            "expected canonical boolean 'true' or 'false'",
        ),
    }
}

#[export_name = "reml_std_text_convert_parse_int_v1"]
pub extern "C" fn reml_runtime_std_text_convert_parse_int_v1(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    match source.parse::<i64>() {
        Ok(number) => unsafe { reml_result_ok_payload(reml_box_i64(number)) },
        Err(error) => p50_text_parse_failure(
            "std.text.convert.invalid_int",
            format!("invalid Int: {error}"),
        ),
    }
}

#[export_name = "reml_std_text_convert_parse_float_v1"]
pub extern "C" fn reml_runtime_std_text_convert_parse_float_v1(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    float_text_result(float_text::parse_float(&source))
}

#[export_name = "reml_std_text_convert_parse_finite_float_v1"]
pub extern "C" fn reml_runtime_std_text_convert_parse_finite_float_v1(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let source = unsafe { runtime_string_from_abi(value) };
    float_text_result(float_text::parse_finite_float(&source))
}

fn float_text_result(result: Result<f64, float_text::FloatTextError>) -> *mut c_void {
    match result {
        Ok(number) => unsafe { reml_result_ok_payload(reml_box_float(number)) },
        Err(error) => p50_text_parse_failure(error.code(), error.message()),
    }
}

#[cfg(test)]
mod text_conversion_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, net_field_ptr, net_string_from_value, reml_adt_payload, reml_is_ctor_tag,
        reml_string_release, reml_unbox_bool, reml_unbox_float, reml_unbox_i64, REML_TAG_RECORD,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    unsafe extern "C" {
        fn reml_private_diagnostic_lookup(
            value: *mut c_void,
            json: *mut crate::parse::ffi::reml_string_t,
        ) -> bool;
    }
    fn abi(s: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: s.as_ptr(),
            length: s.len() as i64,
        }
    }
    fn rendered(value: crate::parse::ffi::reml_string_t) -> String {
        let text = unsafe { runtime_string_from_abi(value) };
        unsafe {
            reml_string_release(value);
        }
        text
    }
    fn parse_error(result: *mut c_void, expected_code: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let record = unsafe { reml_adt_payload(result) };
        assert_eq!(unsafe { crate::reml_get_type_tag(record) }, REML_TAG_RECORD);
        assert_eq!(
            unsafe { (*record.cast::<crate::RemlRecord>()).field_count },
            0
        );
        let mut raw = crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
        assert!(unsafe { reml_private_diagnostic_lookup(record, &mut raw) });
        let snapshot: serde_json::Value = serde_json::from_slice(unsafe {
            std::slice::from_raw_parts(raw.data, raw.length as usize)
        })
        .unwrap();
        unsafe {
            dec_ref(result);
        }
        assert_eq!(snapshot["code"], expected_code);
        assert_eq!(
            snapshot["extensions"]["parser.position"],
            serde_json::json!({"byte":0,"line":1,"column":1})
        );
        let mut after = crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
        assert!(!unsafe { reml_private_diagnostic_lookup(record, &mut after) });
    }

    #[test]
    fn text_conversion_preserves_canonical_float_format_and_owns_scalar_outputs() {
        for (value, expected) in [
            (f64::NAN, "NaN"),
            (f64::INFINITY, "+Inf"),
            (f64::NEG_INFINITY, "-Inf"),
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (42.0, "42.0"),
            (1.25, "1.25"),
        ] {
            assert_eq!(
                rendered(reml_runtime_std_text_convert_format_float_v1(value)),
                expected
            );
        }
        for value in [i64::MIN, -42, 0, i64::MAX] {
            assert_eq!(
                rendered(reml_runtime_std_text_from_int_v1(value)),
                value.to_string()
            );
            assert_eq!(
                rendered(reml_runtime_std_text_convert_format_int_v1(value)),
                value.to_string()
            );
        }
        for (value, expected) in [(false, "false"), (true, "true")] {
            assert_eq!(
                rendered(reml_runtime_std_text_convert_format_bool_v1(value)),
                expected
            );
            let parsed = reml_runtime_std_text_convert_parse_bool_v1(abi(expected));
            assert!(unsafe { reml_is_ctor_tag(parsed, RESULT_TAG_OK) });
            assert_eq!(unsafe { reml_unbox_bool(reml_adt_payload(parsed)) }, value);
            unsafe {
                dec_ref(parsed);
            }
        }
        for source in ["", "True", " false"] {
            parse_error(
                reml_runtime_std_text_convert_parse_bool_v1(abi(source)),
                "std.text.convert.invalid_bool",
            );
        }
        for source in ["", "9223372036854775808", "1x"] {
            parse_error(
                reml_runtime_std_text_convert_parse_int_v1(abi(source)),
                "std.text.convert.invalid_int",
            );
        }
        let source = unsafe { runtime_string_to_abi("-42") };
        let result = reml_runtime_std_text_convert_parse_int_v1(source);
        unsafe {
            reml_string_release(source);
        }
        assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(result)) }, -42);
        unsafe {
            dec_ref(result);
        }
    }

    #[test]
    fn float_parse_entry_points_preserve_finite_values_and_signed_zero() {
        for (source, expected) in [
            ("1.25", 1.25_f64),
            ("-0", -0.0),
            ("0", 0.0),
            ("1e-300", 1e-300),
            ("1e300", 1e300),
            ("-1e-9999", -0.0),
        ] {
            let input = unsafe { runtime_string_to_abi(source) };
            let results = [
                reml_runtime_std_text_convert_parse_float_v1(input),
                reml_runtime_std_text_convert_parse_finite_float_v1(input),
                reml_runtime_std_parse_parse_f64(input),
                reml_runtime_std_parse_parse_f64_canonical(input),
            ];
            unsafe {
                reml_string_release(input);
            }
            for result in results {
                assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
                assert_eq!(
                    unsafe { reml_unbox_float(reml_adt_payload(result)) }.to_bits(),
                    expected.to_bits()
                );
                unsafe {
                    dec_ref(result);
                }
            }
        }
    }

    #[test]
    fn float_text_round_trips_finite_values_and_canonical_specials() {
        for value in [
            f64::MAX,
            -f64::MAX,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            -f64::from_bits(1),
            1.25,
            0.0,
            -0.0,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ] {
            let formatted = reml_runtime_std_text_convert_format_float_v1(value);
            let result = reml_runtime_std_text_convert_parse_float_v1(formatted);
            unsafe { reml_string_release(formatted) };
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
            let parsed = unsafe { reml_unbox_float(reml_adt_payload(result)) };
            if value.is_nan() {
                assert!(parsed.is_nan());
            } else {
                assert_eq!(parsed.to_bits(), value.to_bits());
            }
            unsafe { dec_ref(result) };
        }
    }

    #[test]
    fn float_parse_errors_keep_distinct_diagnostic_layouts_and_first_byte() {
        for source in ["NaN", "+Inf", "-Inf"] {
            parse_error(
                reml_runtime_std_text_convert_parse_finite_float_v1(abi(source)),
                "std.text.convert.non_finite_float",
            );
        }
        for (source, code) in [
            ("1e9999", "std.text.convert.float_out_of_range"),
            ("-1e9999", "std.text.convert.float_out_of_range"),
            ("", "std.text.convert.invalid_float"),
            (" 1.0", "std.text.convert.invalid_float"),
            ("1x", "std.text.convert.invalid_float"),
            ("1_000", "std.text.convert.invalid_float"),
            ("界", "std.text.convert.invalid_float"),
            ("inf", "std.text.convert.invalid_float"),
            ("-inf", "std.text.convert.invalid_float"),
            ("Infinity", "std.text.convert.invalid_float"),
            ("+NaN", "std.text.convert.invalid_float"),
        ] {
            parse_error(
                reml_runtime_std_text_convert_parse_float_v1(abi(source)),
                code,
            );
            parse_error(
                reml_runtime_std_text_convert_parse_finite_float_v1(abi(source)),
                code,
            );
        }
        for source in ["NaN", "inf", "-inf", "1e999"] {
            for result in [
                reml_runtime_std_parse_parse_f64(abi(source)),
                reml_runtime_std_parse_parse_f64_canonical(abi(source)),
            ] {
                assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
                let record = unsafe { reml_adt_payload(result) };
                assert_eq!(
                    unsafe { (*record.cast::<crate::RemlRecord>()).field_count },
                    3
                );
                assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(record, 2)) }, 0);
                assert_eq!(
                    unsafe { reml_unbox_i64(net_field_ptr(record, 0)) },
                    i64::from(source.as_bytes()[0])
                );
                assert_eq!(
                    unsafe { net_string_from_value(net_field_ptr(record, 1)) }.as_deref(),
                    Some("non-finite float")
                );
                unsafe {
                    dec_ref(result);
                }
            }
        }
        for source in ["", " 1.0", "1x", "界"] {
            for result in [
                reml_runtime_std_parse_parse_f64(abi(source)),
                reml_runtime_std_parse_parse_f64_canonical(abi(source)),
            ] {
                assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
                let record = unsafe { reml_adt_payload(result) };
                assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(record, 2)) }, 0);
                assert_eq!(
                    unsafe { reml_unbox_i64(net_field_ptr(record, 0)) },
                    i64::from(source.as_bytes().first().copied().unwrap_or(0))
                );
                assert_eq!(
                    unsafe { net_string_from_value(net_field_ptr(record, 1)) }.as_deref(),
                    Some(source.parse::<f64>().unwrap_err().to_string().as_str())
                );
                unsafe {
                    dec_ref(result);
                }
            }
        }
    }
}
