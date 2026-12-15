//! RuntimeAbi compatibility shim and diagnostics facade bridge.
//!
//! Connects `std.errors.diagnostic` builder, hint, and audit attachment operations
//! to `std.system.diagnostics` emission for compatibility.
//! `errors_api.rs` defines construction, and `system_api.rs` defines transport and registration.
//! This file provides the RuntimeAbi-compatible C ABI and round-trip bridge.

use crate::abi::{
    catch_abi_unwind, into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_mut,
    with_abi_handle_ref, AbiHandleKind, AbiResult, AbiStrInput,
};
use crate::audit::AuditEnvelope;
use crate::diagnostic_payload_abi::runtime_decode_audit_envelope;
use crate::prelude::ensure::{DiagnosticNote, DiagnosticSeverity as Severity, GuardDiagnostic};
pub use crate::RuntimeAbiString;
use crate::{dec_ref, reml_box_i64, reml_is_ctor_tag, reml_record_from, reml_unbox_i64};
use once_cell::sync::Lazy;
use serde_json::{json, Map, Value};
use std::ffi::{c_char, c_void, CString};
use std::sync::Mutex;

#[derive(Debug, Clone)]
struct RuntimeAbiDiagnosticBuilderState {
    message: String,
    code: Option<String>,
    domain: &'static str,
    severity: Severity,
    span: Option<[(i64, i64, i64); 2]>,
    hints: Vec<String>,
    audit: AuditEnvelope,
}

/// Temporary registry of RuntimeAbi compatibility diagnostics.
///
/// Internal state that connects the RuntimeAbi compatibility path to the Rust runtime.
/// The canonical `std.errors.diagnostic` and `std.system.diagnostics` providers are separate.
static GATE5_DIAGNOSTICS: Lazy<Mutex<Vec<GuardDiagnostic>>> = Lazy::new(|| Mutex::new(Vec::new()));

fn runtime_abi_string_to_string(value: RuntimeAbiString) -> String {
    let input = AbiStrInput::new(value.data.cast(), value.length);
    match unsafe { input.decode_utf8_lossy() } {
        Ok(text) => text.into_owned(),
        Err(error) => {
            let _stable_code = error.code().as_str();
            String::new()
        }
    }
}

fn leak_static_label(value: Option<String>, fallback: &'static str) -> &'static str {
    match value {
        Some(text) if !text.trim().is_empty() => Box::leak(text.into_boxed_str()),
        _ => fallback,
    }
}

fn runtime_abi_default_audit() -> AuditEnvelope {
    let mut audit = AuditEnvelope::new();
    audit.insert_metadata("gate", Value::String("runtime_abi".into()));
    audit.insert_metadata("source", Value::String("std.errors.diagnostic".into()));
    audit
}

fn legacy_fixture_audit() -> AuditEnvelope {
    let mut audit = runtime_abi_default_audit();
    audit.audit_id = Some("diag-audit-1".into());
    audit.insert_metadata("audit.id", Value::String("diag-audit-1".into()));
    audit.insert_metadata(
        "audit.source",
        Value::String("diagnostic.attach_audit".into()),
    );
    audit.capability = Some("audit".into());
    audit.change_set = Some(json!({
        "kind": "config.patch",
        "target": "diagnostics.attach_audit",
        "summary": {"total": 1, "updated": 1},
        "items": [
            {"kind":"collections.diff.updated", "key":"diagnostics.attach_audit",
             "previous":"runtime_bridge", "current":"runtime_abi"},
            {"kind":"collections.diff.added", "key":"diagnostics.attach_audit.summary.updated",
             "previous":"0", "current":"1"},
            {"kind":"collections.diff.added", "key":"diagnostics.attach_audit.summary.total",
             "previous":"0", "current":"1"},
            {"kind":"collections.diff.added", "key":"diagnostics.attach_audit.audit_id",
             "previous":"none", "current":"diag-audit-1"},
            {"kind":"collections.diff.added", "key":"diagnostics.attach_audit.audit.source",
             "previous":"none", "current":"diagnostic.attach_audit"}
        ],
    }));
    audit
}

fn runtime_abi_flatten_audit_envelope(envelope: &AuditEnvelope) -> Map<String, Value> {
    let mut audit_metadata = envelope.metadata.clone();
    if let Some(audit_id) = envelope.audit_id.clone() {
        audit_metadata.insert("audit.id".into(), Value::String(audit_id.clone()));
        audit_metadata.insert("audit.id.uuid".into(), Value::String(audit_id));
    }
    if let Some(capability) = envelope.capability.clone() {
        audit_metadata.insert("capability".into(), Value::String(capability));
    }
    if let Some(Value::Object(change_set)) = envelope.change_set.as_ref() {
        if let Some(kind) = change_set.get("kind").cloned() {
            audit_metadata.insert("change_set.kind".into(), kind);
        }
        if let Some(target) = change_set.get("target").cloned() {
            audit_metadata.insert("change_set.target".into(), target);
        }
        if let Some(Value::Object(summary)) = change_set.get("summary") {
            if let Some(total) = summary.get("total").cloned() {
                audit_metadata.insert("change_set.summary.total".into(), total);
            }
            if let Some(updated) = summary.get("updated").cloned() {
                audit_metadata.insert("change_set.summary.updated".into(), updated);
            }
        }
        if let Some(Value::Array(items)) = change_set.get("items") {
            for (index, item) in items.iter().take(5).enumerate() {
                if let Value::Object(item) = item {
                    for field in ["kind", "key", "previous", "current"] {
                        if let Some(value) = item.get(field).cloned() {
                            audit_metadata
                                .insert(format!("change_set.items.{index}.{field}"), value);
                        }
                    }
                }
            }
        }
    }
    audit_metadata
}

fn runtime_abi_reconstruct_audit_envelope(diagnostic: &GuardDiagnostic) -> Option<AuditEnvelope> {
    diagnostic
        .extensions
        .get("audit.envelope")
        .cloned()
        .and_then(|value| AuditEnvelope::from_value(value).ok())
}

fn build_runtime_abi_guard_diagnostic(state: &RuntimeAbiDiagnosticBuilderState) -> GuardDiagnostic {
    let envelope = &state.audit;
    let audit_metadata = runtime_abi_flatten_audit_envelope(envelope);
    let mut extensions = Map::new();
    if let Ok(value) = envelope.to_value() {
        extensions.insert("audit.envelope".into(), value);
    }
    GuardDiagnostic {
        code: leak_static_label(state.code.clone(), "std.errors.diagnostic.runtime_abi"),
        domain: state.domain,
        severity: state.severity,
        message: state.message.clone(),
        notes: state
            .hints
            .iter()
            .filter(|hint| !hint.trim().is_empty())
            .cloned()
            .map(DiagnosticNote::plain)
            .collect(),
        extensions,
        audit_metadata,
    }
}

unsafe extern "C" {
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    // Preserve the target C char signedness for the native const char* ABI.
    fn reml_field_access(target: *mut c_void, field: *const c_char) -> *mut c_void;
}

const REML_TAG_RECORD: u32 = 6;
const REML_TAG_INT: u32 = 1;

unsafe fn runtime_abi_field_ptr(record: *mut c_void, index: usize) -> *mut c_void {
    if record.is_null() {
        return std::ptr::null_mut();
    }
    let index = CString::new(index.to_string()).unwrap_or_else(|_| CString::new("0").unwrap());
    unsafe { reml_field_access(record, index.as_ptr()) }
}

unsafe fn runtime_abi_position(value: *mut c_void) -> Option<(i64, i64, i64)> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let fields = [
        unsafe { runtime_abi_field_ptr(value, 0) },
        unsafe { runtime_abi_field_ptr(value, 1) },
        unsafe { runtime_abi_field_ptr(value, 2) },
    ];
    if fields
        .iter()
        .any(|field| field.is_null() || unsafe { reml_get_type_tag(*field) } != REML_TAG_INT)
    {
        return None;
    }
    Some(unsafe {
        (
            reml_unbox_i64(fields[0]),
            reml_unbox_i64(fields[1]),
            reml_unbox_i64(fields[2]),
        )
    })
}

unsafe fn runtime_abi_span(value: *mut c_void) -> Option<[(i64, i64, i64); 2]> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    Some([
        unsafe { runtime_abi_position(runtime_abi_field_ptr(value, 0))? },
        unsafe { runtime_abi_position(runtime_abi_field_ptr(value, 1))? },
    ])
}

unsafe fn runtime_abi_owned_record(mut fields: Vec<*mut c_void>) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        if !field.is_null() {
            unsafe { dec_ref(field) };
        }
    }
    record
}

unsafe fn runtime_abi_span_value(span: [(i64, i64, i64); 2]) -> *mut c_void {
    let mut positions = Vec::with_capacity(2);
    for (byte, line, column) in span {
        positions.push(unsafe {
            runtime_abi_owned_record(vec![
                reml_box_i64(byte),
                reml_box_i64(line),
                reml_box_i64(column),
            ])
        });
    }
    unsafe { runtime_abi_owned_record(positions) }
}

pub fn take_runtime_abi_diagnostics() -> Vec<GuardDiagnostic> {
    let mut diagnostics = GATE5_DIAGNOSTICS.lock().unwrap();
    diagnostics.drain(..).collect()
}

/// Sends a structured warning from an internal runtime operation through the diagnostic transport.
pub fn emit_runtime_warning(
    code: &'static str,
    message: impl Into<String>,
    extensions: Map<String, Value>,
) {
    GATE5_DIAGNOSTICS.lock().unwrap().push(GuardDiagnostic {
        code,
        domain: "runtime",
        severity: Severity::Warning,
        message: message.into(),
        notes: Vec::new(),
        extensions,
        audit_metadata: Map::new(),
    });
}

/// Minimal shim for directly linking the canonical import in the Gate 5 fixed pipeline.
#[export_name = "reml_std_errors_diagnostic_builder"]
pub extern "C" fn reml_runtime_diag_builder(message: RuntimeAbiString) -> *mut c_void {
    let builder = RuntimeAbiDiagnosticBuilderState {
        message: runtime_abi_string_to_string(message),
        code: None,
        domain: "runtime",
        severity: Severity::Error,
        span: None,
        hints: Vec::new(),
        audit: runtime_abi_default_audit(),
    };
    Box::into_raw(Box::new(builder)) as *mut c_void
}

/// Canonical versioned ABI for `std.errors.diagnostic.builder`.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_builder_v1(message: RuntimeAbiString) -> *mut c_void {
    reml_runtime_diag_builder(message)
}

#[export_name = "reml_std_errors_diagnostic_with_code"]
pub extern "C" fn reml_runtime_diag_with_code(
    builder: *mut c_void,
    code: RuntimeAbiString,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let state = unsafe { &mut *(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    state.code = Some(runtime_abi_string_to_string(code));
    builder
}

/// Canonical versioned ABI that consumes and returns the same unique builder owner.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_with_code_v1(
    builder: *mut c_void,
    code: RuntimeAbiString,
) -> *mut c_void {
    reml_runtime_diag_with_code(builder, code)
}

/// Consumes the builder owner and returns it with the canonical diagnostic domain set.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_with_domain_v1(
    builder: *mut c_void,
    domain: *mut c_void,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let labels = [
        "parser", "effect", "runtime", "time", "text", "template", "io", "path", "net", "config",
        "data", "type", "target", "bridge",
    ];
    let Some(domain) = labels
        .iter()
        .enumerate()
        .find_map(|(tag, label)| unsafe { reml_is_ctor_tag(domain, tag as i32) }.then_some(*label))
    else {
        unsafe {
            drop(Box::from_raw(
                builder as *mut RuntimeAbiDiagnosticBuilderState,
            ))
        };
        return std::ptr::null_mut();
    };
    let state = unsafe { &mut *(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    state.domain = domain;
    builder
}

/// Consumes the builder owner and returns it with the canonical severity set.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_with_severity_v1(
    builder: *mut c_void,
    severity: *mut c_void,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let severity = if unsafe { reml_is_ctor_tag(severity, 0) } {
        Some(Severity::Error)
    } else if unsafe { reml_is_ctor_tag(severity, 1) } {
        Some(Severity::Warning)
    } else if unsafe { reml_is_ctor_tag(severity, 2) } {
        Some(Severity::Info)
    } else if unsafe { reml_is_ctor_tag(severity, 3) } {
        Some(Severity::Hint)
    } else {
        None
    };
    let Some(severity) = severity else {
        unsafe {
            drop(Box::from_raw(
                builder as *mut RuntimeAbiDiagnosticBuilderState,
            ))
        };
        return std::ptr::null_mut();
    };
    let state = unsafe { &mut *(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    state.severity = severity;
    builder
}

/// Copies the borrowed span into the builder's value snapshot and returns the owner.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_with_span_v1(
    builder: *mut c_void,
    span: *mut c_void,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let Some(span) = (unsafe { runtime_abi_span(span) }) else {
        unsafe {
            drop(Box::from_raw(
                builder as *mut RuntimeAbiDiagnosticBuilderState,
            ))
        };
        return std::ptr::null_mut();
    };
    let state = unsafe { &mut *(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    state.span = Some(span);
    builder
}

#[export_name = "reml_std_errors_diagnostic_add_hint"]
pub extern "C" fn reml_runtime_diag_add_hint(
    builder: *mut c_void,
    hint: RuntimeAbiString,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let state = unsafe { &mut *(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    state.hints.push(runtime_abi_string_to_string(hint));
    builder
}

/// Canonical versioned ABI for moving a string-backed `Hint` into the builder.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_add_hint_v1(
    builder: *mut c_void,
    hint: RuntimeAbiString,
) -> *mut c_void {
    reml_runtime_diag_add_hint(builder, hint)
}

#[export_name = "reml_std_errors_diagnostic_attach_audit"]
pub extern "C" fn reml_runtime_diag_attach_audit(
    builder: *mut c_void,
    audit: *mut c_void,
) -> *mut c_void {
    if !audit.is_null() {
        return reml_std_errors_diagnostic_attach_audit_v1(builder, audit);
    }
    if !builder.is_null() {
        let state = unsafe { &mut *builder.cast::<RuntimeAbiDiagnosticBuilderState>() };
        state.audit = legacy_fixture_audit();
    }
    builder
}

/// Canonical versioned ABI that borrows an `AuditEnvelope` and returns the builder owner.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_attach_audit_v1(
    builder: *mut c_void,
    audit: *mut c_void,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let Some(audit) = (unsafe { runtime_decode_audit_envelope(audit) }) else {
        return reml_std_errors_diagnostic_builder_release_v1(builder);
    };
    let state = unsafe { &mut *builder.cast::<RuntimeAbiDiagnosticBuilderState>() };
    state.audit = audit;
    builder
}

#[export_name = "reml_std_errors_diagnostic_attach_audit_parts"]
pub extern "C" fn reml_runtime_diag_attach_audit_parts(
    builder: *mut c_void,
    audit_id: RuntimeAbiString,
    audit_source: RuntimeAbiString,
    capability: RuntimeAbiString,
    change_set_kind: RuntimeAbiString,
    change_set_target: RuntimeAbiString,
    change_set_summary_total: i64,
    change_set_summary_updated: i64,
    change_set_item0_kind: RuntimeAbiString,
    change_set_item0_key: RuntimeAbiString,
    change_set_item0_previous: RuntimeAbiString,
    change_set_item0_current: RuntimeAbiString,
    change_set_item1_kind: RuntimeAbiString,
    change_set_item1_key: RuntimeAbiString,
    change_set_item1_previous: RuntimeAbiString,
    change_set_item1_current: RuntimeAbiString,
    change_set_item2_kind: RuntimeAbiString,
    change_set_item2_key: RuntimeAbiString,
    change_set_item2_previous: RuntimeAbiString,
    change_set_item2_current: RuntimeAbiString,
    change_set_item3_kind: RuntimeAbiString,
    change_set_item3_key: RuntimeAbiString,
    change_set_item3_previous: RuntimeAbiString,
    change_set_item3_current: RuntimeAbiString,
    change_set_item4_kind: RuntimeAbiString,
    change_set_item4_key: RuntimeAbiString,
    change_set_item4_previous: RuntimeAbiString,
    change_set_item4_current: RuntimeAbiString,
) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let state = unsafe { &mut *(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    let nonempty = |value| {
        let text = runtime_abi_string_to_string(value);
        (!text.is_empty()).then_some(text)
    };
    let mut envelope = runtime_abi_default_audit();
    let audit_id = nonempty(audit_id).unwrap_or_else(|| "diag-audit-1".into());
    envelope.insert_metadata("audit.id", Value::String(audit_id.clone()));
    envelope.audit_id = Some(audit_id);
    let audit_source = nonempty(audit_source).unwrap_or_else(|| "diagnostic.attach_audit".into());
    envelope.insert_metadata("audit.source", Value::String(audit_source));
    envelope.capability = nonempty(capability);

    let mut change_set = Map::new();
    if let Some(kind) = nonempty(change_set_kind) {
        change_set.insert("kind".into(), Value::String(kind));
    }
    if let Some(target) = nonempty(change_set_target) {
        change_set.insert("target".into(), Value::String(target));
    }
    change_set.insert(
        "summary".into(),
        json!({"total": change_set_summary_total, "updated": change_set_summary_updated}),
    );
    let items = [
        [
            change_set_item0_kind,
            change_set_item0_key,
            change_set_item0_previous,
            change_set_item0_current,
        ],
        [
            change_set_item1_kind,
            change_set_item1_key,
            change_set_item1_previous,
            change_set_item1_current,
        ],
        [
            change_set_item2_kind,
            change_set_item2_key,
            change_set_item2_previous,
            change_set_item2_current,
        ],
        [
            change_set_item3_kind,
            change_set_item3_key,
            change_set_item3_previous,
            change_set_item3_current,
        ],
        [
            change_set_item4_kind,
            change_set_item4_key,
            change_set_item4_previous,
            change_set_item4_current,
        ],
    ]
    .into_iter()
    .filter_map(|values| {
        let item: Map<String, Value> = ["kind", "key", "previous", "current"]
            .into_iter()
            .zip(values)
            .filter_map(|(key, value)| {
                nonempty(value).map(|text| (key.into(), Value::String(text)))
            })
            .collect();
        (!item.is_empty()).then_some(Value::Object(item))
    })
    .collect::<Vec<_>>();
    if !items.is_empty() {
        change_set.insert("items".into(), Value::Array(items));
    }
    envelope.change_set = Some(Value::Object(change_set));
    state.audit = envelope;
    builder
}

#[export_name = "reml_std_errors_diagnostic_finish"]
pub extern "C" fn reml_runtime_diag_finish(builder: *mut c_void) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let state = unsafe { Box::from_raw(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    let diagnostic = build_runtime_abi_guard_diagnostic(&state);
    GATE5_DIAGNOSTICS.lock().unwrap().push(diagnostic.clone());
    Box::into_raw(Box::new(diagnostic)) as *mut c_void
}

/// Consumes the builder owner exactly once and returns the public 23-field `Diagnostic` record.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_finish_v1(builder: *mut c_void) -> *mut c_void {
    if builder.is_null() {
        return std::ptr::null_mut();
    }
    let state = unsafe { Box::from_raw(builder as *mut RuntimeAbiDiagnosticBuilderState) };
    let diagnostic = build_runtime_abi_guard_diagnostic(&state);
    let record = unsafe { crate::runtime_build_guard_diagnostic_payload(&diagnostic) };
    let Some(span) = state.span else {
        return record;
    };
    let span = unsafe { runtime_abi_span_value(span) };
    let mut fields = (0..23)
        .map(|index| unsafe { runtime_abi_field_ptr(record, index) })
        .collect::<Vec<_>>();
    fields[9] = span;
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(span);
        dec_ref(record);
    }
    result
}

/// Releases a builder that left its scope before `finish`.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_builder_release_v1(
    builder: *mut c_void,
) -> *mut c_void {
    if !builder.is_null() {
        unsafe {
            drop(Box::from_raw(
                builder as *mut RuntimeAbiDiagnosticBuilderState,
            ))
        };
    }
    std::ptr::null_mut()
}

/// Returns a lowercase canonical UUID in an owned string carrier.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_new_uuid_v1() -> RuntimeAbiString {
    let uuid = uuid::Uuid::new_v4().to_string();
    let value = unsafe { crate::runtime_string_to_abi(&uuid) };
    RuntimeAbiString {
        data: value.data.cast(),
        length: value.length,
    }
}

/// Borrows a finished public `Diagnostic` and sends it to the runtime diagnostics sink.
#[no_mangle]
pub extern "C" fn reml_std_errors_diagnostic_emit_v1(diagnostic: *mut c_void) -> *mut c_void {
    let Some(mut guard) = (unsafe { crate::runtime_guard_diagnostic_from_public(diagnostic) })
    else {
        return std::ptr::null_mut();
    };
    if unsafe { runtime_abi_field_ptr(diagnostic, 7) }.is_null() {
        guard.code = "std.errors.diagnostic.emit";
    }
    emit_guard_diagnostic(&guard)
}

/// Diagnostic builder pilot with strict inputs and versioned owned handles.
#[no_mangle]
pub extern "C" fn reml_runtime_diagnostics_builder_checked_v1(
    message: RuntimeAbiString,
) -> AbiResult {
    AbiResult::caught(catch_abi_unwind(|| {
        let input = AbiStrInput::new(message.data.cast(), message.length);
        let message = unsafe { input.decode_utf8()? }.to_owned();
        let legacy = reml_runtime_diag_builder(RuntimeAbiString {
            data: message.as_ptr().cast(),
            length: message.len() as i64,
        });
        let state = unsafe { *Box::from_raw(legacy.cast::<RuntimeAbiDiagnosticBuilderState>()) };
        Ok(into_abi_handle(AbiHandleKind::DiagnosticBuilder, state))
    }))
}

/// Checked pilot that borrows a builder and updates its code.
#[no_mangle]
pub extern "C" fn reml_runtime_diagnostics_with_code_checked_v1(
    builder: *mut c_void,
    code: RuntimeAbiString,
) -> AbiResult {
    AbiResult::caught(catch_abi_unwind(|| {
        let input = AbiStrInput::new(code.data.cast(), code.length);
        let code = unsafe { input.decode_utf8()? }.to_owned();
        unsafe {
            with_abi_handle_mut::<RuntimeAbiDiagnosticBuilderState, _>(
                builder,
                AbiHandleKind::DiagnosticBuilder,
                |state| state.code = Some(code),
            )?;
        }
        Ok(builder)
    }))
}

/// Checked pilot that consumes the builder owner and returns a diagnostic owner.
#[no_mangle]
pub extern "C" fn reml_runtime_diagnostics_finish_checked_v1(builder: *mut c_void) -> AbiResult {
    AbiResult::caught(catch_abi_unwind(|| {
        let state = unsafe {
            take_abi_handle::<RuntimeAbiDiagnosticBuilderState>(
                builder,
                AbiHandleKind::DiagnosticBuilder,
            )?
        };
        let diagnostic = build_runtime_abi_guard_diagnostic(&state);
        GATE5_DIAGNOSTICS.lock().unwrap().push(diagnostic.clone());
        Ok(into_abi_handle(AbiHandleKind::Diagnostic, diagnostic))
    }))
}

/// Checked pilot that explicitly releases a builder before it is finished.
#[no_mangle]
pub extern "C" fn reml_runtime_diagnostics_builder_release_v1(builder: *mut c_void) -> AbiResult {
    AbiResult::caught(catch_abi_unwind(|| {
        unsafe {
            release_abi_handle::<RuntimeAbiDiagnosticBuilderState>(
                builder,
                AbiHandleKind::DiagnosticBuilder,
            )?;
        }
        Ok(std::ptr::null_mut())
    }))
}

/// Checked pilot that borrows the diagnostic and passes it to the legacy emit bridge.
#[no_mangle]
pub extern "C" fn reml_runtime_diagnostics_emit_checked_v1(diagnostic: *mut c_void) -> AbiResult {
    AbiResult::caught(catch_abi_unwind(|| unsafe {
        with_abi_handle_ref::<GuardDiagnostic, _>(
            diagnostic,
            AbiHandleKind::Diagnostic,
            |value| {
                emit_guard_diagnostic(value);
            },
        )?;
        Ok(diagnostic)
    }))
}

/// Checked pilot that explicitly releases the diagnostic owner.
#[no_mangle]
pub extern "C" fn reml_runtime_diagnostics_release_v1(diagnostic: *mut c_void) -> AbiResult {
    AbiResult::caught(catch_abi_unwind(|| {
        unsafe {
            release_abi_handle::<GuardDiagnostic>(diagnostic, AbiHandleKind::Diagnostic)?;
        }
        Ok(std::ptr::null_mut())
    }))
}

#[export_name = "reml_std_system_diagnostics_emit"]
pub extern "C" fn reml_runtime_diag_emit(diagnostic: *mut c_void) -> *mut c_void {
    let Some(diagnostic) = (unsafe { crate::runtime_guard_diagnostic_from_public(diagnostic) })
    else {
        return std::ptr::null_mut();
    };
    emit_guard_diagnostic(&diagnostic)
}

pub(crate) fn emit_guard_diagnostic(diagnostic: &GuardDiagnostic) -> *mut c_void {
    let audit_metadata = runtime_abi_reconstruct_audit_envelope(diagnostic)
        .map(|envelope| runtime_abi_flatten_audit_envelope(&envelope))
        .unwrap_or_else(|| diagnostic.audit_metadata.clone());
    let audit_id = audit_metadata
        .get("audit.id.uuid")
        .and_then(Value::as_str)
        .unwrap_or("");
    let correlation_audit_id = audit_metadata
        .get("audit.id")
        .and_then(Value::as_str)
        .unwrap_or("");
    let audit_source = audit_metadata
        .get("audit.source")
        .and_then(Value::as_str)
        .unwrap_or("");
    let capability = audit_metadata
        .get("capability")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_kind = audit_metadata
        .get("change_set.kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_target = audit_metadata
        .get("change_set.target")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_summary_total = audit_metadata
        .get("change_set.summary.total")
        .and_then(Value::as_i64);
    let change_set_summary_updated = audit_metadata
        .get("change_set.summary.updated")
        .and_then(Value::as_i64);
    let change_set_item0_kind = audit_metadata
        .get("change_set.items.0.kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item0_key = audit_metadata
        .get("change_set.items.0.key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item0_previous = audit_metadata
        .get("change_set.items.0.previous")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item0_current = audit_metadata
        .get("change_set.items.0.current")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item1_kind = audit_metadata
        .get("change_set.items.1.kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item1_key = audit_metadata
        .get("change_set.items.1.key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item1_previous = audit_metadata
        .get("change_set.items.1.previous")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item1_current = audit_metadata
        .get("change_set.items.1.current")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item2_kind = audit_metadata
        .get("change_set.items.2.kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item2_key = audit_metadata
        .get("change_set.items.2.key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item2_previous = audit_metadata
        .get("change_set.items.2.previous")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item2_current = audit_metadata
        .get("change_set.items.2.current")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item3_kind = audit_metadata
        .get("change_set.items.3.kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item3_key = audit_metadata
        .get("change_set.items.3.key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item3_previous = audit_metadata
        .get("change_set.items.3.previous")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item3_current = audit_metadata
        .get("change_set.items.3.current")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item4_kind = audit_metadata
        .get("change_set.items.4.kind")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item4_key = audit_metadata
        .get("change_set.items.4.key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item4_previous = audit_metadata
        .get("change_set.items.4.previous")
        .and_then(Value::as_str)
        .unwrap_or("");
    let change_set_item4_current = audit_metadata
        .get("change_set.items.4.current")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut parts = vec![format!("diagnostic.emit message={}", diagnostic.message)];
    if !audit_id.is_empty() {
        parts.push(format!("audit_id={audit_id}"));
    }
    if !correlation_audit_id.is_empty() {
        parts.push(format!("audit.id={correlation_audit_id}"));
    }
    if !audit_id.is_empty() && correlation_audit_id.is_empty() {
        parts.push(format!("audit.id={audit_id}"));
    }
    if !audit_source.is_empty() {
        parts.push(format!("audit.source={audit_source}"));
    }
    if !capability.is_empty() {
        parts.push(format!("capability={capability}"));
    }
    if !change_set_kind.is_empty() {
        parts.push(format!("change_set.kind={change_set_kind}"));
    }
    if !change_set_target.is_empty() {
        parts.push(format!("change_set.target={change_set_target}"));
    }
    if let Some(change_set_summary_total) = change_set_summary_total {
        parts.push(format!(
            "change_set.summary.total={change_set_summary_total}"
        ));
    }
    if let Some(change_set_summary_updated) = change_set_summary_updated {
        parts.push(format!(
            "change_set.summary.updated={change_set_summary_updated}"
        ));
    }
    if !change_set_item0_kind.is_empty() {
        parts.push(format!("change_set.items.0.kind={change_set_item0_kind}"));
    }
    if !change_set_item0_key.is_empty() {
        parts.push(format!("change_set.items.0.key={change_set_item0_key}"));
    }
    if !change_set_item0_previous.is_empty() {
        parts.push(format!(
            "change_set.items.0.previous={change_set_item0_previous}"
        ));
    }
    if !change_set_item0_current.is_empty() {
        parts.push(format!(
            "change_set.items.0.current={change_set_item0_current}"
        ));
    }
    if !change_set_item1_kind.is_empty() {
        parts.push(format!("change_set.items.1.kind={change_set_item1_kind}"));
    }
    if !change_set_item1_key.is_empty() {
        parts.push(format!("change_set.items.1.key={change_set_item1_key}"));
    }
    if !change_set_item1_previous.is_empty() {
        parts.push(format!(
            "change_set.items.1.previous={change_set_item1_previous}"
        ));
    }
    if !change_set_item1_current.is_empty() {
        parts.push(format!(
            "change_set.items.1.current={change_set_item1_current}"
        ));
    }
    if !change_set_item2_kind.is_empty() {
        parts.push(format!("change_set.items.2.kind={change_set_item2_kind}"));
    }
    if !change_set_item2_key.is_empty() {
        parts.push(format!("change_set.items.2.key={change_set_item2_key}"));
    }
    if !change_set_item2_previous.is_empty() {
        parts.push(format!(
            "change_set.items.2.previous={change_set_item2_previous}"
        ));
    }
    if !change_set_item2_current.is_empty() {
        parts.push(format!(
            "change_set.items.2.current={change_set_item2_current}"
        ));
    }
    if !change_set_item3_kind.is_empty() {
        parts.push(format!("change_set.items.3.kind={change_set_item3_kind}"));
    }
    if !change_set_item3_key.is_empty() {
        parts.push(format!("change_set.items.3.key={change_set_item3_key}"));
    }
    if !change_set_item3_previous.is_empty() {
        parts.push(format!(
            "change_set.items.3.previous={change_set_item3_previous}"
        ));
    }
    if !change_set_item3_current.is_empty() {
        parts.push(format!(
            "change_set.items.3.current={change_set_item3_current}"
        ));
    }
    if !change_set_item4_kind.is_empty() {
        parts.push(format!("change_set.items.4.kind={change_set_item4_kind}"));
    }
    if !change_set_item4_key.is_empty() {
        parts.push(format!("change_set.items.4.key={change_set_item4_key}"));
    }
    if !change_set_item4_previous.is_empty() {
        parts.push(format!(
            "change_set.items.4.previous={change_set_item4_previous}"
        ));
    }
    if !change_set_item4_current.is_empty() {
        parts.push(format!(
            "change_set.items.4.current={change_set_item4_current}"
        ));
    }
    println!("{}", parts.join(" "));
    #[cfg(feature = "metrics")]
    GATE5_DIAGNOSTICS.lock().unwrap().push(diagnostic.clone());
    #[cfg(not(feature = "metrics"))]
    crate::record_observed_diagnostic(diagnostic);
    std::ptr::null_mut()
}

#[cfg(all(test, feature = "metrics"))]
mod tests {
    use super::*;

    fn checked_error_code(result: AbiResult) -> String {
        let bytes = unsafe {
            std::slice::from_raw_parts(
                result.error_code.data,
                result.error_code.length.max(0) as usize,
            )
        };
        String::from_utf8(bytes.to_vec()).expect("stable ABI code must be UTF-8")
    }

    #[test]
    fn canonical_versioned_builder_and_uuid_abis_preserve_contract() {
        let message = "canonical diagnostic";
        let builder = reml_std_errors_diagnostic_builder_v1(RuntimeAbiString {
            data: message.as_ptr().cast(),
            length: message.len() as i64,
        });
        assert!(!builder.is_null());
        let code = "errors.canonical";
        let updated = reml_std_errors_diagnostic_with_code_v1(
            builder,
            RuntimeAbiString {
                data: code.as_ptr().cast(),
                length: code.len() as i64,
            },
        );
        assert_eq!(updated, builder, "setterは同じ一意ownerを返す");
        let state = unsafe { &*(updated as *const RuntimeAbiDiagnosticBuilderState) };
        assert_eq!(state.message, message);
        assert_eq!(state.code.as_deref(), Some(code));
        assert!(reml_std_errors_diagnostic_builder_release_v1(updated).is_null());

        let uuid = reml_std_errors_diagnostic_new_uuid_v1();
        let text = runtime_abi_string_to_string(uuid);
        assert_eq!(text, text.to_ascii_lowercase());
        assert_eq!(uuid::Uuid::parse_str(&text).unwrap().to_string(), text);
        unsafe {
            crate::reml_string_release(crate::parse::ffi::reml_string_t {
                data: uuid.data.cast(),
                length: uuid.length,
            })
        };
    }

    #[test]
    fn canonical_finish_returns_public_record_and_emit_borrows_it() {
        let message = "public diagnostic record";
        let builder = reml_std_errors_diagnostic_builder_v1(RuntimeAbiString {
            data: message.as_ptr().cast(),
            length: message.len() as i64,
        });
        let diagnostic = reml_std_errors_diagnostic_finish_v1(builder);
        assert!(!diagnostic.is_null());
        assert_eq!(unsafe { reml_get_type_tag(diagnostic) }, REML_TAG_RECORD);
        assert_eq!(
            unsafe { crate::config_string_from_value(runtime_abi_field_ptr(diagnostic, 2)) }
                .unwrap()
                .as_deref(),
            Some(message)
        );
        assert!(reml_std_errors_diagnostic_emit_v1(diagnostic).is_null());
        unsafe { crate::dec_ref(diagnostic) };
    }

    #[test]
    fn canonical_builder_setters_preserve_domain_severity_and_span() {
        let message = "classified diagnostic";
        let builder = reml_std_errors_diagnostic_builder_v1(RuntimeAbiString {
            data: message.as_ptr().cast(),
            length: message.len() as i64,
        });
        let domain = unsafe { crate::reml_adt_new(4, std::ptr::null_mut()) };
        let severity = unsafe { crate::reml_adt_new(1, std::ptr::null_mut()) };
        let start = unsafe {
            runtime_abi_owned_record(vec![
                crate::reml_box_i64(7),
                crate::reml_box_i64(2),
                crate::reml_box_i64(3),
            ])
        };
        let end = unsafe {
            runtime_abi_owned_record(vec![
                crate::reml_box_i64(11),
                crate::reml_box_i64(2),
                crate::reml_box_i64(7),
            ])
        };
        let span = unsafe { runtime_abi_owned_record(vec![start, end]) };
        let builder = reml_std_errors_diagnostic_with_domain_v1(builder, domain);
        let builder = reml_std_errors_diagnostic_with_severity_v1(builder, severity);
        let builder = reml_std_errors_diagnostic_with_span_v1(builder, span);
        let diagnostic = reml_std_errors_diagnostic_finish_v1(builder);
        assert!(unsafe { crate::reml_is_ctor_tag(runtime_abi_field_ptr(diagnostic, 3), 1) });
        assert!(unsafe { crate::reml_is_ctor_tag(runtime_abi_field_ptr(diagnostic, 5), 4) });
        let primary = unsafe { runtime_abi_field_ptr(diagnostic, 9) };
        let restored_start = unsafe { runtime_abi_field_ptr(primary, 0) };
        assert_eq!(
            unsafe { crate::reml_unbox_i64(runtime_abi_field_ptr(restored_start, 0)) },
            7
        );
        unsafe {
            crate::dec_ref(domain);
            crate::dec_ref(severity);
            crate::dec_ref(span);
            crate::dec_ref(diagnostic);
        }
    }

    #[test]
    fn checked_diagnostic_handle_validates_type_version_and_release() {
        let message = "checked diagnostic";
        let builder = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
            data: message.as_ptr().cast(),
            length: message.len() as i64,
        });
        assert_eq!(builder.status, 0);
        let builder = builder.value;

        unsafe {
            crate::abi::overwrite_abi_handle_kind::<RuntimeAbiDiagnosticBuilderState>(
                builder,
                AbiHandleKind::Diagnostic,
            );
        }
        let wrong_type = reml_runtime_diagnostics_with_code_checked_v1(
            builder,
            RuntimeAbiString {
                data: std::ptr::null(),
                length: 0,
            },
        );
        assert_eq!(
            checked_error_code(wrong_type),
            "runtime.abi.handle_type_mismatch"
        );
        unsafe {
            crate::abi::overwrite_abi_handle_kind::<RuntimeAbiDiagnosticBuilderState>(
                builder,
                AbiHandleKind::DiagnosticBuilder,
            );
            crate::abi::overwrite_abi_handle_version::<RuntimeAbiDiagnosticBuilderState>(
                builder, 99,
            );
        }
        let wrong_version = reml_runtime_diagnostics_with_code_checked_v1(
            builder,
            RuntimeAbiString {
                data: std::ptr::null(),
                length: 0,
            },
        );
        assert_eq!(
            checked_error_code(wrong_version),
            "runtime.abi.handle_version_mismatch"
        );
        unsafe {
            crate::abi::overwrite_abi_handle_version::<RuntimeAbiDiagnosticBuilderState>(
                builder, 1,
            );
        }

        let code = "checked.code";
        let updated = reml_runtime_diagnostics_with_code_checked_v1(
            builder,
            RuntimeAbiString {
                data: code.as_ptr().cast(),
                length: code.len() as i64,
            },
        );
        assert_eq!(updated.status, 0);
        let diagnostic = reml_runtime_diagnostics_finish_checked_v1(builder);
        assert_eq!(diagnostic.status, 0);
        let diagnostic = diagnostic.value;
        let code = unsafe {
            with_abi_handle_ref::<GuardDiagnostic, _>(
                diagnostic,
                AbiHandleKind::Diagnostic,
                |value| value.code,
            )
        }
        .expect("diagnostic handle");
        assert_eq!(code, "checked.code");
        assert_eq!(
            reml_runtime_diagnostics_emit_checked_v1(diagnostic).status,
            0
        );
        assert_eq!(reml_runtime_diagnostics_release_v1(diagnostic).status, 0);

        let spare = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        });
        assert_eq!(spare.status, 0);
        assert_eq!(
            reml_runtime_diagnostics_builder_release_v1(spare.value).status,
            0
        );
    }

    #[test]
    fn checked_builder_rejects_double_finish_use_after_finish_and_double_release() {
        let builder = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        });
        assert_eq!(builder.status, 0);
        let builder = builder.value;

        let diagnostic = reml_runtime_diagnostics_finish_checked_v1(builder);
        assert_eq!(diagnostic.status, 0);

        let double_finish = reml_runtime_diagnostics_finish_checked_v1(builder);
        assert_eq!(
            checked_error_code(double_finish),
            "runtime.abi.handle_released"
        );
        let use_after_finish = reml_runtime_diagnostics_with_code_checked_v1(
            builder,
            RuntimeAbiString {
                data: std::ptr::null(),
                length: 0,
            },
        );
        assert_eq!(
            checked_error_code(use_after_finish),
            "runtime.abi.handle_released"
        );
        assert_eq!(
            reml_runtime_diagnostics_release_v1(diagnostic.value).status,
            0
        );

        let unfinished = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        });
        assert_eq!(unfinished.status, 0);
        assert_eq!(
            reml_runtime_diagnostics_builder_release_v1(unfinished.value).status,
            0
        );
        let double_release = reml_runtime_diagnostics_builder_release_v1(unfinished.value);
        assert_eq!(
            checked_error_code(double_release),
            "runtime.abi.handle_released"
        );
    }

    #[test]
    fn checked_builder_tokens_are_not_reused_after_release() {
        let first = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        });
        assert_eq!(first.status, 0);
        let stale = first.value;
        assert_eq!(reml_runtime_diagnostics_builder_release_v1(stale).status, 0);

        let replacement = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        });
        assert_eq!(replacement.status, 0);
        assert_ne!(
            stale, replacement.value,
            "opaque handle token must not be reused"
        );
        let stale_use = reml_runtime_diagnostics_finish_checked_v1(stale);
        assert_eq!(checked_error_code(stale_use), "runtime.abi.handle_released");
        assert_eq!(
            reml_runtime_diagnostics_builder_release_v1(replacement.value).status,
            0
        );
    }
    use crate::diagnostics::{
        clear_catalogs, diagnostic, emit, from_parse_error, from_parse_errors, register_catalog,
        AuditError, AuditErrorKind, Diagnostic, DiagnosticCatalog, DiagnosticDomain,
        DiagnosticTemplate,
    };
    use crate::diagnostics::{emit_metric, metric_point, MetricAuditRecord};
    use crate::parse::{InputPosition, ParseError};
    use crate::prelude::ensure::{EnsureErrorBuilder, IntoDiagnostic, PreludeGuardKind};
    use serde_json::Value;

    #[test]
    fn diagnostic_builder_builds_guard_diagnostic() {
        let diagnostic = diagnostic("builder sample")
            .with_code("diagnostics.sample")
            .with_domain(DiagnosticDomain::Parser)
            .with_severity(Severity::Warning)
            .add_note("note")
            .finish();
        assert_eq!(diagnostic.code.as_deref(), Some("diagnostics.sample"));
        assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Parser));
        assert_eq!(diagnostic.severity, Severity::Warning);
        assert_eq!(diagnostic.notes.len(), 1);
    }

    #[test]
    fn register_and_resolve_catalog_roundtrip() {
        clear_catalogs();
        let mut catalog = DiagnosticCatalog::new();
        catalog.insert(
            "parser.syntax.expected_tokens".into(),
            DiagnosticTemplate::new("expected token", Severity::Warning, "parser")
                .with_docs_url("https://docs.reml.dev/parser/errors#expected_tokens"),
        );
        register_catalog("parser", catalog);

        let template = super::super::resolve_catalog("parser", "parser.syntax.expected_tokens")
            .expect("template must resolve");
        assert_eq!(template.default_message, "expected token");
        assert_eq!(template.default_severity, Severity::Warning);
        assert_eq!(template.default_domain, "parser");
    }

    #[test]
    fn builder_can_apply_catalog_defaults() {
        clear_catalogs();
        let mut catalog = DiagnosticCatalog::new();
        catalog.insert(
            "parser.syntax.expected_tokens".into(),
            DiagnosticTemplate::new("expected token", Severity::Warning, "parser")
                .with_docs_url("https://docs.reml.dev/parser/errors#expected_tokens"),
        );
        register_catalog("parser", catalog);

        let diagnostic = diagnostic("")
            .with_catalog_code("parser", "parser.syntax.expected_tokens")
            .finish();
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("parser.syntax.expected_tokens")
        );
        assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Parser));
        assert_eq!(diagnostic.severity, Severity::Warning);
        assert_eq!(diagnostic.message, "expected token");
        assert_eq!(
            diagnostic.extensions.get("docs_url"),
            Some(&Value::String(
                "https://docs.reml.dev/parser/errors#expected_tokens".into()
            ))
        );
    }

    #[test]
    fn builder_keeps_existing_output_when_catalog_is_missing() {
        clear_catalogs();
        let diagnostic = diagnostic("explicit")
            .with_catalog_code("missing", "parser.syntax.unknown")
            .finish();
        assert_eq!(diagnostic.code.as_deref(), Some("parser.syntax.unknown"));
        assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Runtime));
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.message, "explicit");
        assert!(diagnostic.extensions.get("docs_url").is_none());
    }

    #[test]
    fn from_parse_error_uses_parser_domain() {
        let error = ParseError::new(
            "unexpected token",
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        )
        .with_code("parser.syntax.expected_tokens");
        let diagnostic = from_parse_error(&error);
        assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Parser));
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("parser.syntax.expected_tokens")
        );
    }

    #[test]
    fn emit_forwards_to_sink() {
        let diagnostic = diagnostic("emit sample").finish();
        let mut seen: Option<String> = None;
        let mut sink = |diag: &Diagnostic| {
            seen = Some(diag.message.clone());
            Ok(())
        };
        emit(diagnostic, &mut sink).expect("emit must succeed");
        assert_eq!(seen.as_deref(), Some("emit sample"));
    }

    #[test]
    fn runtime_abi_diag_shim_builds_real_guard_diagnostic() {
        let _ = take_runtime_abi_diagnostics();
        let builder = reml_runtime_diag_builder(RuntimeAbiString {
            data: "runtime_abi message".as_ptr() as *const i8,
            length: "runtime_abi message".len() as i64,
        });
        let builder = reml_runtime_diag_with_code(
            builder,
            RuntimeAbiString {
                data: "runtime_abi.code".as_ptr() as *const i8,
                length: "runtime_abi.code".len() as i64,
            },
        );
        let diagnostic = reml_runtime_diag_add_hint(
            builder,
            RuntimeAbiString {
                data: "hint".as_ptr() as *const i8,
                length: "hint".len() as i64,
            },
        );
        let diagnostic = reml_runtime_diag_finish(diagnostic);
        let diagnostic = unsafe { Box::from_raw(diagnostic as *mut GuardDiagnostic) };
        assert_eq!(diagnostic.code, "runtime_abi.code");
        assert_eq!(diagnostic.message, "runtime_abi message");
        assert_eq!(diagnostic.notes.len(), 1);

        let captured = take_runtime_abi_diagnostics();
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].code, "runtime_abi.code");
    }

    #[test]
    fn runtime_abi_diag_attach_audit_shim_records_richer_audit_subset() {
        let _ = take_runtime_abi_diagnostics();
        let builder = reml_runtime_diag_builder(RuntimeAbiString {
            data: "attach audit bridge".as_ptr() as *const i8,
            length: "attach audit bridge".len() as i64,
        });
        let builder = reml_runtime_diag_with_code(
            builder,
            RuntimeAbiString {
                data: "diagnostics.attach_audit".as_ptr() as *const i8,
                length: "diagnostics.attach_audit".len() as i64,
            },
        );
        let diagnostic = reml_runtime_diag_attach_audit(builder, std::ptr::null_mut());
        let diagnostic = reml_runtime_diag_finish(diagnostic);
        let diagnostic = unsafe { Box::from_raw(diagnostic as *mut GuardDiagnostic) };
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("audit.id")
                .and_then(Value::as_str),
            Some("diag-audit-1")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("audit.id.uuid")
                .and_then(Value::as_str),
            Some("diag-audit-1")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("audit.source")
                .and_then(Value::as_str),
            Some("diagnostic.attach_audit")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("capability")
                .and_then(Value::as_str),
            Some("audit")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.kind")
                .and_then(Value::as_str),
            Some("config.patch")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.target")
                .and_then(Value::as_str),
            Some("diagnostics.attach_audit")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.summary.total")
                .and_then(Value::as_i64),
            Some(1)
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.summary.updated")
                .and_then(Value::as_i64),
            Some(1)
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.0.kind")
                .and_then(Value::as_str),
            Some("collections.diff.updated")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.0.key")
                .and_then(Value::as_str),
            Some("diagnostics.attach_audit")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.0.previous")
                .and_then(Value::as_str),
            Some("runtime_bridge")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.0.current")
                .and_then(Value::as_str),
            Some("runtime_abi")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.1.kind")
                .and_then(Value::as_str),
            Some("collections.diff.added")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.1.key")
                .and_then(Value::as_str),
            Some("diagnostics.attach_audit.summary.updated")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.1.previous")
                .and_then(Value::as_str),
            Some("0")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.1.current")
                .and_then(Value::as_str),
            Some("1")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.2.kind")
                .and_then(Value::as_str),
            Some("collections.diff.added")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.2.key")
                .and_then(Value::as_str),
            Some("diagnostics.attach_audit.summary.total")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.2.previous")
                .and_then(Value::as_str),
            Some("0")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.2.current")
                .and_then(Value::as_str),
            Some("1")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.3.kind")
                .and_then(Value::as_str),
            Some("collections.diff.added")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.3.key")
                .and_then(Value::as_str),
            Some("diagnostics.attach_audit.audit_id")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.3.previous")
                .and_then(Value::as_str),
            Some("none")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.3.current")
                .and_then(Value::as_str),
            Some("diag-audit-1")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.4.kind")
                .and_then(Value::as_str),
            Some("collections.diff.added")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.4.key")
                .and_then(Value::as_str),
            Some("diagnostics.attach_audit.audit.source")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.4.previous")
                .and_then(Value::as_str),
            Some("none")
        );
        assert_eq!(
            diagnostic
                .audit_metadata
                .get("change_set.items.4.current")
                .and_then(Value::as_str),
            Some("diagnostic.attach_audit")
        );
    }

    #[test]
    fn from_parse_errors_preserves_input_order_and_count() {
        let err1 = ParseError::new(
            "first",
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        )
        .with_code("parser.syntax.first");
        let err2 = ParseError::new(
            "second",
            InputPosition {
                byte: 3,
                line: 1,
                column: 4,
            },
        )
        .with_code("parser.syntax.second");
        let diagnostics = from_parse_errors(&[err1, err2]);
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].code.as_deref(), Some("parser.syntax.first"));
        assert_eq!(diagnostics[1].code.as_deref(), Some("parser.syntax.second"));
    }

    #[test]
    fn emit_propagates_sink_error() {
        let diagnostic = diagnostic("emit error").finish();
        let mut sink = |_diag: &Diagnostic| {
            Err(AuditError::new(
                AuditErrorKind::PolicyViolation,
                "blocked by policy",
            ))
        };
        let error = emit(diagnostic, &mut sink).expect_err("sink error must propagate");
        assert_eq!(error.kind, AuditErrorKind::PolicyViolation);
        assert_eq!(error.message, "blocked by policy");
    }

    #[test]
    fn ensure_error_is_compatible_with_diagnostic_alias() {
        let ensure_error = EnsureErrorBuilder::new(PreludeGuardKind::Ensure, "value_check")
            .module_path("reml_runtime::tests")
            .pointer_class("core")
            .stage("stable")
            .message("ensure failed")
            .build();
        let diagnostic: Diagnostic = ensure_error.into_diagnostic().into();
        assert_eq!(diagnostic.code.as_deref(), Some("prelude.ensure_failed"));
        assert_eq!(diagnostic.domain, Some(DiagnosticDomain::Runtime));
        assert_eq!(diagnostic.message, "ensure failed");
    }

    #[test]
    fn metric_point_pipeline_remains_compatible() {
        let metric = metric_point("diagnostics.metric", 42_i64).with_tag("suite", "phase3");
        let mut captured: Option<MetricAuditRecord> = None;
        let mut sink = |record: &MetricAuditRecord| {
            captured = Some(record.clone());
            Ok(())
        };
        emit_metric(metric, &mut sink).expect("metric emit should succeed");
        let record = captured.expect("record must be captured");
        assert_eq!(record.metric.name, "diagnostics.metric");
        assert_eq!(
            record.metadata().get("metric_point.tag.suite"),
            Some(&Value::String("phase3".into()))
        );
    }
}
