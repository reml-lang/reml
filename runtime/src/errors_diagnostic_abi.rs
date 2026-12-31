//! `std.errors` diagnostic conversion, redaction, rendering, and record updates.
use super::diagnostic_payload_abi::runtime_build_guard_diagnostic_payload;
use super::{
    dec_ref, inc_ref, p50_errors_record_fields, reml_box_bool, reml_get_type_tag, reml_is_ctor_tag,
    reml_record_from, reml_unbox_i64, runtime_box_string, runtime_string_from_abi,
    runtime_string_to_abi, Map_u002Eempty_map, REML_TAG_INT,
};
use crate::capability_abi_decode::capability_abi_string_from_ptr;
use std::ffi::c_void;

use super::collections_map_abi::runtime_map_insert_owned_local;

fn p50_errors_guard_diagnostic(code: &'static str, message: String) -> *mut c_void {
    unsafe {
        runtime_build_guard_diagnostic_payload(&crate::prelude::ensure::GuardDiagnostic {
            code,
            domain: "runtime",
            severity: crate::prelude::ensure::DiagnosticSeverity::Error,
            message,
            notes: Vec::new(),
            extensions: serde_json::Map::new(),
            audit_metadata: serde_json::Map::new(),
        })
    }
}

#[export_name = "reml_std_errors_diagnostic_from_error_v1"]
pub extern "C" fn reml_std_errors_diagnostic_from_error_v1(
    error: *mut c_void,
    into_diagnostic_dictionary: i64,
) -> *mut c_void {
    let diagnostic = match into_diagnostic_dictionary {
        0 => capability_abi_string_from_ptr(error)
            .map(|message| p50_errors_guard_diagnostic("errors.from_str", message))
            .unwrap_or(std::ptr::null_mut()),
        1 => reml_diagnostic_from_collect_error(error),
        2 => diagnostic_from_statistics_error(error),
        _ => std::ptr::null_mut(),
    };
    unsafe { dec_ref(error) };
    diagnostic
}

fn diagnostic_from_statistics_error(error: *mut c_void) -> *mut c_void {
    use crate::numeric::{StatisticsError, StatisticsErrorKind};
    use crate::prelude::ensure::IntoDiagnostic;

    let Some([kind, message]) = (unsafe { p50_errors_record_fields(error, 2) })
        .and_then(|fields| <[_; 2]>::try_from(fields.as_slice()).ok())
    else {
        return std::ptr::null_mut();
    };
    let Some(kind) = StatisticsErrorKind::ALL
        .into_iter()
        .find(|candidate| unsafe { reml_is_ctor_tag(kind, candidate.tag()) })
    else {
        return std::ptr::null_mut();
    };
    let Some(message) = capability_abi_string_from_ptr(message) else {
        return std::ptr::null_mut();
    };
    let mut diagnostic = StatisticsError::new(kind, &message).into_diagnostic();
    diagnostic.message = message;
    unsafe { runtime_build_guard_diagnostic_payload(&diagnostic) }
}

/// Borrows the public `CollectError` in declaration order and returns a diagnostic.
#[no_mangle]
pub extern "C" fn reml_diagnostic_from_collect_error(error: *mut c_void) -> *mut c_void {
    let Some(fields) = (unsafe { p50_errors_record_fields(error, 5) }) else {
        return std::ptr::null_mut();
    };
    capability_abi_string_from_ptr(fields[1])
        .map(|message| p50_errors_guard_diagnostic("collections.collect", message))
        .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_std_errors_diagnostic_from_error_closure_v1"]
pub extern "C" fn reml_std_errors_diagnostic_from_error_closure_v1(
    _environment: *mut c_void,
    argument_count: i64,
    arguments: *mut *mut c_void,
) -> *mut c_void {
    let Some((error, dictionary)) =
        (unsafe { diagnostic_closure_arguments(argument_count, arguments) })
    else {
        return std::ptr::null_mut();
    };
    unsafe {
        inc_ref(error);
        reml_std_errors_diagnostic_from_error_v1(error, reml_unbox_i64(dictionary))
    }
}

unsafe fn p50_errors_redacted_extensions(
    extensions: *mut c_void,
    preserve_existing: bool,
) -> *mut c_void {
    let map = if preserve_existing && !extensions.is_null() {
        unsafe { inc_ref(extensions) };
        extensions
    } else {
        unsafe { Map_u002Eempty_map() }
    };
    unsafe {
        runtime_map_insert_owned_local(
            map,
            runtime_box_string("privacy.redacted"),
            reml_box_bool(1),
        )
    }
}

#[export_name = "reml_std_errors_diagnostic_redact_v1"]
pub extern "C" fn reml_std_errors_diagnostic_redact_v1(
    diagnostic: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    if unsafe { reml_is_ctor_tag(policy, 0) } {
        return diagnostic;
    }
    let Some(mut fields) = (unsafe {
        p50_errors_record_fields(
            diagnostic,
            crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
        )
    }) else {
        unsafe { dec_ref(diagnostic) };
        return std::ptr::null_mut();
    };
    let strict = unsafe { reml_is_ctor_tag(policy, 2) };
    let extensions = unsafe { p50_errors_redacted_extensions(fields[19], !strict) };
    redact_sensitive_fields(&mut fields, extensions);
    let strict_message = strict.then(|| unsafe { runtime_box_string("[redacted]") });
    if let Some(message) = strict_message {
        redact_strict_fields(&mut fields, message);
    }
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(extensions);
        if let Some(message) = strict_message {
            dec_ref(message);
        }
        dec_ref(diagnostic);
    }
    result
}

fn p50_errors_diagnostic_label(value: *mut c_void, labels: &[&'static str]) -> &'static str {
    labels
        .iter()
        .enumerate()
        .find_map(|(index, label)| {
            unsafe { reml_is_ctor_tag(value, index as i32) }.then_some(*label)
        })
        .unwrap_or("unknown")
}

#[export_name = "reml_std_errors_diagnostic_render_v1"]
pub extern "C" fn reml_std_errors_diagnostic_render_v1(
    diagnostic: *mut c_void,
    style: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let Some(fields) = (unsafe {
        p50_errors_record_fields(
            diagnostic,
            crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
        )
    }) else {
        return unsafe { runtime_string_to_abi("") };
    };
    let message = capability_abi_string_from_ptr(fields[2]).unwrap_or_default();
    let code = capability_abi_string_from_ptr(fields[7]).unwrap_or_else(|| "diagnostic".into());
    let severity = p50_errors_diagnostic_label(fields[3], &["error", "warning", "info", "hint"]);
    let domain = p50_errors_diagnostic_label(
        fields[5],
        &[
            "parser", "effect", "runtime", "time", "text", "template", "io", "path", "net",
            "config", "data", "type", "target", "bridge",
        ],
    );
    let rendered = diagnostic_render_text(
        diagnostic_render_style(style),
        &code,
        &message,
        severity,
        domain,
    );
    unsafe { runtime_string_to_abi(&rendered) }
}

#[export_name = "reml_std_errors_diagnostic_with_cause_v1"]
pub extern "C" fn reml_std_errors_diagnostic_with_cause_v1(
    diagnostic: *mut c_void,
    cause: *mut c_void,
) -> *mut c_void {
    let Some(mut fields) = (unsafe {
        p50_errors_record_fields(
            diagnostic,
            crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
        )
    }) else {
        unsafe {
            dec_ref(diagnostic);
            dec_ref(cause);
        }
        return std::ptr::null_mut();
    };
    let extensions = unsafe { diagnostic_extensions_owner(fields[19]) };
    let extensions =
        unsafe { runtime_map_insert_owned_local(extensions, runtime_box_string("cause"), cause) };
    fields[19] = extensions;
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(extensions);
        dec_ref(diagnostic);
    }
    result
}

#[export_name = "reml_std_errors_diagnostic_with_context_v1"]
pub extern "C" fn reml_std_errors_diagnostic_with_context_v1(
    diagnostic: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
    value: *mut c_void,
) -> *mut c_void {
    let Some(mut fields) = (unsafe {
        p50_errors_record_fields(
            diagnostic,
            crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
        )
    }) else {
        unsafe { dec_ref(diagnostic) };
        return std::ptr::null_mut();
    };
    let extensions = unsafe { diagnostic_extensions_owner(fields[19]) };
    let key = unsafe { runtime_box_string(&runtime_string_from_abi(key)) };
    unsafe { inc_ref(value) };
    let extensions = unsafe { runtime_map_insert_owned_local(extensions, key, value) };
    fields[19] = extensions;
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(extensions);
        dec_ref(diagnostic);
    }
    result
}

#[export_name = "reml_std_errors_diagnostic_with_source_v1"]
pub extern "C" fn reml_std_errors_diagnostic_with_source_v1(
    diagnostic: *mut c_void,
    span: *mut c_void,
) -> *mut c_void {
    let Some(mut fields) = (unsafe {
        p50_errors_record_fields(
            diagnostic,
            crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
        )
    }) else {
        unsafe { dec_ref(diagnostic) };
        return std::ptr::null_mut();
    };
    fields[9] = span;
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe { dec_ref(diagnostic) };
    result
}

unsafe fn diagnostic_closure_arguments(
    argument_count: i64,
    arguments: *mut *mut c_void,
) -> Option<(*mut c_void, *mut c_void)> {
    if argument_count != 2 || arguments.is_null() {
        return None;
    }
    let error = unsafe { *arguments };
    let dictionary = unsafe { *arguments.add(1) };
    if error.is_null()
        || dictionary.is_null()
        || unsafe { reml_get_type_tag(dictionary) } != REML_TAG_INT
    {
        return None;
    }
    Some((error, dictionary))
}

unsafe fn diagnostic_extensions_owner(extensions: *mut c_void) -> *mut c_void {
    if extensions.is_null() {
        unsafe { Map_u002Eempty_map() }
    } else {
        unsafe { inc_ref(extensions) };
        extensions
    }
}

fn redact_sensitive_fields(fields: &mut [*mut c_void], extensions: *mut c_void) {
    fields[6] = std::ptr::null_mut();
    fields[10] = std::ptr::null_mut();
    fields[19] = extensions;
}

fn redact_strict_fields(fields: &mut [*mut c_void], message: *mut c_void) {
    fields[2] = message;
    fields[13] = std::ptr::null_mut();
    fields[14] = std::ptr::null_mut();
    fields[15] = std::ptr::null_mut();
}

enum DiagnosticRenderStyle {
    Compact,
    Json,
    Full,
}

fn diagnostic_render_style(style: *mut c_void) -> DiagnosticRenderStyle {
    if unsafe { reml_is_ctor_tag(style, 1) } {
        DiagnosticRenderStyle::Compact
    } else if unsafe { reml_is_ctor_tag(style, 2) } {
        DiagnosticRenderStyle::Json
    } else {
        DiagnosticRenderStyle::Full
    }
}

fn diagnostic_render_text(
    style: DiagnosticRenderStyle,
    code: &str,
    message: &str,
    severity: &str,
    domain: &str,
) -> String {
    match style {
        DiagnosticRenderStyle::Compact => format!("{code}: {message}"),
        DiagnosticRenderStyle::Json => {
            serde_json::json!({"code":code,"domain":domain,"message":message,"severity":severity})
                .to_string()
        }
        DiagnosticRenderStyle::Full => format!("{severity}[{domain}] {code}: {message}"),
    }
}

#[cfg(test)]
mod diagnostic_api_boundary_tests {
    use super::*;
    use crate::{reml_box_i64, reml_string_release, runtime_owned_record};

    fn abi(value: &'static [u8]) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    #[test]
    fn diagnostic_dictionary_and_closure_rejection_preserve_borrowed_inputs() {
        unsafe {
            let source = runtime_box_string("borrowed error");
            inc_ref(source);
            assert!(reml_std_errors_diagnostic_from_error_v1(source, 99).is_null());
            assert_eq!(
                capability_abi_string_from_ptr(source).as_deref(),
                Some("borrowed error")
            );
            let dictionary = reml_box_i64(0);
            let mut arguments = [source, dictionary];
            assert!(reml_std_errors_diagnostic_from_error_closure_v1(
                std::ptr::null_mut(),
                1,
                arguments.as_mut_ptr()
            )
            .is_null());
            let diagnostic = reml_std_errors_diagnostic_from_error_closure_v1(
                std::ptr::null_mut(),
                2,
                arguments.as_mut_ptr(),
            );
            assert_eq!(
                capability_abi_string_from_ptr(
                    p50_errors_record_fields(
                        diagnostic,
                        crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
                    )
                    .unwrap()[2]
                )
                .as_deref(),
                Some("borrowed error")
            );
            dec_ref(diagnostic);
            assert_eq!(
                capability_abi_string_from_ptr(source).as_deref(),
                Some("borrowed error")
            );
            dec_ref(source);
            dec_ref(dictionary);
            let message = runtime_box_string("collect failure");
            let record = runtime_owned_record(vec![
                std::ptr::null_mut(),
                message,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ]);
            let diagnostic = reml_std_errors_diagnostic_from_error_v1(record, 1);
            assert_eq!(
                capability_abi_string_from_ptr(
                    p50_errors_record_fields(
                        diagnostic,
                        crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS
                    )
                    .unwrap()[7]
                )
                .as_deref(),
                Some("collections.collect")
            );
            dec_ref(diagnostic);
            assert!(reml_std_errors_diagnostic_from_error_v1(
                runtime_box_string("wrong layout"),
                1
            )
            .is_null());
        }
    }

    #[test]
    fn diagnostic_rendering_preserves_policy_fallback_and_borrowed_context() {
        unsafe {
            let original =
                reml_std_errors_diagnostic_from_error_v1(runtime_box_string("visible"), 0);
            let keep = crate::reml_adt_new(0, std::ptr::null_mut());
            assert_eq!(
                reml_std_errors_diagnostic_redact_v1(original, keep),
                original
            );
            dec_ref(keep);
            let value = runtime_box_string("context");
            let contextual =
                reml_std_errors_diagnostic_with_context_v1(original, abi(b"request"), value);
            let span = crate::reml_adt_new(7, std::ptr::null_mut());
            let sourced = reml_std_errors_diagnostic_with_source_v1(contextual, span);
            let policy = crate::reml_adt_new(99, std::ptr::null_mut());
            let redacted = reml_std_errors_diagnostic_redact_v1(sourced, policy);
            let fields = p50_errors_record_fields(
                redacted,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
            )
            .unwrap();
            assert_eq!(fields[9], span);
            assert!(fields[6].is_null());
            assert!(fields[10].is_null());
            assert_eq!(
                capability_abi_string_from_ptr(fields[2]).as_deref(),
                Some("visible")
            );
            for (tag, expected) in [
                (0, "error[runtime] errors.from_str: visible"),
                (99, "error[runtime] errors.from_str: visible"),
            ] {
                let style = crate::reml_adt_new(tag, std::ptr::null_mut());
                let rendered = reml_std_errors_diagnostic_render_v1(redacted, style);
                assert_eq!(runtime_string_from_abi(rendered), expected);
                reml_string_release(rendered);
                dec_ref(style);
            }
            let style = crate::reml_adt_new(2, std::ptr::null_mut());
            let rendered = reml_std_errors_diagnostic_render_v1(redacted, style);
            let json: serde_json::Value =
                serde_json::from_str(&runtime_string_from_abi(rendered)).unwrap();
            assert_eq!(
                json,
                serde_json::json!({"code":"errors.from_str","domain":"runtime","message":"visible","severity":"error"})
            );
            reml_string_release(rendered);
            dec_ref(style);
            dec_ref(redacted);
            assert_eq!(
                capability_abi_string_from_ptr(value).as_deref(),
                Some("context")
            );
            assert!(reml_is_ctor_tag(span, 7));
            dec_ref(policy);
            dec_ref(value);
            dec_ref(span);
        }
    }
}
