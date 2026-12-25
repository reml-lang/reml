//! Configuration ABI with type witnesses, input I/O, and callback ownership boundaries.
use super::config_diagnostic_abi::{config_result_err, config_runtime_payload};
use super::json_payload_abi::runtime_box_json_value;
use super::schema_abi::{
    runtime_schema_arc_clone, RuntimeConfigDecodeCallback, RuntimeConfigEncodeCallback,
    RuntimeConfigEqualCallback,
};
use super::{
    config_string_from_value, dec_ref, ok_result, reml_adt_payload, reml_get_type_tag,
    reml_is_ctor_tag, reml_result_err_payload, reml_result_ok_payload, reml_std_io_read_line_v2,
    runtime_config_unit_payload, REML_TAG_ADT, RESULT_TAG_OK,
};
use serde_json::Value;
use std::ffi::c_void;

#[export_name = "reml_std_system_config_parse_yaml_stream"]
pub extern "C" fn reml_runtime_config_parse_yaml_stream(
    buffered_reader: *mut c_void,
    schema: *mut c_void,
    type_id: u64,
) -> *mut c_void {
    match runtime_config_read_buffered(buffered_reader) {
        Ok(body) => runtime_config_decode_yaml(&body, schema, type_id, None),
        Err(reason) => config_result_err(config_runtime_payload(
            "config.decode.io",
            reason,
            "buffered-reader",
            vec!["reader".into()],
            None,
            Some("yaml-stream-current".into()),
            vec!["config.parse.yaml-stream".into()],
            Vec::new(),
        )),
    }
}

#[export_name = "reml_std_system_config_load"]
pub extern "C" fn reml_runtime_config_load(
    path: *mut c_void,
    schema: *mut c_void,
    type_id: u64,
) -> *mut c_void {
    let path = match unsafe { config_string_from_value(path) } {
        Ok(Some(path)) => path,
        Ok(None) => String::new(),
        Err(_) => {
            return config_result_err(config_runtime_payload(
                "config.load.invalid",
                "load.invalid",
                "runtime",
                vec!["path".into()],
                None,
                Some("yaml-stream-current".into()),
                vec!["config.parse.yaml-stream".into()],
                Vec::new(),
            ));
        }
    };
    let body = match std::fs::read_to_string(&path) {
        Ok(body) => body,
        Err(error) => {
            return config_result_err(config_runtime_payload(
                "config.load.io",
                &error.to_string(),
                "file",
                vec!["path".into()],
                Some(path),
                None,
                Vec::new(),
                Vec::new(),
            ));
        }
    };
    runtime_config_decode_yaml(&body, schema, type_id, Some(path))
}

fn runtime_config_decode_yaml(
    body: &str,
    schema: *mut c_void,
    type_id: u64,
    mut manifest_path: Option<String>,
) -> *mut c_void {
    if type_id == 0 {
        return config_decode_witness_diagnostic(
            "config.decode.type_identity_missing",
            "type_identity_missing",
            "schema",
            manifest_path,
        );
    }
    let Some(schema) = (unsafe { runtime_schema_arc_clone(schema) }) else {
        return config_decode_witness_diagnostic(
            "config.decode.schema_invalid",
            "schema_invalid",
            "schema",
            manifest_path,
        );
    };
    if !schema.config_witness.bind(type_id) {
        return config_decode_witness_diagnostic(
            "config.decode.type_mismatch",
            "type_mismatch",
            "schema",
            manifest_path,
        );
    }
    let value = match parse_config_yaml(body, &mut manifest_path) {
        Ok(value) => value,
        Err(error) => return error,
    };
    let encoded = unsafe { runtime_box_json_value(&value) };
    let decoded = unsafe { decode_config_payload(encoded, schema.config_witness.decode) };
    if decoded.is_null() {
        config_decode_witness_diagnostic(
            "config.decode.witness_failed",
            "witness_failed",
            "document",
            manifest_path,
        )
    } else {
        unsafe { reml_result_ok_payload(decoded) }
    }
}

fn runtime_config_read_buffered(reader: *mut c_void) -> Result<String, &'static str> {
    let reader = buffered_reader_value(reader)?;
    let mut body = String::new();
    loop {
        let line = unsafe { reml_std_io_read_line_v2(reader) };
        match unsafe { buffered_line_text(line) } {
            Err(reason) => {
                if !line.is_null() {
                    unsafe { dec_ref(line) };
                }
                return Err(reason);
            }
            Ok(None) => {
                unsafe { dec_ref(line) };
                return Ok(body);
            }
            Ok(Some(text)) => {
                body.push_str(&text);
                body.push('\n');
                unsafe { dec_ref(line) };
            }
        }
    }
}

#[export_name = "reml_std_system_config_validate"]
pub extern "C" fn reml_runtime_config_validate(
    value: *mut c_void,
    schema: *mut c_void,
    type_id: u64,
) -> *mut c_void {
    if value.is_null() || type_id == 0 {
        return runtime_config_generic_diagnostic(
            "config.validate.type_identity_missing",
            "validate.type_identity_missing",
        );
    }
    let Some(schema) = (unsafe { runtime_schema_arc_clone(schema) }) else {
        return runtime_config_generic_diagnostic(
            "config.validate.schema_invalid",
            "validate.schema_invalid",
        );
    };
    if !schema.config_witness.bind(type_id) {
        return runtime_config_generic_diagnostic(
            "config.validate.type_mismatch",
            "validate.type_mismatch",
        );
    }
    let result = unsafe {
        validate_config_roundtrip(
            value,
            schema.config_witness.encode,
            schema.config_witness.decode,
            schema.config_witness.equal,
        )
    };
    config_validation_result(result)
}

fn runtime_config_generic_diagnostic(code: &str, reason: &str) -> *mut c_void {
    config_result_err(config_runtime_payload(
        code,
        reason,
        "runtime-witness",
        vec!["diff".into()],
        None,
        None,
        Vec::new(),
        Vec::new(),
    ))
}

fn config_decode_witness_diagnostic(
    code: &str,
    reason: &str,
    field: &str,
    manifest_path: Option<String>,
) -> *mut c_void {
    config_result_err(config_runtime_payload(
        code,
        reason,
        "runtime-witness",
        vec![field.into()],
        manifest_path,
        None,
        Vec::new(),
        Vec::new(),
    ))
}

unsafe fn decode_config_payload(
    encoded: *mut c_void,
    decode: RuntimeConfigDecodeCallback,
) -> *mut c_void {
    let decoded = unsafe { decode(encoded) };
    unsafe { dec_ref(encoded) };
    decoded
}

fn buffered_reader_value(reader: *mut c_void) -> Result<*mut c_void, &'static str> {
    if reader.is_null() {
        return Err("reader_missing");
    }
    // The current LLVM record-boundary adapter preserves the native `Ok` envelope
    // after `IO.buffered(...)?`. Accept that borrowed compatibility shape as well as
    // the canonical direct `BufferedReader` carrier; never accept an `Err` envelope.
    let reader = if unsafe { reml_get_type_tag(reader) } == REML_TAG_ADT
        && unsafe { reml_is_ctor_tag(reader, RESULT_TAG_OK) }
    {
        unsafe { reml_adt_payload(reader) }
    } else {
        reader
    };
    if reader.is_null() {
        return Err("reader_missing");
    }
    Ok(reader)
}

unsafe fn buffered_line_text(line: *mut c_void) -> Result<Option<String>, &'static str> {
    if line.is_null() || !unsafe { reml_is_ctor_tag(line, RESULT_TAG_OK) } {
        return Err("reader_failed");
    }
    let payload = unsafe { reml_adt_payload(line) };
    if payload.is_null() {
        return Ok(None);
    }
    let text = (unsafe { config_string_from_value(payload) })
        .ok()
        .flatten()
        .ok_or("reader_line_invalid")?;
    Ok(Some(text))
}

enum ConfigRoundtripFailure {
    Encode,
    Decode,
}

unsafe fn validate_config_roundtrip(
    value: *mut c_void,
    encode: RuntimeConfigEncodeCallback,
    decode: RuntimeConfigDecodeCallback,
    equal: RuntimeConfigEqualCallback,
) -> Result<bool, ConfigRoundtripFailure> {
    let encoded = unsafe { encode(value) };
    if encoded.is_null() {
        return Err(ConfigRoundtripFailure::Encode);
    }
    let decoded = unsafe { decode_config_payload(encoded, decode) };
    if decoded.is_null() {
        return Err(ConfigRoundtripFailure::Decode);
    }
    let result = unsafe { equal(value, decoded) };
    unsafe { dec_ref(decoded) };
    Ok(result)
}

fn parse_config_yaml(body: &str, manifest_path: &mut Option<String>) -> Result<Value, *mut c_void> {
    match serde_yaml::from_str::<Value>(body) {
        Ok(value) => Ok(value),
        Err(error) => Err(config_result_err(config_runtime_payload(
            "config.decode.invalid",
            &error.to_string(),
            "yaml-stream",
            vec!["document".into()],
            manifest_path.take(),
            Some("yaml-stream-current".into()),
            Vec::new(),
            Vec::new(),
        ))),
    }
}

fn config_validation_result(result: Result<bool, ConfigRoundtripFailure>) -> *mut c_void {
    match result {
        Ok(true) => ok_result(unsafe { runtime_config_unit_payload() }),
        Ok(false) => runtime_config_generic_diagnostic(
            "config.validate.roundtrip_mismatch",
            "validate.roundtrip_mismatch",
        ),
        Err(ConfigRoundtripFailure::Encode) => runtime_config_generic_diagnostic(
            "config.validate.encode_failed",
            "validate.encode_failed",
        ),
        Err(ConfigRoundtripFailure::Decode) => runtime_config_generic_diagnostic(
            "config.validate.decode_failed",
            "validate.decode_failed",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema_abi::{runtime_schema_into_ptr, RuntimeSchemaHandle};
    use crate::{reml_box_i64, runtime_guard_diagnostic_from_public, RESULT_TAG_ERR};
    use std::sync::Mutex;

    static CALLBACKS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    unsafe fn empty_encode(_: *mut c_void) -> *mut c_void {
        CALLBACKS.lock().unwrap().push("encode");
        std::ptr::null_mut()
    }

    unsafe fn replacement_decode(value: *mut c_void) -> *mut c_void {
        CALLBACKS.lock().unwrap().push("decode");
        assert!(value.is_null());
        unsafe { reml_box_i64(77) }
    }

    unsafe fn different(_: *mut c_void, _: *mut c_void) -> bool {
        CALLBACKS.lock().unwrap().push("equal");
        false
    }

    fn callback_schema() -> *mut c_void {
        let mut handle = RuntimeSchemaHandle::new(crate::data::Schema::default());
        handle.config_witness.encode = empty_encode;
        handle.config_witness.decode = replacement_decode;
        handle.config_witness.equal = different;
        runtime_schema_into_ptr(handle)
    }

    fn diagnostic_code(result: *mut c_void) -> &'static str {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let diagnostic =
            unsafe { runtime_guard_diagnostic_from_public(reml_adt_payload(result)) }.unwrap();
        diagnostic.code
    }

    #[test]
    fn config_buffered_line_distinguishes_end_failure_and_borrowed_results() {
        assert_eq!(
            unsafe { buffered_line_text(std::ptr::null_mut()) },
            Err("reader_failed")
        );
        let end = unsafe { reml_result_ok_payload(std::ptr::null_mut()) };
        assert_eq!(unsafe { buffered_line_text(end) }, Ok(None));
        unsafe { dec_ref(end) };
        let invalid = unsafe { reml_result_ok_payload(reml_box_i64(7)) };
        assert_eq!(
            unsafe { buffered_line_text(invalid) },
            Err("reader_line_invalid")
        );
        unsafe { dec_ref(invalid) };
        let error = unsafe { reml_result_err_payload(crate::runtime_box_string("error")) };
        assert_eq!(unsafe { buffered_line_text(error) }, Err("reader_failed"));
        unsafe { dec_ref(error) };
        let line = unsafe { reml_result_ok_payload(crate::runtime_box_string("line")) };
        assert_eq!(unsafe { buffered_line_text(line) }, Ok(Some("line".into())));
        assert_eq!(
            unsafe { config_string_from_value(reml_adt_payload(line)) }
                .unwrap()
                .as_deref(),
            Some("line")
        );
        unsafe { dec_ref(line) };
        assert_eq!(
            buffered_reader_value(std::ptr::null_mut()),
            Err("reader_missing")
        );
    }

    #[test]
    fn config_validate_and_compare_distinguish_callback_conditions_after_null_encoding() {
        let schema = callback_schema();
        let old = unsafe { reml_box_i64(1) };
        let new = unsafe { reml_box_i64(2) };
        CALLBACKS.lock().unwrap().clear();
        let result = reml_runtime_config_validate(old, schema, 7);
        assert_eq!(diagnostic_code(result), "config.validate.encode_failed");
        assert_eq!(*CALLBACKS.lock().unwrap(), ["encode"]);
        unsafe { dec_ref(result) };
        CALLBACKS.lock().unwrap().clear();
        let result = crate::reml_runtime_config_compare(old, new, schema, 7);
        assert_eq!(diagnostic_code(result), "config.compare.encode_failed");
        assert_eq!(*CALLBACKS.lock().unwrap(), ["equal", "encode"]);
        unsafe {
            dec_ref(result);
            dec_ref(old);
            dec_ref(new);
        }
        crate::reml_runtime_data_schema_release(schema);
    }

    #[test]
    fn config_yaml_checks_type_identity_schema_and_binding_before_syntax() {
        for (type_id, code) in [
            (0, "config.decode.type_identity_missing"),
            (1, "config.decode.schema_invalid"),
        ] {
            let result =
                runtime_config_decode_yaml("[", std::ptr::null_mut(), type_id, Some("path".into()));
            assert_eq!(diagnostic_code(result), code);
            unsafe { dec_ref(result) };
        }
        let schema =
            runtime_schema_into_ptr(RuntimeSchemaHandle::new(crate::data::Schema::default()));
        let handle = unsafe { runtime_schema_arc_clone(schema) }.unwrap();
        assert!(handle.config_witness.bind(7));
        drop(handle);
        let result = runtime_config_decode_yaml("[", schema, 8, None);
        assert_eq!(diagnostic_code(result), "config.decode.type_mismatch");
        unsafe { dec_ref(result) };
        let result = runtime_config_decode_yaml("[", schema, 7, None);
        assert_eq!(diagnostic_code(result), "config.decode.invalid");
        unsafe { dec_ref(result) };
        crate::reml_runtime_data_schema_release(schema);
    }
}
