//! Callback result type checks, rejection, Any ownership transfer, host lookup, and native call boundaries.
use super::callback_host::RuntimePlanCallbackHost;
use super::*;
use reml_parse_plan::PlanValue;
use reml_parse_plan::{CallbackHost, CallbackRef, ValueKind};
use std::sync::atomic::{AtomicUsize, Ordering};
static CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn return_null(
    _env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    CALLS.fetch_add(1, Ordering::SeqCst);
    std::ptr::null_mut()
}

#[test]
fn callback_results_reject_wrong_types_and_transfer_any_ownership() {
    let mut handle = primitive_runtime_plan(PlanNode::Eof);
    assert_eq!(
        runtime_callback_result(
            std::ptr::null_mut(),
            ValueKind::Unit,
            handle.callback_tables().1
        )
        .unwrap(),
        PlanValue::Unit
    );
    let null = runtime_callback_result(
        std::ptr::null_mut(),
        ValueKind::Any,
        handle.callback_tables().1,
    )
    .unwrap_err();
    assert_eq!(null.code, "parse.plan.callback_null");
    for (pointer, output, expected) in [
        (
            unsafe { reml_box_bool(1) },
            ValueKind::Bool,
            PlanValue::Bool(true),
        ),
        (
            unsafe { reml_box_char('é' as u32) },
            ValueKind::Char,
            PlanValue::Char('é'),
        ),
        (
            unsafe { reml_box_i64(42) },
            ValueKind::Int,
            PlanValue::Int(42),
        ),
        (
            unsafe { reml_box_float(1.25) },
            ValueKind::Float,
            PlanValue::Float(1.25),
        ),
        (
            box_string_from_str("text").ptr(),
            ValueKind::Text,
            PlanValue::Text("text".into()),
        ),
    ] {
        assert_eq!(
            runtime_callback_result(pointer, output, handle.callback_tables().1).unwrap(),
            expected
        );
        unsafe { dec_ref(pointer) };
    }
    let wrong = unsafe { reml_box_i64(1) };
    let error =
        runtime_callback_result(wrong, ValueKind::Bool, handle.callback_tables().1).unwrap_err();
    assert_eq!(error.code, "parse.plan.callback_output_type_mismatch");
    assert_eq!(error.message, "runtime callback tag 1 does not match Bool");
    unsafe { dec_ref(wrong) };
    let invalid_char = unsafe { reml_box_char('a' as u32) };
    unsafe { *invalid_char.cast::<u32>() = 0x110000 };
    assert_eq!(
        runtime_callback_result(invalid_char, ValueKind::Char, handle.callback_tables().1)
            .unwrap_err()
            .message,
        "invalid Char callback result"
    );
    unsafe { dec_ref(invalid_char) };
    let invalid_text = unsafe { crate::net_box_bytes(&[0xff]) };
    assert_eq!(
        runtime_callback_result(invalid_text, ValueKind::Text, handle.callback_tables().1).unwrap(),
        PlanValue::Text("�".into())
    );
    unsafe { dec_ref(invalid_text) };
    let any = unsafe { reml_box_i64(42) };
    let PlanValue::Opaque {
        identity,
        capability,
    } = runtime_callback_result(any, ValueKind::Any, handle.callback_tables().1).unwrap()
    else {
        panic!("opaque result");
    };
    assert_eq!(capability, "parse.value.opaque");
    let owned = handle.values().get(&identity).unwrap().clone_ptr();
    drop(handle);
    assert_eq!(unsafe { reml_unbox_i64(owned) }, 42);
    unsafe { dec_ref(owned) };
}

#[test]
fn callback_host_rejects_invalid_lookups_and_calls_null_unit_callback_once() {
    let mut handle = primitive_runtime_plan(PlanNode::Eof);
    let named = CallbackRef::Named {
        symbol: "named".into(),
        input: ValueKind::Any,
        output: ValueKind::Unit,
    };
    let missing = CallbackRef::OpaqueClosure {
        identity: "missing".into(),
        capability: "parse.callback".into(),
        input: ValueKind::Any,
        output: ValueKind::Any,
    };
    let mut host = RuntimePlanCallbackHost::from_handle(&mut handle);
    assert_eq!(
        host.invoke(&named, PlanValue::Unit).unwrap_err().code,
        "parse.plan.callback_unresolved"
    );
    assert_eq!(
        host.invoke(&missing, PlanValue::Unit).unwrap_err().message,
        "missing"
    );
    let callback = unsafe { reml_closure_new(std::ptr::null_mut(), return_null as *mut c_void) };
    handle.test_state_mut().callbacks.insert(
        "runtime-map-unit-fixture".into(),
        OwnedClosurePtr::from_borrowed(callback),
    );
    unsafe { dec_ref(callback) };
    CALLS.store(0, Ordering::SeqCst);
    let reference = CallbackRef::OpaqueClosure {
        identity: "runtime-map-unit-fixture".into(),
        capability: "parse.callback".into(),
        input: ValueKind::Int,
        output: ValueKind::Any,
    };
    let result = RuntimePlanCallbackHost::from_handle(&mut handle)
        .invoke(&reference, PlanValue::Int(42))
        .unwrap();
    assert_eq!(result, PlanValue::Unit);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    assert!(handle.values().is_empty());
}
