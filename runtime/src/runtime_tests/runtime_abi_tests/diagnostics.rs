//! Tests diagnostic results, rejection behavior, and ownership.
use super::*;

pub(super) fn runtime_abi_default_checked_diagnostic_handle_lifecycle() {
    let message = "default checked diagnostic";
    let builder = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
        data: message.as_ptr().cast(),
        length: message.len() as i64,
    });
    assert_eq!(builder.status, 0);
    let diagnostic = reml_runtime_diagnostics_finish_checked_v1(builder.value);
    assert_eq!(diagnostic.status, 0);
    assert_eq!(
        reml_runtime_diagnostics_release_v1(diagnostic.value).status,
        0
    );
}

pub(super) fn runtime_abi_default_build_diag_shim_builds_guard_diagnostic() {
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
    let builder = reml_runtime_diag_add_hint(
        builder,
        RuntimeAbiString {
            data: "hint".as_ptr() as *const i8,
            length: "hint".len() as i64,
        },
    );
    let diagnostic = reml_runtime_diag_finish(builder);
    let diagnostic = unsafe { Box::from_raw(diagnostic as *mut GuardDiagnostic) };
    assert_eq!(diagnostic.code, "runtime_abi.code");
    assert_eq!(diagnostic.message, "runtime_abi message");
    assert_eq!(diagnostic.notes.len(), 1);
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("gate")
            .and_then(Value::as_str),
        Some("runtime_abi")
    );

    let captured = take_runtime_abi_diagnostics();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].code, "runtime_abi.code");
    assert_eq!(captured[0].message, "runtime_abi message");
}

pub(super) fn runtime_abi_attach_audit_shim_records_richer_audit_subset() {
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
    let diagnostic = reml_runtime_diag_finish(reml_runtime_diag_attach_audit(
        builder,
        std::ptr::null_mut(),
    ));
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

pub(super) fn failure_payload_inspect_payload_helpers_reflect_failure_scope_view() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result =
        reml_runtime_execution_scope(marker, marker, marker, std::ptr::null_mut(), marker);
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    let payload = reml_runtime_execution_metrics_sub_scope(adapted, marker);
    let failure = reml_runtime_execution_metrics_sub_scope(payload, marker);

    let payload_code = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_payload_code(payload),
    )
    .expect("payload code should exist");
    let payload_hint = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_payload_hint(payload),
    )
    .expect("payload hint should exist");
    let failure_event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_payload_audit_event(failure),
    )
    .expect("failure payload audit event should exist");

    assert!(payload_code.starts_with("inspect.registry."));
    assert!(payload_hint.contains("inspect digest="));
    assert!(failure_event.starts_with("inspect.audit.depth"));

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(payload as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(failure as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn last_observation_last_emit_helpers_reflect_recorded_emit_result() {
    GATE14_DIAGNOSTIC_EMITS.lock().unwrap().clear();
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result =
        reml_runtime_execution_scope(marker, marker, marker, std::ptr::null_mut(), marker);
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    let payload = reml_runtime_execution_metrics_sub_scope(adapted, marker);

    unsafe extern "C" {
        fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    }

    fn boxed_inspect_failure_payload_string(text: &str) -> *mut c_void {
        unsafe {
            reml_box_string(crate::parse::ffi::reml_string_t {
                data: text.as_ptr(),
                length: text.len() as i64,
            })
        }
    }

    let capability = boxed_inspect_failure_payload_string("memory.buffered_io");
    let soft_requirement = boxed_inspect_failure_payload_string("at_least:beta");
    let strict_requirement = boxed_inspect_failure_payload_string("at_least:stable");
    let soft = reml_runtime_verify_capability_stage(capability, soft_requirement);
    let strict = reml_runtime_verify_capability_stage(capability, strict_requirement);

    let diagnostic_ptr = reml_runtime_inspect_build_payload_diagnostic(payload, soft, strict);
    assert!(!diagnostic_ptr.is_null());
    let _ = crate::emit_guard_diagnostic(unsafe {
        &*(diagnostic_ptr as *const crate::prelude::ensure::GuardDiagnostic)
    });
    let _ = reml_runtime_inspect_emit_payload_audit(payload, soft, strict);

    let diagnostic_code = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_last_diagnostic_code(payload),
    )
    .expect("last diagnostic code should exist");
    let guard_delta = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_last_guard_delta(payload),
    )
    .expect("last guard delta should exist");
    let audit_event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_last_audit_event(payload),
    )
    .expect("last audit event should exist");

    assert!(diagnostic_code.starts_with("guard_delta.inspect.registry."));
    assert!(guard_delta.contains("guard_delta soft=ok:"));
    assert!(audit_event.starts_with("guard_delta.inspect.audit."));

    let compat_diagnostic_code = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_emitted_diagnostic_code(payload),
    )
    .expect("compat emitted diagnostic code should exist");
    let compat_guard_delta = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_emitted_guard_delta(payload),
    )
    .expect("compat emitted guard delta should exist");
    let compat_audit_event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_emitted_audit_event(payload),
    )
    .expect("compat emitted audit event should exist");

    assert_eq!(compat_diagnostic_code, diagnostic_code);
    assert_eq!(compat_guard_delta, guard_delta);
    assert_eq!(compat_audit_event, audit_event);

    let _ =
        unsafe { Box::from_raw(diagnostic_ptr as *mut crate::prelude::ensure::GuardDiagnostic) };
    let _ = unsafe { Box::from_raw(soft as *mut CapabilityAbiCapabilityGuardHandle) };
    let _ = unsafe { Box::from_raw(strict as *mut CapabilityAbiCapabilityGuardHandle) };
    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(payload as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn observed_facade_observed_facade_helpers_preserve_payload_observation_flow() {
    GATE14_DIAGNOSTIC_EMITS.lock().unwrap().clear();
    let _ = crate::audit::take_runtime_abi_audit_events();
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result =
        reml_runtime_execution_scope(marker, marker, marker, std::ptr::null_mut(), marker);
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    let payload = reml_runtime_execution_metrics_sub_scope(adapted, marker);
    let observation = reml_runtime_execution_metrics_sub_scope(payload, marker);

    unsafe extern "C" {
        fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    }

    fn boxed_observed_facade_string(text: &str) -> *mut c_void {
        unsafe {
            reml_box_string(crate::parse::ffi::reml_string_t {
                data: text.as_ptr(),
                length: text.len() as i64,
            })
        }
    }

    let capability = boxed_observed_facade_string("memory.buffered_io");
    let soft_requirement = boxed_observed_facade_string("at_least:beta");
    let strict_requirement = boxed_observed_facade_string("at_least:stable");
    let soft = reml_runtime_verify_capability_stage(capability, soft_requirement);
    let strict = reml_runtime_verify_capability_stage(capability, strict_requirement);

    let diagnostic_ptr = reml_runtime_inspect_build_payload_diagnostic(payload, soft, strict);
    assert!(!diagnostic_ptr.is_null());
    let _ = crate::emit_guard_diagnostic(unsafe {
        &*(diagnostic_ptr as *const crate::prelude::ensure::GuardDiagnostic)
    });
    let _ = reml_runtime_inspect_emit_payload_audit(payload, soft, strict);

    let observed_diagnostic = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_observed_diagnostic_code(observation),
    )
    .expect("observed diagnostic code should exist");
    let observed_delta = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_observed_guard_delta(observation),
    )
    .expect("observed guard delta should exist");
    let observed_event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_observed_audit_event(observation),
    )
    .expect("observed audit event should exist");

    assert!(observed_diagnostic.starts_with("guard_delta.inspect.registry."));
    assert!(observed_delta.contains("guard_delta soft=ok:"));
    assert!(observed_event.starts_with("guard_delta.inspect.audit."));

    let last_diagnostic = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_last_diagnostic_code(observation),
    )
    .expect("last diagnostic code should exist");
    let last_delta = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_last_guard_delta(observation),
    )
    .expect("last guard delta should exist");
    let last_event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_last_audit_event(observation),
    )
    .expect("last audit event should exist");
    let emitted_diagnostic = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_emitted_diagnostic_code(observation),
    )
    .expect("emitted diagnostic code should exist");
    let emitted_delta = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_emitted_guard_delta(observation),
    )
    .expect("emitted guard delta should exist");
    let emitted_event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_emitted_audit_event(observation),
    )
    .expect("emitted audit event should exist");

    assert_eq!(last_diagnostic, observed_diagnostic);
    assert_eq!(last_delta, observed_delta);
    assert_eq!(last_event, observed_event);
    assert_eq!(emitted_diagnostic, observed_diagnostic);
    assert_eq!(emitted_delta, observed_delta);
    assert_eq!(emitted_event, observed_event);

    let _ =
        unsafe { Box::from_raw(diagnostic_ptr as *mut crate::prelude::ensure::GuardDiagnostic) };
    let _ = unsafe { Box::from_raw(soft as *mut CapabilityAbiCapabilityGuardHandle) };
    let _ = unsafe { Box::from_raw(strict as *mut CapabilityAbiCapabilityGuardHandle) };
    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(payload as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(observation as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn inspect_diagnostic_build_diagnostic_returns_scope_aware_diagnostic() {
    let _ = take_runtime_abi_diagnostics();
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result = reml_runtime_execution_scope(
        marker,
        marker,
        marker,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);

    let diagnostic_ptr = reml_rt_test_build_inspect_diagnostic_v1(adapted);
    assert!(!diagnostic_ptr.is_null());
    let diagnostic =
        unsafe { Box::from_raw(diagnostic_ptr as *mut crate::prelude::ensure::GuardDiagnostic) };
    assert!(diagnostic
        .code
        .starts_with("inspect_payload.inspect.registry.d1-"));
    assert_eq!(diagnostic.notes.len(), 1);

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn inspect_diagnostic_diag_emit_records_emitted_diagnostic() {
    GATE14_DIAGNOSTIC_EMITS.lock().unwrap().clear();
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result = reml_runtime_execution_scope(
        marker,
        marker,
        marker,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);

    let diagnostic_ptr = reml_rt_test_build_inspect_diagnostic_v1(adapted);
    assert!(!diagnostic_ptr.is_null());
    let _ = crate::emit_guard_diagnostic(unsafe {
        &*(diagnostic_ptr as *const crate::prelude::ensure::GuardDiagnostic)
    });
    let emitted = GATE14_DIAGNOSTIC_EMITS.lock().unwrap();
    let diagnostic = emitted
        .last()
        .expect("inspect_diagnostic emitted diagnostic must be recorded");
    assert!(diagnostic
        .code
        .starts_with("inspect_payload.inspect.registry.d1-"));
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("gate")
            .and_then(Value::as_str),
        Some("inspect_diagnostic")
    );
    drop(emitted);

    let _ =
        unsafe { Box::from_raw(diagnostic_ptr as *mut crate::prelude::ensure::GuardDiagnostic) };
    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
}
