//! HTTP 入力の復号と HTML・リダイレクト応答の生成。

use super::{
    boundary_error, response, response_status_code, response_with_headers, result, ServiceError,
    ServiceErrorKind, MAX_BODY_BYTES,
};
use crate::encode_codec::{json_parse, JsonLimits};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
};

const MAX_FIELDS: usize = 1024;

#[derive(Debug)]
struct InputError {
    status: usize,
    code: &'static str,
    message: &'static str,
}

impl InputError {
    fn new(status: usize, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
        }
    }

    fn bad_request(code: &'static str, message: &'static str) -> Self {
        Self::new(400, code, message)
    }

    fn invalid_request() -> Self {
        Self::bad_request(
            "profile.service.invalid_request",
            "request value is invalid",
        )
    }

    fn invalid_fields() -> Self {
        Self::bad_request(
            "profile.service.invalid_fields",
            "invalid form or query encoding",
        )
    }

    fn content_too_large() -> Self {
        Self::new(
            413,
            "profile.service.body_too_large",
            "request body exceeds the input limit",
        )
    }
}

fn boxed_input_error(error: InputError) -> *mut c_void {
    unsafe {
        crate::reml_result_err_payload(crate::runtime_owned_record(vec![
            crate::reml_box_i64(error.status as i64),
            crate::runtime_box_string(error.code),
            crate::runtime_box_string(error.message),
        ]))
    }
}

fn input_result<T>(
    decode: impl FnOnce() -> Result<T, InputError>,
    encode: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| match decode() {
        Ok(value) => unsafe { crate::reml_result_ok_payload(encode(value)) },
        Err(error) => boxed_input_error(error),
    }))
    .unwrap_or_else(|_| {
        boxed_input_error(InputError::new(
            500,
            "profile.service.provider_failure",
            "HTTP input decoding failed",
        ))
    })
}

fn map_string_key(map: *mut c_void, key: &str) -> *mut c_void {
    crate::collections_map_abi::Map_u002Eget(
        map,
        crate::parse::ffi::reml_string_t {
            data: key.as_ptr(),
            length: key.len() as i64,
        },
    )
}

fn header(request: *mut c_void, name: &str) -> *mut c_void {
    crate::p50_record_field(request, 2, 4)
        .map(|headers| map_string_key(headers, name))
        .unwrap_or(std::ptr::null_mut())
}

fn body(request: *mut c_void, media_type: &str) -> Result<Vec<u8>, InputError> {
    let content_type = unsafe { crate::net_string_from_value(header(request, "content-type")) };
    let supported = content_type.as_deref().is_some_and(|value| {
        value
            .split(';')
            .next()
            .is_some_and(|essence| essence.trim().eq_ignore_ascii_case(media_type))
    });
    if !supported {
        return Err(InputError::new(
            415,
            "profile.service.unsupported_media_type",
            "request Content-Type does not match the expected media type",
        ));
    }
    let value = crate::p50_record_field(request, 3, 4)
        .filter(|value| !value.is_null())
        .ok_or_else(InputError::invalid_request)?;
    let body =
        unsafe { crate::net_bytes_from_value(value) }.map_err(|_| InputError::invalid_request())?;
    if body.len() > MAX_BODY_BYTES {
        return Err(InputError::content_too_large());
    }
    Ok(body)
}

type Fields = BTreeMap<String, Vec<String>>;

fn decode_component(mut input: &[u8]) -> Result<String, InputError> {
    let mut decoded = Vec::with_capacity(input.len());
    while let Some((&first, rest)) = input.split_first() {
        input = rest;
        match first {
            b'+' => decoded.push(b' '),
            b'%' => {
                let [high, low, tail @ ..] = rest else {
                    return Err(InputError::invalid_fields());
                };
                let high = char::from(*high)
                    .to_digit(16)
                    .ok_or_else(InputError::invalid_fields)?;
                let low = char::from(*low)
                    .to_digit(16)
                    .ok_or_else(InputError::invalid_fields)?;
                decoded.push(((high << 4) | low) as u8);
                input = tail;
            }
            _ => decoded.push(first),
        }
    }
    String::from_utf8(decoded).map_err(|_| InputError::invalid_fields())
}

fn decode_fields(input: &[u8]) -> Result<Fields, InputError> {
    let mut fields = Fields::new();
    for (index, entry) in input
        .split(|byte| *byte == b'&')
        .filter(|entry| !entry.is_empty())
        .enumerate()
    {
        if index == MAX_FIELDS {
            return Err(InputError::new(
                413,
                "profile.service.too_many_fields",
                "form or query field limit exceeded",
            ));
        }
        let (key, value) = entry
            .iter()
            .position(|byte| *byte == b'=')
            .map_or((entry, &[][..]), |index| {
                (&entry[..index], &entry[index + 1..])
            });
        fields
            .entry(decode_component(key)?)
            .or_default()
            .push(decode_component(value)?);
    }
    Ok(fields)
}

fn boxed_fields(fields: Fields) -> *mut c_void {
    unsafe {
        let mut map = crate::Map_u002Eempty_map();
        for (name, values) in fields {
            let values: Vec<_> = values
                .iter()
                .map(|value| crate::runtime_box_string(value))
                .collect();
            let list = crate::runtime_build_ptr_list_payload(&values);
            for value in values {
                crate::dec_ref(value);
            }
            map =
                crate::runtime_map_insert_owned_local(map, crate::runtime_box_string(&name), list);
        }
        map
    }
}

#[export_name = "reml_profile_service_http_header_v1"]
pub extern "C" fn header_v1(request: *mut c_void, name: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(name) = crate::net_string_from_value(name) else {
            return std::ptr::null_mut();
        };
        let value = header(request, &name.to_ascii_lowercase());
        crate::inc_ref(value);
        value
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_profile_service_http_json_body_v1"]
pub extern "C" fn json_body_v1(request: *mut c_void) -> *mut c_void {
    input_result(
        || {
            let bytes = body(request, "application/json")?;
            let text = std::str::from_utf8(&bytes).map_err(|_| {
                InputError::bad_request(
                    "profile.service.invalid_utf8",
                    "JSON body is not valid UTF-8",
                )
            })?;
            json_parse(text, JsonLimits::default()).map_err(|error| {
                let status = if error.code == "std.encode.json.input_limit_exceeded" {
                    413
                } else {
                    400
                };
                InputError::new(status, error.code, "JSON body could not be decoded")
            })
        },
        crate::runtime_json_value,
    )
}

#[export_name = "reml_profile_service_http_form_v1"]
pub extern "C" fn form_v1(request: *mut c_void) -> *mut c_void {
    input_result(
        || decode_fields(&body(request, "application/x-www-form-urlencoded")?),
        boxed_fields,
    )
}

#[export_name = "reml_profile_service_http_query_v1"]
pub extern "C" fn query_v1(request: *mut c_void) -> *mut c_void {
    input_result(
        || {
            let url = crate::p50_record_field(request, 1, 4)
                .and_then(|url| unsafe { crate::net_url_abi::url_id_from_boxed_value(url) })
                .and_then(crate::net_url_abi::load_url_handle)
                .ok_or_else(InputError::invalid_request)?;
            decode_fields(url.query().unwrap_or_default().as_bytes())
        },
        boxed_fields,
    )
}

#[export_name = "reml_profile_service_http_form_require_one_v1"]
pub extern "C" fn require_one_v1(fields: *mut c_void, name: *mut c_void) -> *mut c_void {
    input_result(
        || {
            let name = unsafe { crate::net_string_from_value(name) }
                .ok_or_else(InputError::invalid_fields)?;
            let values = map_string_key(fields, &name);
            if !values.is_null()
                && !matches!(
                    unsafe { crate::reml_get_type_tag(values) },
                    crate::REML_TAG_LIST | crate::REML_TAG_ARRAY
                )
            {
                return Err(InputError::invalid_fields());
            }
            let values = unsafe { crate::runtime_collect_ptr_list(values) };
            match values.as_slice() {
                [] => Err(InputError::new(
                    422,
                    "profile.service.missing_field",
                    "required field is missing",
                )),
                [value] => Ok(*value),
                _ => Err(InputError::new(
                    422,
                    "profile.service.duplicate_field",
                    "required field occurs more than once",
                )),
            }
        },
        |value| {
            unsafe { crate::inc_ref(value) };
            value
        },
    )
}

#[export_name = "reml_profile_service_http_input_error_v1"]
pub extern "C" fn input_error_v1(error: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let status = crate::p50_record_field(error, 0, 3)
            .and_then(|value| unsafe { super::integer(value) })
            .filter(|status| matches!(status, 400 | 413 | 415 | 422 | 500))
            .unwrap_or(500);
        let message = crate::p50_record_field(error, 2, 3)
            .and_then(|value| unsafe { crate::net_string_from_value(value) })
            .unwrap_or_else(|| "HTTP input decoding failed".into());
        response(status, message.as_bytes(), "text/plain; charset=utf-8")
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_profile_service_http_html_v1"]
pub extern "C" fn html_v1(status: *mut c_void, html: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(status) = response_status_code(status) else {
            return std::ptr::null_mut();
        };
        let html = crate::net_string_from_value(html).unwrap_or_default();
        response(status, html.as_bytes(), "text/html; charset=utf-8")
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_profile_service_http_redirect_v1"]
pub extern "C" fn redirect_v1(status: *mut c_void, location: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = (|| {
            let status = response_status_code(status)
                .filter(|status| matches!(status, 301 | 302 | 303 | 307 | 308))
                .ok_or_else(|| {
                    ServiceError::new(
                        ServiceErrorKind::InvalidStatus,
                        "profile.service.invalid_redirect_status",
                        "redirect requires status 301, 302, 303, 307 or 308",
                    )
                })?;
            let location = crate::net_string_from_value(location)
                .filter(|value| {
                    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_graphic())
                })
                .ok_or_else(|| {
                    ServiceError::new(
                        ServiceErrorKind::InvalidAddress,
                        "profile.service.invalid_redirect_location",
                        "redirect location must be nonempty ASCII without whitespace",
                    )
                })?;
            Ok(response_with_headers(
                status,
                b"",
                &[("location", &location)],
            ))
        })();
        result(outcome, |value| value)
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_decoding_retains_repeats_empty_values_and_encoded_delimiters() {
        let fields = decode_fields(b"&tag=%26%3D&tag=a+b&t=%E6%9C%AC&empty&literal=%2B&&").unwrap();
        assert_eq!(fields["tag"], ["&=", "a b"]);
        assert_eq!(fields["t"], ["本"]);
        assert_eq!(fields["empty"], [""]);
        assert_eq!(fields["literal"], ["+"]);
        assert!(decode_fields(b"").unwrap().is_empty());
    }

    #[test]
    fn field_decoding_rejects_incomplete_and_invalid_encoded_values() {
        for input in [b"a=%".as_slice(), b"a=%1", b"a=%G0", b"%FF=1", b"a=\xff"] {
            assert_eq!(decode_fields(input).unwrap_err().status, 400);
        }
        let excess = "a=&".repeat(MAX_FIELDS + 1);
        assert_eq!(decode_fields(excess.as_bytes()).unwrap_err().status, 413);
    }

    #[test]
    fn redirect_rejects_unrelated_status_and_multiline_locations() {
        unsafe {
            let ok = crate::reml_adt_new(200, std::ptr::null_mut());
            let see_other = crate::reml_adt_new(303, std::ptr::null_mut());
            let root = crate::runtime_box_string("/");
            let invalid = crate::runtime_box_string("/\r\n");
            for (status, location, code) in [
                (ok, root, "profile.service.invalid_redirect_status"),
                (
                    see_other,
                    invalid,
                    "profile.service.invalid_redirect_location",
                ),
            ] {
                let result = redirect_v1(status, location);
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
                let error = crate::reml_adt_payload(result);
                let error_code = crate::p50_record_field(error, 1, 3).unwrap();
                assert_eq!(
                    crate::net_string_from_value(error_code).as_deref(),
                    Some(code)
                );
                crate::dec_ref(result);
            }
            for value in [ok, see_other, root, invalid] {
                crate::dec_ref(value);
            }
        }
    }
}
