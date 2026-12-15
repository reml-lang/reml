//! ゲストの構造型Diagnosticを構築し、ログに保持するメタデータを加工する。

use super::{
    boxed_string, container, inc_ref, items, owned_record, record, reml_adt_new, reml_box_i64,
    GuestString, LogEntries, Owned, Value, TAG_LIST, TAG_MAP, TAG_RECORD,
};
use core::ptr;

const DIAGNOSTIC_FIELDS: usize = 23;
const DIAGNOSTIC_AUDIT: usize = 0;
const DIAGNOSTIC_AUDIT_METADATA: usize = 1;
const DIAGNOSTIC_EXTENSIONS: usize = 6;
const AUDIT_FIELDS: usize = 4;
const AUDIT_METADATA: usize = 3;

pub(super) unsafe fn fields<'a>(value: Value) -> Option<&'a [Value; DIAGNOSTIC_FIELDS]> {
    items(value, TAG_RECORD)?.try_into().ok()
}

unsafe fn diagnostic(message: Value, code: &'static str, audit: Value) -> Value {
    let code = Owned(GuestString::literal(code).box_string());
    let codes = container(&[code.0], TAG_LIST);
    let empty_list = container(&[], TAG_LIST);
    let empty_map = container(&[], TAG_MAP);
    let none = ptr::null_mut();
    let audit = if audit.is_null() {
        record(&[none, none, none, empty_map.0])
    } else {
        inc_ref(audit);
        Owned(audit)
    };
    let metadata = items(audit.0, TAG_RECORD)
        .and_then(|inner| inner.get(AUDIT_METADATA))
        .copied()
        .unwrap_or(empty_map.0);
    let position = owned_record([
        Owned(reml_box_i64(0)),
        Owned(reml_box_i64(1)),
        Owned(reml_box_i64(1)),
    ]);
    let primary = record(&[position.0, position.0]);
    let timestamp = owned_record([Owned(reml_box_i64(0)), Owned(reml_box_i64(0))]);
    let domain = Owned(reml_adt_new(2, none));
    let severity = Owned(reml_adt_new(0, none));
    let recoverability = Owned(reml_adt_new(1, none));
    let version = Owned(GuestString::literal("4.0.0").box_string());
    // 構造型はフィールド名順。AuditEnvelopeとSpanも同じ順序を使う。
    record(&[
        audit.0,
        metadata,
        code.0,
        codes.0,
        domain.0,
        none,         // expected
        empty_map.0,  // extensions
        empty_list.0, // fixits
        empty_list.0, // hints
        none,         // id
        none,         // location
        message,
        empty_list.0, // notes
        primary.0,
        recoverability.0,
        version.0,
        empty_list.0, // secondary
        severity.0,
        none,         // severity_hint
        none,         // source_dsl
        empty_list.0, // span_trace
        empty_list.0, // structured_hints
        timestamp.0,
    ])
    .raw()
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_diagnostic_from_string_v1(message: Value) -> Value {
    if boxed_string(message)
        .and_then(|value| value.text())
        .is_none()
    {
        return ptr::null_mut();
    }
    diagnostic(message, "errors.from_str", ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_diagnostic_from_collect_error_v1(error: Value) -> Value {
    let Some([audit, _, _, _, _, message]) = items(error, TAG_RECORD) else {
        return ptr::null_mut();
    };
    if boxed_string(*message)
        .and_then(|value| value.text())
        .is_none()
    {
        return ptr::null_mut();
    }
    diagnostic(*message, "collections.collect", *audit)
}

pub(super) unsafe fn sanitized(source: Value) -> Option<Owned> {
    let mut fields = *fields(source)?;
    let extensions = LogEntries(items(fields[DIAGNOSTIC_EXTENSIONS], TAG_MAP)?).sanitized()?;
    let metadata = LogEntries(items(fields[DIAGNOSTIC_AUDIT_METADATA], TAG_MAP)?).sanitized()?;
    let mut audit: [Value; AUDIT_FIELDS] = items(fields[DIAGNOSTIC_AUDIT], TAG_RECORD)?
        .try_into()
        .ok()?;
    let audit_metadata = LogEntries(items(audit[AUDIT_METADATA], TAG_MAP)?).sanitized()?;
    audit[AUDIT_METADATA] = audit_metadata.0;
    let audit = record(&audit);
    fields[DIAGNOSTIC_EXTENSIONS] = extensions.0;
    fields[DIAGNOSTIC_AUDIT_METADATA] = metadata.0;
    fields[DIAGNOSTIC_AUDIT] = audit.0;
    Some(record(&fields))
}
