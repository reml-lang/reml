//! Source-level audit delivery. Events cross the policy boundary before becoming diagnostics.

use crate::audit::{
    apply_policy_at_source, send_audit_event, AuditEnvelope, AuditError, AuditErrorKind,
    AuditEvent, AuditEventClassification, AuditEventKind, AuditPolicy, FileAuditSink,
    EVENT_KIND_KEY,
};
use crate::audit_context_abi::{
    audit_context_metadata, runtime_audit_context_sidecar, runtime_audit_event_label,
    runtime_audit_policy,
};
use crate::diagnostic_payload_abi::runtime_build_guard_diagnostic_payload;
use crate::{
    dec_ref, inc_ref, p50_errors_record_fields, reml_adt_new, reml_result_err_payload,
    reml_result_ok_payload, reml_source_metadata_register_record, runtime_abi_string_from_abi,
    runtime_box_string, runtime_owned_record, Map_u002Eempty_map, RuntimeAbiString,
};
use reml_contracts::stdlib::v3::{
    errors_catalog_contract, system_audit_catalog_contract, RecordLayout, SurfaceDeclaration,
    TypeDeclarationKind,
};
use serde_json::{Map, Value};
use std::{ffi::c_void, path::Path, ptr::null_mut, sync::LazyLock};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const SOURCE: &str = "std.system.audit";

fn error_value(error: AuditError) -> *mut c_void {
    let tag = match error.kind {
        AuditErrorKind::Transport => 0,
        AuditErrorKind::Encoding => 1,
        AuditErrorKind::PolicyViolation => 2,
    };
    unsafe {
        reml_result_err_payload(runtime_owned_record(vec![
            reml_adt_new(tag, null_mut()),
            runtime_box_string(&error.message),
        ]))
    }
}

fn invalid(message: &str) -> AuditError {
    AuditError::new(AuditErrorKind::Encoding, message)
}

fn successful() -> *mut c_void {
    unsafe { reml_result_ok_payload(null_mut()) }
}

#[export_name = "reml_std_system_audit_new_context"]
pub extern "C" fn new_context(
    domain: RuntimeAbiString,
    subject: RuntimeAbiString,
    sink: *mut c_void,
) -> *mut c_void {
    let nonempty =
        |value| runtime_abi_string_from_abi(value).filter(|value| !value.trim().is_empty());
    let (Some(domain), Some(subject), false) =
        (nonempty(domain), nonempty(subject), sink.is_null())
    else {
        return error_value(invalid(
            "audit context requires a domain, a subject and a sink",
        ));
    };
    unsafe {
        inc_ref(sink);
        reml_result_ok_payload(runtime_owned_record(vec![
            runtime_box_string(&domain),
            runtime_box_string(&subject),
            sink,
            Map_u002Eempty_map(),
        ]))
    }
}

#[export_name = "reml_std_system_audit_with_metadata"]
pub extern "C" fn with_metadata(context: *mut c_void, metadata: *mut c_void) -> *mut c_void {
    let Some(fields) = (unsafe { p50_errors_record_fields(context, 4) }) else {
        return null_mut();
    };
    if audit_context_metadata(metadata).is_none() {
        return null_mut();
    }
    unsafe {
        let values = vec![fields[0], fields[1], fields[2], metadata];
        for &value in &values {
            inc_ref(value);
        }
        runtime_owned_record(values)
    }
}

fn prepared(event: *mut c_void, policy: &AuditPolicy) -> Result<Option<AuditEvent>, AuditError> {
    let label = runtime_audit_event_label(event)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid("audit event requires a name"))?;
    let clock = OffsetDateTime::now_utc();
    let timestamp = clock
        .format(&Rfc3339)
        .map_err(|_| invalid("invalid audit timestamp"))?;
    let mut envelope = AuditEnvelope::new();
    envelope.insert_metadata(EVENT_KIND_KEY, Value::String(label));
    envelope.insert_metadata("event.source", Value::String(SOURCE.into()));
    if let Some(snapshot) = runtime_audit_context_sidecar(event) {
        for name in ["domain", "subject", "metadata"] {
            if let Some(value) = snapshot.get(name) {
                envelope.insert_metadata(format!("event.context.{name}"), value.clone());
            }
        }
    }
    Ok(apply_policy_at_source(
        AuditEvent::new(timestamp, envelope),
        policy,
        SOURCE,
    ))
}

#[export_name = "reml_std_system_audit_audit_with_policy"]
pub extern "C" fn dispatch_event(
    event: *mut c_void,
    sink: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(policy) = runtime_audit_policy(policy) else {
            return error_value(invalid("invalid audit policy"));
        };
        if sink.is_null() {
            return error_value(invalid("audit sink is missing"));
        }
        if let Some(days) = policy.retention_days {
            return error_value(crate::audit::unsupported_retention(days));
        }
        let event = match prepared(event, &policy) {
            Ok(Some(event)) => event,
            Ok(None) => return successful(),
            Err(error) => return error_value(error),
        };
        let diagnostic = diagnostic_for_event(&event);
        let mut args = [diagnostic];
        let result = unsafe { crate::callback::call(sink, &mut args) };
        unsafe { dec_ref(diagnostic) };
        result
    })
}

#[export_name = "reml_std_system_audit_write_file"]
pub extern "C" fn write_file(
    event: *mut c_void,
    directory: RuntimeAbiString,
    policy: *mut c_void,
) -> *mut c_void {
    let Some(policy) = runtime_audit_policy(policy) else {
        return error_value(invalid("invalid audit policy"));
    };
    let Some(directory) = runtime_abi_string_from_abi(directory) else {
        return error_value(invalid("audit destination directory is missing"));
    };
    let result = (|| {
        let mut sink = FileAuditSink::open(Path::new(&directory), policy.retention_days)?;
        if let Some(event) = prepared(event, &policy)? {
            send_audit_event(&event, &mut sink)?;
        }
        Ok(())
    })();
    result.map_or_else(error_value, |()| successful())
}

pub(super) fn dispatch_diagnostic(diagnostic: *mut c_void, sink: *mut c_void) -> *mut c_void {
    crate::callback::propagating(|| {
        if diagnostic.is_null() || sink.is_null() {
            return null_mut();
        }
        let mut replacement = None;
        if let Some(label) = diagnostic_event_label(diagnostic) {
            match AuditEventKind::parse_label(&label).registered_classification() {
                Some(AuditEventClassification::Internal) => return successful(),
                Some(_) => (),
                None => {
                    let Ok(timestamp) = OffsetDateTime::now_utc().format(&Rfc3339) else {
                        return error_value(invalid("invalid audit timestamp"));
                    };
                    let mut envelope = AuditEnvelope::new();
                    envelope.insert_metadata(EVENT_KIND_KEY, Value::String(label));
                    let event =
                        AuditEvent::new(timestamp, envelope).retain_unregistered_header(SOURCE);
                    replacement = Some(diagnostic_for_event(&event));
                }
            }
        }
        let mut args = [replacement.unwrap_or(diagnostic)];
        let result = unsafe { crate::callback::call(sink, &mut args) };
        if let Some(owned) = replacement {
            unsafe { dec_ref(owned) };
        }
        result
    })
}

fn diagnostic_event_label(diagnostic: *mut c_void) -> Option<String> {
    if unsafe { p50_errors_record_fields(diagnostic, 23) }.is_none() {
        return None;
    }
    let field = |name: &std::ffi::CStr, slot: &std::ffi::CStr| unsafe {
        crate::reml_record_pattern_field(diagnostic, name.as_ptr(), slot.as_ptr())
    };
    let envelope = unsafe {
        crate::diagnostic_payload_abi::runtime_decode_audit_envelope(field(c"audit", c"0"))
    };
    envelope
        .as_ref()
        .and_then(AuditEnvelope::event_kind)
        .map(str::to_owned)
        .or_else(|| {
            audit_context_metadata(field(c"audit_metadata", c"1"))?
                .get(EVENT_KIND_KEY)?
                .as_str()
                .map(str::to_owned)
        })
}

struct StructuralRecord {
    indices: Vec<usize>,
    schema: String,
}

fn structural_layout(
    contract: reml_contracts::stdlib::v3::StdlibContractV3,
    path: &str,
) -> StructuralRecord {
    let surface = contract
        .surfaces
        .into_iter()
        .find(|surface| surface.canonical_path == path)
        .expect("audit record must be in the standard catalog");
    let SurfaceDeclaration::Type(declaration) = surface.declaration else {
        unreachable!("audit record must have a type declaration");
    };
    let TypeDeclarationKind::Record { fields } = declaration.declaration else {
        unreachable!("audit record must have record fields");
    };
    let native = RecordLayout::from_fields(fields).expect("valid standard record layout");
    let structural = native.structural();
    StructuralRecord {
        indices: native
            .conversion_to(&structural)
            .expect("matching record layouts")
            .source_indices()
            .to_vec(),
        schema: structural
            .fields()
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>()
            .join("\u{1f}"),
    }
}

static DIAGNOSTIC: LazyLock<StructuralRecord> =
    LazyLock::new(|| structural_layout(errors_catalog_contract(), "Diagnostic"));
static ENVELOPE: LazyLock<StructuralRecord> =
    LazyLock::new(|| structural_layout(system_audit_catalog_contract(), "AuditEnvelope"));

unsafe fn source_record(fields: &[*mut c_void], layout: &StructuralRecord) -> *mut c_void {
    let values = layout
        .indices
        .iter()
        .map(|&index| {
            let value = fields[index];
            unsafe { inc_ref(value) };
            value
        })
        .collect();
    unsafe {
        let record = runtime_owned_record(values);
        reml_source_metadata_register_record(
            record,
            layout.schema.as_ptr().cast(),
            layout.schema.len() as i64,
        );
        record
    }
}

fn diagnostic_for_event(event: &AuditEvent) -> *mut c_void {
    use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};
    let label = event.event_kind().unwrap_or("unknown");
    let mut audit_metadata = event.envelope.metadata.clone();
    audit_metadata.insert(
        "event.timestamp".into(),
        Value::String(event.timestamp.clone()),
    );
    let mut extensions = Map::new();
    extensions.insert(
        "audit.envelope".into(),
        event
            .envelope
            .to_value()
            .expect("serializable audit envelope"),
    );
    let diagnostic = GuardDiagnostic {
        code: "runtime.audit.event",
        domain: "runtime",
        severity: DiagnosticSeverity::Info,
        message: format!("audit event `{label}`"),
        notes: Vec::new(),
        extensions,
        audit_metadata,
    };
    unsafe {
        let owner = runtime_build_guard_diagnostic_payload(&diagnostic);
        let mut fields = p50_errors_record_fields(owner, 23)
            .expect("native diagnostic")
            .to_vec();
        let envelope = source_record(
            &p50_errors_record_fields(fields[21], 4).expect("native envelope"),
            &ENVELOPE,
        );
        fields[21] = envelope;
        let result = source_record(&fields, &DIAGNOSTIC);
        dec_ref(envelope);
        dec_ref(owner);
        result
    }
}
