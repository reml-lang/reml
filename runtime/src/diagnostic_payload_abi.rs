//! Canonical native diagnostic payload construction and borrowed decoding.
use super::audit_context_abi::audit_context_metadata;
use super::collections_map_abi::runtime_map_insert_owned_local;
use super::{
    config_string_from_value, dec_ref, p50_errors_record_fields, reml_adt_new, reml_box_i64,
    reml_is_ctor_tag, reml_record_from, reml_record_pattern_field, runtime_box_string,
    runtime_build_ptr_list_payload, runtime_json_from_value, runtime_json_value,
    Map_u002Eempty_map,
};
use crate::{audit::AuditEnvelope, data::json::Json};
use serde_json::{Map, Value};
use std::ffi::{c_void, CStr};

pub(super) unsafe fn runtime_decode_audit_envelope(value: *mut c_void) -> Option<AuditEnvelope> {
    unsafe {
        p50_errors_record_fields(value, 4)?;
        let field = |label: &CStr, slot: &CStr| {
            reml_record_pattern_field(value, label.as_ptr(), slot.as_ptr())
        };
        let change_set = field(c"change_set", c"1");
        Some(AuditEnvelope {
            audit_id: config_string_from_value(field(c"audit_id", c"0")).ok()?,
            change_set: if change_set.is_null() {
                None
            } else {
                Some(runtime_json_from_value(change_set)?.as_serde().clone())
            },
            capability: config_string_from_value(field(c"capability", c"2")).ok()?,
            metadata: audit_context_metadata(field(c"metadata", c"3"))?,
        })
    }
}

unsafe fn box_json_map(values: &Map<String, Value>) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    for (key, value) in values {
        let key = unsafe { runtime_box_string(key) };
        let value = runtime_json_value(Json::from_serde(value.clone()));
        map = unsafe { runtime_map_insert_owned_local(map, key, value) };
    }
    map
}

unsafe fn box_audit_envelope(audit: &AuditEnvelope) -> *mut c_void {
    let optional_text = |text: Option<&str>| {
        text.map_or(std::ptr::null_mut(), |text| unsafe {
            runtime_box_string(text)
        })
    };
    unsafe {
        owned_record(vec![
            optional_text(audit.audit_id.as_deref()),
            audit
                .change_set
                .as_ref()
                .map_or(std::ptr::null_mut(), |value| {
                    runtime_json_value(Json::from_serde(value.clone()))
                }),
            optional_text(audit.capability.as_deref()),
            box_json_map(&audit.metadata),
        ])
    }
}

pub(crate) unsafe fn runtime_build_guard_diagnostic_payload(
    diagnostic: &crate::prelude::ensure::GuardDiagnostic,
) -> *mut c_void {
    unsafe { runtime_build_guard_diagnostic_with_audit(diagnostic, std::ptr::null_mut()) }
}

/// Projects a parser diagnostic with its source spans into the public record.
pub(crate) unsafe fn runtime_build_parser_diagnostic_payload(
    guard: &crate::prelude::ensure::GuardDiagnostic,
    diagnostic: &crate::diagnostics::Diagnostic,
) -> *mut c_void {
    use crate::diagnostics::{FixIt, Recoverability};

    let optional_text = |text: Option<&str>| {
        text.map_or(std::ptr::null_mut(), |text| unsafe {
            runtime_box_string(text)
        })
    };
    let span_value = |span: &crate::parse::Span| unsafe {
        let position = |position: crate::parse::InputPosition| {
            input_position(
                position.byte as i64,
                position.line as i64,
                position.column as i64,
            )
        };
        owned_record(vec![position(span.start), position(span.end)])
    };
    unsafe {
        let record = runtime_build_guard_diagnostic_payload(guard);
        let fields = p50_errors_record_fields(record, 23).expect("public diagnostic layout");
        let mut projected = fields.to_vec();
        let secondary = diagnostic.secondary.iter().map(|label| {
            owned_record(vec![
                span_value(&label.span),
                optional_text(label.message.as_deref()),
            ])
        });
        let notes = diagnostic.notes.iter().map(|note| {
            owned_record(vec![
                runtime_box_string(&note.label),
                runtime_box_string(&note.message),
                note.span.as_ref().map_or(std::ptr::null_mut(), span_value),
            ])
        });
        let replacements = [
            (2, runtime_box_string(&diagnostic.message)),
            (
                3,
                reml_adt_new(
                    diagnostic_severity_tag(&diagnostic.severity),
                    std::ptr::null_mut(),
                ),
            ),
            (6, optional_text(diagnostic.source_dsl.as_deref())),
            (7, optional_text(diagnostic.code.as_deref())),
            (
                8,
                crate::runtime_owned_list(
                    diagnostic
                        .codes
                        .iter()
                        .map(|code| runtime_box_string(code))
                        .collect(),
                ),
            ),
            (9, span_value(&diagnostic.primary)),
            (12, crate::runtime_owned_list(secondary.collect())),
            (13, crate::runtime_owned_list(notes.collect())),
            (
                16,
                crate::runtime_owned_list(
                    diagnostic
                        .fixits
                        .iter()
                        .map(|fix| {
                            let (tag, span, text) = match fix {
                                FixIt::Insert { span, text } => (0, span, Some(text.as_str())),
                                FixIt::Replace { span, text } => (1, span, Some(text.as_str())),
                                FixIt::Delete { span } => (2, span, None),
                            };
                            let span = span_value(span);
                            let payload = if let Some(text) = text {
                                let text = runtime_box_string(text);
                                let tuple = super::reml_tuple_from(2, [span, text].as_mut_ptr());
                                dec_ref(span);
                                dec_ref(text);
                                tuple
                            } else {
                                span
                            };
                            let value = reml_adt_new(tag, payload);
                            dec_ref(payload);
                            value
                        })
                        .collect(),
                ),
            ),
            (
                17,
                diagnostic
                    .expected
                    .as_ref()
                    .map_or(std::ptr::null_mut(), |expected| {
                        let tokens = expected.expected_tokens.iter().map(|token| {
                            owned_record(vec![
                                runtime_box_string(&token.kind),
                                runtime_box_string(&token.label),
                                runtime_box_string(&token.token),
                                optional_text(token.hint.as_deref()),
                            ])
                        });
                        owned_record(vec![
                            optional_text(expected.message.as_deref()),
                            crate::runtime_owned_list(tokens.collect()),
                        ])
                    }),
            ),
            (
                18,
                reml_adt_new(
                    i32::from(diagnostic.recoverability == Recoverability::Fatal),
                    std::ptr::null_mut(),
                ),
            ),
        ];
        for (index, value) in replacements {
            projected[index] = value;
        }
        let result = reml_record_from(projected.len() as i64, projected.as_mut_ptr());
        for (_, value) in replacements {
            dec_ref(value);
        }
        dec_ref(record);
        result
    }
}

pub(crate) unsafe fn runtime_build_guard_diagnostic_with_audit(
    diagnostic: &crate::prelude::ensure::GuardDiagnostic,
    borrowed_audit: *mut c_void,
) -> *mut c_void {
    let schema_version = unsafe { runtime_box_string("4.0.0") };
    let message = unsafe { runtime_box_string(&diagnostic.message) };
    let severity_tag = diagnostic_severity_tag(&diagnostic.severity);
    let severity = unsafe { reml_adt_new(severity_tag, std::ptr::null_mut()) };
    let domain = diagnostic_domain_tag(diagnostic.domain)
        .map_or(std::ptr::null_mut(), |tag| unsafe {
            reml_adt_new(tag, std::ptr::null_mut())
        });
    let code = unsafe { runtime_box_string(diagnostic.code) };
    let codes = unsafe { diagnostic_code_list(diagnostic.code) };
    let primary = unsafe { diagnostic_primary_span() };
    let extensions = unsafe { box_json_map(&diagnostic.extensions) };
    let (audit, audit_metadata) = match unsafe { p50_errors_record_fields(borrowed_audit, 4) } {
        Some(fields) => unsafe {
            super::inc_ref(borrowed_audit);
            super::inc_ref(fields[3]);
            (borrowed_audit, fields[3])
        },
        None => {
            let envelope = diagnostic
                .extensions
                .get("audit.envelope")
                .and_then(|value| AuditEnvelope::from_value(value.clone()).ok())
                .unwrap_or_default();
            (unsafe { box_audit_envelope(&envelope) }, unsafe {
                box_json_map(&diagnostic.audit_metadata)
            })
        }
    };
    let recoverability = unsafe { reml_adt_new(1, std::ptr::null_mut()) };
    let timestamp = unsafe { owned_record(vec![reml_box_i64(0), reml_box_i64(0)]) };

    // The native diagnostic carrier follows the authoring contract's layoutIndex order.
    // The backend's structural conversion reads 23 fields, so a legacy three-field payload would be too short.
    unsafe {
        owned_record(vec![
            schema_version,
            std::ptr::null_mut(), // id
            message,
            severity,
            std::ptr::null_mut(), // severity_hint
            domain,
            std::ptr::null_mut(), // source_dsl
            code,
            codes,
            primary,
            std::ptr::null_mut(), // location
            std::ptr::null_mut(), // span_trace
            std::ptr::null_mut(), // secondary
            std::ptr::null_mut(), // notes
            std::ptr::null_mut(), // hints
            std::ptr::null_mut(), // structured_hints
            std::ptr::null_mut(), // fixits
            std::ptr::null_mut(), // expected
            recoverability,
            extensions,
            audit_metadata,
            audit,
            timestamp,
        ])
    }
}

pub(crate) unsafe fn runtime_guard_diagnostic_from_public(
    value: *mut c_void,
) -> Option<crate::prelude::ensure::GuardDiagnostic> {
    let fields = unsafe { p50_errors_record_fields(value, 23) }?;
    let message = unsafe { config_string_from_value(fields[2]) }
        .ok()
        .flatten()?;
    let code = unsafe { config_string_from_value(fields[7]) }
        .ok()
        .flatten()
        .unwrap_or_else(|| "std.system.diagnostics.emit".into());
    let severity = unsafe { decode_diagnostic_severity(fields[3]) };
    let domain = unsafe { decode_diagnostic_domain(fields[5]) };
    let mut extensions = audit_context_metadata(fields[19]).unwrap_or_default();
    let audit_metadata = audit_context_metadata(fields[20]).unwrap_or_default();
    if let Some(audit) = unsafe { runtime_decode_audit_envelope(fields[21]) } {
        if audit.audit_id.is_some()
            || audit.change_set.is_some()
            || audit.capability.is_some()
            || !audit.metadata.is_empty()
        {
            if let Ok(value) = audit.to_value() {
                extensions.insert("audit.envelope".into(), value);
            }
        }
    }
    Some(crate::prelude::ensure::GuardDiagnostic {
        code: Box::leak(code.into_boxed_str()),
        domain,
        severity,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata,
    })
}
unsafe fn owned_record(mut fields: Vec<*mut c_void>) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        if !field.is_null() {
            unsafe { dec_ref(field) };
        }
    }
    record
}

unsafe fn input_position(byte: i64, line: i64, column: i64) -> *mut c_void {
    unsafe {
        owned_record(vec![
            reml_box_i64(byte),
            reml_box_i64(line),
            reml_box_i64(column),
        ])
    }
}

fn diagnostic_severity_tag(severity: &crate::prelude::ensure::DiagnosticSeverity) -> i32 {
    match severity {
        crate::prelude::ensure::DiagnosticSeverity::Error => 0,
        crate::prelude::ensure::DiagnosticSeverity::Warning => 1,
        crate::prelude::ensure::DiagnosticSeverity::Info => 2,
        crate::prelude::ensure::DiagnosticSeverity::Hint => 3,
    }
}

fn diagnostic_domain_tag(domain: &str) -> Option<i32> {
    match domain {
        "parser" => Some(0),
        "effect" | "effects" => Some(1),
        "runtime" => Some(2),
        "time" => Some(3),
        "text" => Some(4),
        "template" => Some(5),
        "io" => Some(6),
        "path" => Some(7),
        "net" | "network" => Some(8),
        "config" => Some(9),
        "data" => Some(10),
        "type" => Some(11),
        "target" => Some(12),
        "bridge" | "ffi" => Some(13),
        _ => None,
    }
}

unsafe fn diagnostic_code_list(code: &str) -> *mut c_void {
    let code_item = unsafe { runtime_box_string(code) };
    let codes = unsafe { runtime_build_ptr_list_payload(&[code_item]) };
    unsafe { dec_ref(code_item) };
    codes
}

unsafe fn diagnostic_primary_span() -> *mut c_void {
    let start = unsafe { input_position(0, 1, 1) };
    let end = unsafe { input_position(0, 1, 1) };
    unsafe { owned_record(vec![start, end]) }
}

unsafe fn decode_diagnostic_severity(
    value: *mut c_void,
) -> crate::prelude::ensure::DiagnosticSeverity {
    if unsafe { reml_is_ctor_tag(value, 1) } {
        crate::prelude::ensure::DiagnosticSeverity::Warning
    } else if unsafe { reml_is_ctor_tag(value, 2) } {
        crate::prelude::ensure::DiagnosticSeverity::Info
    } else if unsafe { reml_is_ctor_tag(value, 3) } {
        crate::prelude::ensure::DiagnosticSeverity::Hint
    } else {
        crate::prelude::ensure::DiagnosticSeverity::Error
    }
}

unsafe fn decode_diagnostic_domain(value: *mut c_void) -> &'static str {
    let domains = [
        "parser", "effect", "runtime", "time", "text", "template", "io", "path", "net", "config",
        "data", "type", "target", "bridge",
    ];
    domains
        .iter()
        .enumerate()
        .find_map(|(tag, domain)| unsafe { reml_is_ctor_tag(value, tag as i32) }.then_some(*domain))
        .unwrap_or("runtime")
}

#[cfg(test)]
mod diagnostic_payload_boundary_tests {
    use super::*;
    use crate::diagnostics as diagnostic_api;
    use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
    use crate::{config_i64_from_value, runtime_owned_record};
    use diagnostic_api::{
        reml_std_errors_diagnostic_attach_audit_v1, reml_std_errors_diagnostic_builder_v1,
        reml_std_errors_diagnostic_finish_v1, RuntimeAbiString,
    };
    use serde_json::json;

    #[test]
    fn attached_audit_survives_builder_finish_and_public_decode() {
        let items: Vec<_> = (0..7).map(|index| json!({"index": index})).collect();
        let change_sets = [
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({"items":items, "custom":{"enabled":true,"count":u64::MAX}})),
        ];
        for change_set in change_sets {
            let metadata = Map::from_iter([("user.detail".into(), json!([null, true, "記録"]))]);
            let expected =
                AuditEnvelope::from_parts(metadata, None, change_set, Some("audit".into()));
            let audit = unsafe { box_audit_envelope(&expected) };
            let message = "audit round trip";
            let builder = reml_std_errors_diagnostic_builder_v1(RuntimeAbiString {
                data: message.as_ptr().cast(),
                length: message.len() as i64,
            });
            let updated = reml_std_errors_diagnostic_attach_audit_v1(builder, audit);
            unsafe { dec_ref(audit) };
            assert_eq!(updated, builder);
            let diagnostic = reml_std_errors_diagnostic_finish_v1(updated);
            let fields = unsafe { p50_errors_record_fields(diagnostic, 23) }.unwrap();
            let stored = unsafe { runtime_decode_audit_envelope(fields[21]) }.unwrap();
            let emitted = unsafe { runtime_guard_diagnostic_from_public(diagnostic) }.unwrap();
            unsafe { dec_ref(diagnostic) };

            let snapshot = expected.to_value().unwrap();
            assert_eq!(stored.to_value().unwrap(), snapshot);
            assert_eq!(emitted.extensions.get("audit.envelope"), Some(&snapshot));
            assert_eq!(
                emitted.audit_metadata.get("user.detail"),
                expected.metadata.get("user.detail")
            );
            assert!(!emitted.audit_metadata.contains_key("audit.id"));
        }
    }

    #[test]
    fn diagnostic_payload_preserves_severity_domain_aliases_fixed_positions_and_borrows() {
        for severity in [
            DiagnosticSeverity::Error,
            DiagnosticSeverity::Warning,
            DiagnosticSeverity::Info,
            DiagnosticSeverity::Hint,
        ] {
            for (domain, decoded_domain) in [
                ("effects", "effect"),
                ("network", "net"),
                ("ffi", "bridge"),
                ("future", "runtime"),
            ] {
                let diagnostic = GuardDiagnostic {
                    code: "config.test.invalid",
                    domain,
                    severity,
                    message: "拒否理由".into(),
                    notes: Vec::new(),
                    extensions: serde_json::Map::new(),
                    audit_metadata: serde_json::Map::new(),
                };
                let value = unsafe { crate::runtime_build_guard_diagnostic_payload(&diagnostic) };
                let fields = unsafe { p50_errors_record_fields(value, 23) }.unwrap();
                let primary = unsafe { p50_errors_record_fields(fields[9], 2) }.unwrap();
                for position in primary {
                    let coordinates = unsafe { p50_errors_record_fields(position, 3) }.unwrap();
                    assert_eq!(unsafe { config_i64_from_value(coordinates[0]) }.unwrap(), 0);
                    assert_eq!(unsafe { config_i64_from_value(coordinates[1]) }.unwrap(), 1);
                    assert_eq!(unsafe { config_i64_from_value(coordinates[2]) }.unwrap(), 1);
                }
                let decoded =
                    unsafe { crate::runtime_guard_diagnostic_from_public(value) }.unwrap();
                unsafe { dec_ref(value) };
                assert_eq!(decoded.code, diagnostic.code);
                assert_eq!(decoded.message, diagnostic.message);
                assert_eq!(decoded.domain, decoded_domain);
                assert_eq!(decoded.severity, diagnostic.severity);
            }
        }
        assert!(
            unsafe { crate::runtime_guard_diagnostic_from_public(std::ptr::null_mut()) }.is_none()
        );
        let value = unsafe { runtime_owned_record(vec![std::ptr::null_mut(); 3]) };
        assert!(unsafe { crate::runtime_guard_diagnostic_from_public(value) }.is_none());
        unsafe { dec_ref(value) };
    }
}
