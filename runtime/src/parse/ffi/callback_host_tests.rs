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

fn before_runtime_callback_result(
    pointer: *mut c_void,
    output: ValueKind,
    handle: &mut RuntimePlanHandle,
) -> Result<PlanValue, CallbackError> {
    if output == ValueKind::Unit {
        return Ok(PlanValue::Unit);
    }
    if pointer.is_null() {
        return Err(CallbackError {
            code: "parse.plan.callback_null".into(),
            message: "runtime callback returned null".into(),
        });
    }
    let tag = unsafe { reml_get_type_tag(pointer) };
    match output {
        ValueKind::Bool if tag == REML_TAG_BOOL => {
            Ok(PlanValue::Bool(unsafe { reml_unbox_bool(pointer) }))
        }
        ValueKind::Char if tag == REML_TAG_CHAR => {
            char::from_u32(unsafe { reml_unbox_char(pointer) })
                .map(PlanValue::Char)
                .ok_or_else(|| CallbackError {
                    code: "parse.plan.callback_output_type_mismatch".into(),
                    message: "invalid Char callback result".into(),
                })
        }
        ValueKind::Int if tag == REML_TAG_INT => {
            Ok(PlanValue::Int(unsafe { reml_unbox_i64(pointer) }))
        }
        ValueKind::Float if tag == REML_TAG_FLOAT => {
            Ok(PlanValue::Float(unsafe { reml_unbox_float(pointer) }))
        }
        ValueKind::Text if tag == REML_TAG_STRING => string_from_value(pointer)
            .map(|value| PlanValue::Text(value.into()))
            .ok_or_else(|| CallbackError {
                code: "parse.plan.callback_output_type_mismatch".into(),
                message: "invalid Text callback result".into(),
            }),
        ValueKind::Any => {
            let identity = next_plan_identity("runtime-value");
            handle.test_state_mut().values.insert(
                identity.clone(),
                OwnedValuePtr::from_owned(pointer).expect("callback result is non-null"),
            );
            Ok(PlanValue::Opaque {
                identity,
                capability: "parse.value.opaque".into(),
            })
        }
        _ => Err(CallbackError {
            code: "parse.plan.callback_output_type_mismatch".into(),
            message: format!("runtime callback tag {tag} does not match {output:?}"),
        }),
    }
}

struct BeforeRuntimePlanCallbackHost<'a> {
    handle: &'a mut RuntimePlanHandle,
}

impl CallbackHost for BeforeRuntimePlanCallbackHost<'_> {
    fn invoke(
        &mut self,
        callback: &CallbackRef,
        value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        let CallbackRef::OpaqueClosure {
            identity, output, ..
        } = callback
        else {
            return Err(CallbackError {
                code: "parse.plan.callback_unresolved".into(),
                message: "native runtime requires an opaque callback handle".into(),
            });
        };
        let callback_ptr = self
            .handle
            .callbacks()
            .get(identity)
            .ok_or_else(|| CallbackError {
                code: "parse.plan.callback_unresolved".into(),
                message: identity.clone(),
            })?
            .as_ptr();
        let argument = runtime_plan_value_to_ptr(value, self.handle.values())?;
        let mut argv = [argument];
        let result = unsafe { reml_call(callback_ptr, 1, argv.as_mut_ptr()) };
        let projected = if identity.starts_with("runtime-map-unit-") && result.is_null() {
            Ok(PlanValue::Unit)
        } else {
            before_runtime_callback_result(result, *output, self.handle)
        };
        // The callback ABI borrows arguments and transfers ownership of the result to the caller.
        // Release temporaries built from PlanValue and result owners already projected to scalars or Text.
        // Any transfers its owner to handle.values, leaving nothing to release here.
        unsafe {
            if !argument.is_null() && argument != unit_value().ptr() {
                dec_ref(argument);
            }
            if *output != ValueKind::Any && !result.is_null() && result != unit_value().ptr() {
                dec_ref(result);
            }
        }
        projected
    }
}

unsafe extern "C" fn return_int(
    _env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    CALLS.fetch_add(1, Ordering::SeqCst);
    unsafe { reml_box_i64(37) }
}

#[test]
fn callback_timing_comparison_preserves_single_invocation() {
    let callback = unsafe { reml_closure_new(std::ptr::null_mut(), return_int as *mut c_void) };
    let mut handle = primitive_runtime_plan(PlanNode::Eof);
    handle.test_state_mut().callbacks.insert(
        "fixture-int".into(),
        OwnedClosurePtr::from_borrowed(callback),
    );
    unsafe { dec_ref(callback) };
    let reference = CallbackRef::OpaqueClosure {
        identity: "fixture-int".into(),
        capability: "parse.callback".into(),
        input: ValueKind::Int,
        output: ValueKind::Int,
    };
    CALLS.store(0, Ordering::SeqCst);
    let mut measure = |before: bool| {
        let start = std::time::Instant::now();
        let mut sum = 0_i64;
        for _ in 0..10000 {
            let result = if before {
                BeforeRuntimePlanCallbackHost {
                    handle: &mut handle,
                }
                .invoke(&reference, PlanValue::Int(42))
            } else {
                RuntimePlanCallbackHost::from_handle(&mut handle)
                    .invoke(&reference, PlanValue::Int(42))
            }
            .unwrap();
            let PlanValue::Int(value) = std::hint::black_box(result) else {
                panic!("Int result");
            };
            sum += value;
        }
        (start.elapsed().as_nanos(), sum)
    };
    for round in 0..5 {
        let (before, current) = if round % 2 == 0 {
            (measure(true), measure(false))
        } else {
            let current = measure(false);
            (measure(true), current)
        };
        assert_eq!(before.1, current.1);
        assert_eq!(current.1, 370000);
        println!(
            "CMR_CALLBACK_PERF round={round} before_ns={} current_ns={}",
            before.0, current.0
        );
    }
    assert_eq!(CALLS.load(Ordering::SeqCst), 100000);
    assert!(handle.values().is_empty());
    println!(
        "CMR_CALLBACK_HOST_SIZE before={} current={}",
        std::mem::size_of::<BeforeRuntimePlanCallbackHost<'_>>(),
        std::mem::size_of::<RuntimePlanCallbackHost<'_>>()
    );
}
