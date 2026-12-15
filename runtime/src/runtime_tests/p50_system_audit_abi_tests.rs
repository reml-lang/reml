use super::*;

static AUDIT_SINK_CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
}

unsafe extern "C" fn audit_sink(
    _environment: *mut c_void,
    argument_count: i64,
    arguments: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argument_count, 1);
    assert!(!arguments.is_null());
    assert!(!(unsafe { *arguments }).is_null());
    AUDIT_SINK_CALLS.fetch_add(1, Ordering::SeqCst);
    ok_result(std::ptr::null_mut())
}

unsafe fn string_list(values: &[&str]) -> *mut c_void {
    unsafe {
        runtime_owned_list(
            values
                .iter()
                .map(|value| runtime_box_string(value))
                .collect(),
        )
    }
}

unsafe fn policy(level: i32, include: &[&str], exclude: &[&str], anonymize: bool) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            reml_adt_new(level, std::ptr::null_mut()),
            string_list(include),
            string_list(exclude),
            std::ptr::null_mut(),
            reml_box_bool(anonymize as u8),
        ])
    }
}

unsafe fn context() -> *mut c_void {
    let mut metadata = unsafe { Map_u002Eempty_map() };
    metadata = unsafe {
        runtime_map_insert_owned_local(
            metadata,
            runtime_box_string("user_email"),
            runtime_json_value(crate::data::json::Json::string("alice@example.test")),
        )
    };
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string("build"),
            runtime_box_string("alice"),
            reml_box_i64(1),
            metadata,
        ])
    }
}

unsafe fn custom_event(label: &str) -> *mut c_void {
    let payload = unsafe { runtime_box_string(label) };
    let event = unsafe { reml_adt_new(14, payload) };
    unsafe { dec_ref(payload) };
    event
}

#[test]
fn canonical_audit_emit_calls_sink_once_and_preserves_result_information() {
    AUDIT_SINK_CALLS.store(0, Ordering::SeqCst);
    let diagnostic = unsafe { reml_box_i64(7) };
    let sink = unsafe { reml_closure_new(std::ptr::null_mut(), audit_sink as *mut c_void) };
    let result = crate::audit::reml_runtime_audit_emit_canonical(diagnostic, sink);
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
    assert_eq!(AUDIT_SINK_CALLS.load(Ordering::SeqCst), 1);
    unsafe {
        dec_ref(result);
        dec_ref(sink);
        dec_ref(diagnostic);
    }
}

#[test]
fn canonical_audit_emit_skips_sink_for_null_input() {
    AUDIT_SINK_CALLS.store(0, Ordering::SeqCst);
    assert!(crate::audit::reml_runtime_audit_emit_canonical(
        std::ptr::null_mut(),
        std::ptr::null_mut()
    )
    .is_null());
    assert_eq!(AUDIT_SINK_CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn with_context_keeps_public_sum_payload_and_snapshots_context_without_sink() {
    let event = unsafe { custom_event("profile.trace") };
    let context = unsafe { context() };
    let attached = reml_runtime_system_audit_with_context(event, context);
    assert_eq!(attached, event);
    assert!(unsafe { reml_is_ctor_tag(attached, 14) });
    assert_eq!(
        runtime_audit_event_label(attached).as_deref(),
        Some("profile.trace")
    );
    let snapshot = runtime_audit_context_sidecar(attached).expect("audit context sidecar");
    assert_eq!(snapshot["domain"], "build");
    assert_eq!(snapshot["subject"], "alice");
    assert_eq!(snapshot["metadata"]["user_email"], "alice@example.test");
    assert!(snapshot.get("sink").is_none());
    unsafe {
        dec_ref(attached);
        dec_ref(context);
    }
}

#[test]
fn apply_policy_prioritizes_mandatory_events_over_off_and_drops_suppressible_events() {
    let off = unsafe { policy(0, &[], &[], false) };
    let mandatory = unsafe { reml_adt_new(2, std::ptr::null_mut()) };
    assert_eq!(
        reml_runtime_system_audit_apply_policy(mandatory, off),
        mandatory
    );
    unsafe { dec_ref(mandatory) };

    let suppressible = unsafe { reml_adt_new(0, std::ptr::null_mut()) };
    assert!(reml_runtime_system_audit_apply_policy(suppressible, off).is_null());
    unsafe { dec_ref(off) };
}

#[test]
fn apply_policy_applies_include_exclude_rules_and_anonymizes_pii_snapshot() {
    let event = unsafe { custom_event("profile.trace") };
    let context = unsafe { context() };
    let event = reml_runtime_system_audit_with_context(event, context);
    let allow = unsafe { policy(3, &["profile"], &["blocked"], true) };
    let filtered = reml_runtime_system_audit_apply_policy(event, allow);
    assert_eq!(filtered, event);
    let snapshot = runtime_audit_context_sidecar(filtered).expect("redacted sidecar");
    assert_eq!(snapshot["subject"], "[redacted]");
    assert_eq!(snapshot["metadata"]["user_email"], "[redacted]");
    unsafe {
        dec_ref(filtered);
        dec_ref(allow);
        dec_ref(context);
    }

    let event = unsafe { custom_event("profile.trace") };
    let deny = unsafe { policy(3, &["profile"], &["trace"], false) };
    assert!(reml_runtime_system_audit_apply_policy(event, deny).is_null());
    unsafe { dec_ref(deny) };
}
