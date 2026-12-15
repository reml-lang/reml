//! Inspection diagnostics, observations, and a shared store.
use crate::capability_abi_decode::{capability_abi_string_from_ptr, gate_box_string};
use crate::prelude;
#[cfg(not(feature = "metrics"))]
use crate::runtime_bridge_abi::CapabilityAbiCapabilityGuardHandle;
use crate::{
    reml_rt_test_inspect_audit_event_v1, reml_rt_test_inspect_limits_hint_v1,
    reml_rt_test_inspect_registry_code_v1, reml_runtime_diag_add_hint, reml_runtime_diag_builder,
    reml_runtime_diag_finish, reml_runtime_diag_with_code, reml_runtime_inspect_audit_event,
    reml_runtime_inspect_limits_hint, reml_runtime_inspect_registry_code, RuntimeAbiString,
};
use once_cell::sync::Lazy;
use serde_json::{Map, Value};
use std::{ffi::c_void, sync::Mutex};

pub(crate) static OBSERVED_DIAGNOSTICS: Lazy<Mutex<Vec<crate::prelude::ensure::GuardDiagnostic>>> =
    Lazy::new(|| Mutex::new(Vec::new()));

/// Accepts records from the diagnostic consumer in the existing lock, clone, then push order.
pub(crate) fn record_observed_diagnostic(diagnostic: &crate::prelude::ensure::GuardDiagnostic) {
    OBSERVED_DIAGNOSTICS
        .lock()
        .unwrap()
        .push(diagnostic.clone());
}

#[cfg(test)]
pub(crate) use OBSERVED_DIAGNOSTICS as GATE14_DIAGNOSTIC_EMITS;

#[cfg(not(feature = "metrics"))]
#[no_mangle]
pub extern "C" fn reml_rt_test_emit_inspect_diagnostic_v1(scope: *mut c_void) -> *mut c_void {
    let message = RuntimeAbiString {
        data: "inspect_payload inspect diagnostics/audit canonical smoke".as_ptr() as *const i8,
        length: "inspect_payload inspect diagnostics/audit canonical smoke".len() as i64,
    };
    let builder = reml_runtime_diag_builder(message);
    let code_ptr = reml_rt_test_inspect_registry_code_v1(scope);
    let code = capability_abi_string_from_ptr(code_ptr)
        .unwrap_or_else(|| "inspect_payload.inspect.registry".into());
    let builder = reml_runtime_diag_with_code(
        builder,
        RuntimeAbiString {
            data: code.as_ptr() as *const i8,
            length: code.len() as i64,
        },
    );
    let hint_ptr = reml_rt_test_inspect_limits_hint_v1(scope);
    let hint = capability_abi_string_from_ptr(hint_ptr)
        .unwrap_or_else(|| "inspect digest unavailable".into());
    let builder = reml_runtime_diag_add_hint(
        builder,
        RuntimeAbiString {
            data: hint.as_ptr() as *const i8,
            length: hint.len() as i64,
        },
    );
    let diagnostic = reml_runtime_diag_finish(builder);
    if !diagnostic.is_null() {
        let _ = unsafe { Box::from_raw(diagnostic as *mut prelude::ensure::GuardDiagnostic) };
    }
    std::ptr::null_mut()
}

#[cfg(not(feature = "metrics"))]
#[no_mangle]
pub extern "C" fn reml_rt_test_emit_inspect_audit_v1(scope: *mut c_void) -> *mut c_void {
    let event_ptr = reml_rt_test_inspect_audit_event_v1(scope);
    let event = capability_abi_string_from_ptr(event_ptr)
        .unwrap_or_else(|| "inspect_payload.inspect.audit".into());
    crate::audit::reml_runtime_audit_emit(crate::audit::RuntimeAbiString {
        data: event.as_ptr() as *const i8,
        length: event.len() as i64,
    })
}

#[cfg(not(feature = "metrics"))]
#[no_mangle]
pub extern "C" fn reml_rt_test_build_inspect_diagnostic_v1(scope: *mut c_void) -> *mut c_void {
    let code_ptr = reml_rt_test_inspect_registry_code_v1(scope);
    let code = capability_abi_string_from_ptr(code_ptr)
        .unwrap_or_else(|| "inspect_diagnostic.inspect.registry".into());
    let hint_ptr = reml_rt_test_inspect_limits_hint_v1(scope);
    let hint = capability_abi_string_from_ptr(hint_ptr)
        .unwrap_or_else(|| "inspect_diagnostic inspect digest unavailable".into());
    let diagnostic = sample_diagnostic_value(code, hint);
    Box::into_raw(Box::new(diagnostic)) as *mut c_void
}

#[cfg(not(feature = "metrics"))]
fn guard_delta_guard_ref(
    value: *mut c_void,
) -> Option<&'static CapabilityAbiCapabilityGuardHandle> {
    if value.is_null() {
        None
    } else {
        Some(unsafe { &*(value as *const CapabilityAbiCapabilityGuardHandle) })
    }
}

#[cfg(not(feature = "metrics"))]
fn guard_delta_guard_delta_summary(
    soft: Option<&CapabilityAbiCapabilityGuardHandle>,
    strict: Option<&CapabilityAbiCapabilityGuardHandle>,
) -> String {
    let soft_status = soft
        .map(|guard| if guard.ok() { "ok" } else { "err" })
        .unwrap_or("null");
    let strict_status = strict
        .map(|guard| if guard.ok() { "ok" } else { "err" })
        .unwrap_or("null");
    let soft_stage = soft
        .map(|guard| format!("{:?}", guard.actual_stage()))
        .unwrap_or_else(|| "unknown".into());
    let strict_stage = strict
        .map(|guard| format!("{:?}", guard.actual_stage()))
        .unwrap_or_else(|| "unknown".into());
    format!("guard_delta soft={soft_status}:{soft_stage} strict={strict_status}:{strict_stage}")
}

#[cfg(not(feature = "metrics"))]
fn latest_emitted_diagnostic() -> Option<crate::prelude::ensure::GuardDiagnostic> {
    OBSERVED_DIAGNOSTICS.lock().unwrap().last().cloned()
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_build_payload_diagnostic"]
pub extern "C" fn reml_runtime_inspect_build_payload_diagnostic(
    scope: *mut c_void,
    soft_result: *mut c_void,
    strict_result: *mut c_void,
) -> *mut c_void {
    let code_ptr = reml_runtime_inspect_registry_code(scope);
    let code =
        capability_abi_string_from_ptr(code_ptr).unwrap_or_else(|| "inspect.registry".into());
    let hint_ptr = reml_runtime_inspect_limits_hint(scope);
    let hint = capability_abi_string_from_ptr(hint_ptr)
        .unwrap_or_else(|| "inspect digest unavailable".into());
    let delta = guard_delta_guard_delta_summary(
        guard_delta_guard_ref(soft_result),
        guard_delta_guard_ref(strict_result),
    );
    let diagnostic = payload_diagnostic_value(code, hint, delta);
    Box::into_raw(Box::new(diagnostic)) as *mut c_void
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_emit_payload_audit"]
pub extern "C" fn reml_runtime_inspect_emit_payload_audit(
    scope: *mut c_void,
    soft_result: *mut c_void,
    strict_result: *mut c_void,
) -> *mut c_void {
    let event_ptr = reml_runtime_inspect_audit_event(scope);
    let event = capability_abi_string_from_ptr(event_ptr).unwrap_or_else(|| "inspect.audit".into());
    let delta = guard_delta_guard_delta_summary(
        guard_delta_guard_ref(soft_result),
        guard_delta_guard_ref(strict_result),
    );
    let event = format!("guard_delta.{event}.{delta}");
    crate::audit::reml_runtime_audit_emit(crate::audit::RuntimeAbiString {
        data: event.as_ptr() as *const i8,
        length: event.len() as i64,
    })
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_observed_diagnostic_code"]
pub extern "C" fn reml_runtime_inspect_observed_diagnostic_code(scope: *mut c_void) -> *mut c_void {
    let code = code_from_observation(latest_emitted_diagnostic());
    let _ = scope;
    unsafe { gate_box_string(&code) }
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_observed_guard_delta"]
pub extern "C" fn reml_runtime_inspect_observed_guard_delta(scope: *mut c_void) -> *mut c_void {
    let delta = delta_from_observation(latest_emitted_diagnostic());
    let _ = scope;
    unsafe { gate_box_string(&delta) }
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_observed_audit_event"]
pub extern "C" fn reml_runtime_inspect_observed_audit_event(scope: *mut c_void) -> *mut c_void {
    let event = crate::audit::latest_runtime_abi_audit_event_kind()
        .unwrap_or_else(|| "inspect.last.audit.unavailable".into());
    let _ = scope;
    unsafe { gate_box_string(&event) }
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_last_diagnostic_code"]
pub extern "C" fn reml_runtime_inspect_last_diagnostic_code(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_observed_diagnostic_code(scope)
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_last_guard_delta"]
pub extern "C" fn reml_runtime_inspect_last_guard_delta(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_observed_guard_delta(scope)
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_last_audit_event"]
pub extern "C" fn reml_runtime_inspect_last_audit_event(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_observed_audit_event(scope)
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_emitted_diagnostic_code"]
pub extern "C" fn reml_runtime_inspect_emitted_diagnostic_code(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_observed_diagnostic_code(scope)
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_emitted_guard_delta"]
pub extern "C" fn reml_runtime_inspect_emitted_guard_delta(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_observed_guard_delta(scope)
}

#[cfg(not(feature = "metrics"))]
#[export_name = "reml_std_system_inspect_emitted_audit_event"]
pub extern "C" fn reml_runtime_inspect_emitted_audit_event(scope: *mut c_void) -> *mut c_void {
    reml_runtime_inspect_observed_audit_event(scope)
}

// Builds and projects owned diagnostics independently of host store reads and ABI boxing.

fn sample_diagnostic_value(code: String, hint: String) -> crate::prelude::ensure::GuardDiagnostic {
    let mut audit_metadata = Map::new();
    audit_metadata.insert("gate".into(), Value::String("inspect_diagnostic".into()));
    audit_metadata.insert(
        "source".into(),
        Value::String("std.system.diagnostics.emit".into()),
    );
    crate::prelude::ensure::GuardDiagnostic {
        code: Box::leak(code.into_boxed_str()),
        domain: "runtime",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message: "inspect_diagnostic inspect diagnostics.emit canonical smoke".into(),
        notes: vec![crate::prelude::ensure::DiagnosticNote::plain(hint)],
        extensions: Map::new(),
        audit_metadata,
    }
}

fn payload_diagnostic_value(
    code: String,
    hint: String,
    delta: String,
) -> crate::prelude::ensure::GuardDiagnostic {
    let mut audit_metadata = Map::new();
    audit_metadata.insert("gate".into(), Value::String("guard_delta".into()));
    audit_metadata.insert(
        "source".into(),
        Value::String("std.system.runtime.verify_capability_stage".into()),
    );
    audit_metadata.insert("guard_delta".into(), Value::String(delta.clone()));
    crate::prelude::ensure::GuardDiagnostic {
        code: Box::leak(format!("guard_delta.{code}").into_boxed_str()),
        domain: "runtime",
        severity: crate::prelude::ensure::DiagnosticSeverity::Warning,
        message: "guard_delta capability guard delta canonical smoke".into(),
        notes: vec![
            crate::prelude::ensure::DiagnosticNote::plain(hint),
            crate::prelude::ensure::DiagnosticNote::plain(delta),
        ],
        extensions: Map::new(),
        audit_metadata,
    }
}

fn code_from_observation(diagnostic: Option<crate::prelude::ensure::GuardDiagnostic>) -> String {
    diagnostic
        .map(|diagnostic| diagnostic.code.to_string())
        .unwrap_or_else(|| "inspect.last.diagnostic.unavailable".into())
}

fn delta_from_observation(diagnostic: Option<crate::prelude::ensure::GuardDiagnostic>) -> String {
    diagnostic
        .and_then(|diagnostic| {
            diagnostic
                .audit_metadata
                .get("guard_delta")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "guard_delta unavailable".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dec_ref;

    #[test]
    fn inspect_observations_preserve_fallbacks_for_empty_store_and_invalid_delta() {
        OBSERVED_DIAGNOSTICS.lock().unwrap().clear();
        let read = |function: extern "C" fn(*mut c_void) -> *mut c_void| {
            let value = function(std::ptr::null_mut());
            let text = capability_abi_string_from_ptr(value).unwrap();
            unsafe { dec_ref(value) };
            text
        };
        assert_eq!(
            read(reml_runtime_inspect_observed_diagnostic_code),
            "inspect.last.diagnostic.unavailable"
        );
        assert_eq!(
            read(reml_runtime_inspect_observed_guard_delta),
            "guard_delta unavailable"
        );
        let mut diagnostic = crate::prelude::ensure::GuardDiagnostic {
            code: "observed.test",
            domain: "runtime",
            severity: crate::prelude::ensure::DiagnosticSeverity::Warning,
            message: "観測".into(),
            notes: Vec::new(),
            extensions: Map::new(),
            audit_metadata: Map::from_iter([("guard_delta".into(), Value::Bool(true))]),
        };
        record_observed_diagnostic(&diagnostic);
        assert_eq!(
            read(reml_runtime_inspect_observed_diagnostic_code),
            "observed.test"
        );
        assert_eq!(
            read(reml_runtime_inspect_observed_guard_delta),
            "guard_delta unavailable"
        );
        diagnostic
            .audit_metadata
            .insert("guard_delta".into(), Value::String("delta/値".into()));
        record_observed_diagnostic(&diagnostic);
        assert_eq!(read(reml_runtime_inspect_observed_guard_delta), "delta/値");
        assert_eq!(OBSERVED_DIAGNOSTICS.lock().unwrap().len(), 2);
        OBSERVED_DIAGNOSTICS.lock().unwrap().clear();
    }
}
