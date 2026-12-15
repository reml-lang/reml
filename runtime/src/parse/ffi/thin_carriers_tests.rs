//! Compares thin carrier rejection, values, and independent string ownership.
use super::*;
pub extern "C" fn before_reml_parse_repeat_max_option_to_i64(value: *mut c_void) -> i64 {
    if value.is_null() {
        -1
    } else if unsafe { reml_get_type_tag(value) } == REML_TAG_INT {
        unsafe { reml_unbox_i64(value) }
    } else {
        -2
    }
}

pub extern "C" fn before_reml_parse_diagnostics_first_message(
    result: reml_parse_result_t,
) -> reml_string_t {
    let message = match parse_error_ref_from_ptr(result.diagnostics as *mut reml_parse_error_t) {
        Some(error) => error.message.as_str(),
        None => "",
    };
    string_value_from_str(message)
}
#[test]
fn repeat_max_conversion_preserves_null_integer_bounds_and_wrong_tag_rejection() {
    assert_eq!(
        before_reml_parse_repeat_max_option_to_i64(std::ptr::null_mut()),
        reml_parse_repeat_max_option_to_i64(std::ptr::null_mut())
    );
    let mut values = Vec::new();
    for n in [i64::MIN, -2, -1, 0, 1, i64::MAX] {
        values.push(unsafe { reml_box_i64(n) });
    }
    values.extend([
        box_string_from_str("1").ptr(),
        unsafe { reml_box_bool(1) },
        unsafe { reml_record_from(0, std::ptr::null_mut()) },
    ]);
    for value in values {
        assert_eq!(
            before_reml_parse_repeat_max_option_to_i64(value),
            reml_parse_repeat_max_option_to_i64(value)
        );
        unsafe {
            dec_ref(value);
        }
    }
}
#[test]
fn first_diagnostic_owns_message_after_error_drop_and_maps_null_to_empty() {
    for message in [None, Some(""), Some("expected\nあ\0x")] {
        let diagnostic = message
            .map(|m| {
                parse_error_into_ptr(ParseError::new(
                    m,
                    InputPosition {
                        byte: 3,
                        line: 2,
                        column: 1,
                    },
                ))
            })
            .unwrap_or(std::ptr::null_mut());
        let result = reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: diagnostic.cast(),
        };
        let old = before_reml_parse_diagnostics_first_message(result);
        let current = reml_parse_diagnostics_first_message(result);
        assert!(reml_parse_result_release(result));
        assert_eq!(string_from_ptr(&old), string_from_ptr(&current));
        assert_eq!(string_from_ptr(&current), message.unwrap_or(""));
        assert!(reml_parse_string_release(old));
        assert!(reml_parse_string_release(current));
    }
}
