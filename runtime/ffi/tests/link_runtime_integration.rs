#![cfg(feature = "link_runtime")]

use reml_runtime_ffi::{
    acquire_borrowed_result, acquire_transferred_result, adt_has_tag, adt_new_ptr, adt_payload_ptr,
    array_from_ptrs, box_string_bridge, bridge_metrics_snapshot, bridge_pass_rate,
    closure_code_ptr, closure_env_ptr, closure_new_ptr, generator_drop_in_place,
    generator_drop_ptr, generator_new_ptr, generator_next_value, generator_sequence_ptr,
    generator_two_step_ptr, perform_effect1, record_bridge_status, record_from_ptrs,
    release_transferred_ptr, reset_bridge_metrics, result_err_payload, result_err_payload_ptr,
    result_is_err, result_is_ok, result_ok_payload, result_ok_payload_ptr, string_compare_bridge,
    string_eq_bridge, tuple_from_ptrs, tuple_item_ptr, type_tag_of_ptr, unbox_span_bridge,
    BridgeSpan, BridgeStatus, ForeignPtr, ReMlString, TYPE_TAG_ADT, TYPE_TAG_ARRAY,
    TYPE_TAG_CLOSURE, TYPE_TAG_GENERATOR, TYPE_TAG_RECORD, TYPE_TAG_TUPLE,
};
use std::mem::ManuallyDrop;
use std::os::raw::{c_char, c_void};
use std::process::Command;

static GENERATOR_YIELD_OP: &[u8] = b"Generator.yield\0";

extern "C" fn test_generator_once_closure(
    env: *mut c_void,
    _argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    unsafe { perform_effect1(GENERATOR_YIELD_OP.as_ptr() as *const c_char, env) }
}

fn bridge_string(bytes: &[u8]) -> ReMlString {
    ReMlString {
        data: bytes.as_ptr() as *const c_char,
        length: bytes.len() as i64,
    }
}

#[test]
fn link_runtime_integration_uses_native_string_compare_exports() {
    let alpha = bridge_string(b"alpha");
    let alpha_again = bridge_string(b"alpha");
    let beta = bridge_string(b"beta");

    assert!(string_eq_bridge(&alpha, &alpha_again));
    assert!(!string_eq_bridge(&alpha, &beta));
    assert_eq!(string_compare_bridge(&alpha, &alpha_again), 0);
    assert!(string_compare_bridge(&alpha, &beta) < 0);
    assert!(string_compare_bridge(&beta, &alpha) > 0);
}

#[test]
fn link_runtime_integration_roundtrips_foreign_ptr_through_native_exports() {
    let source = ForeignPtr::allocate_payload(32);
    let raw = source.as_ptr();

    let transferred = acquire_transferred_result(source);
    assert_eq!(transferred.as_ptr(), raw);

    let cloned = transferred.clone();
    assert_eq!(cloned.as_ptr(), raw);
}

#[test]
fn link_runtime_integration_updates_native_bridge_metrics() {
    reset_bridge_metrics();
    let before = bridge_metrics_snapshot();
    assert_eq!(before.total_calls, 0);
    assert_eq!(before.success_calls, 0);

    record_bridge_status(BridgeStatus::Ok);
    record_bridge_status(BridgeStatus::Failure);

    let source = ForeignPtr::allocate_payload(16);
    let _transferred = acquire_transferred_result(source);

    let after = bridge_metrics_snapshot();
    assert!(after.total_calls >= before.total_calls + 2);
    assert!(after.success_calls > before.success_calls);
    assert!(after.transferred_results > before.transferred_results);

    let pass_rate = bridge_pass_rate();
    assert!((0.0..=1.0).contains(&pass_rate));
}

#[test]
fn link_runtime_integration_tracks_borrowed_results_without_nulls() {
    reset_bridge_metrics();
    let before = bridge_metrics_snapshot();

    let source = ManuallyDrop::new(ForeignPtr::allocate_payload(20));
    let raw = source.as_ptr();
    let borrowed = acquire_borrowed_result(&source);

    assert_eq!(borrowed.as_ptr(), raw);

    let after = bridge_metrics_snapshot();
    assert!(after.borrowed_results > before.borrowed_results);
    assert_eq!(after.null_results, before.null_results);
}

#[test]
fn link_runtime_integration_roundtrips_boxed_string_span() {
    let source = bridge_string(b"ffi-span");

    let span = box_string_bridge(&source);
    assert!(!span.is_empty());
    assert_eq!(span.length, 8);

    let restored = unbox_span_bridge(&span);
    assert_eq!(restored.length, source.length);
    assert_eq!(restored.data, source.data);
    assert!(string_eq_bridge(&source, &restored));
}

#[test]
fn link_runtime_integration_boxing_handles_null_path() {
    let null_string = ReMlString {
        data: std::ptr::null(),
        length: 4,
    };
    let boxed = box_string_bridge(&null_string);
    assert!(boxed.is_empty());

    let empty_span = BridgeSpan {
        data: std::ptr::null_mut(),
        length: 16,
    };
    let restored = unbox_span_bridge(&empty_span);
    assert!(restored.data.is_null());
    assert_eq!(restored.length, 0);
}

#[test]
fn link_runtime_integration_print_i64_debug_writes_stdout() {
    let output = Command::new(env!("CARGO_BIN_EXE_runtime_link_probe"))
        .arg("print-i64")
        .arg("42")
        .output()
        .expect("runtime_link_probe should run");

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42\n");
}

#[test]
fn link_runtime_integration_runtime_panic_exits_with_banner() {
    let output = Command::new(env!("CARGO_BIN_EXE_runtime_link_probe"))
        .arg("panic")
        .arg("ffi-native-panic")
        .output()
        .expect("runtime_link_probe should run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("PANIC: Runtime Error"));
    assert!(stderr.contains("Message: ffi-native-panic"));
}

#[test]
fn link_runtime_integration_runtime_panic_at_exits_with_location() {
    let output = Command::new(env!("CARGO_BIN_EXE_runtime_link_probe"))
        .arg("panic-at")
        .arg("ffi-native-panic-at")
        .arg("ffi/runtime_link_integration.reml")
        .arg("27")
        .output()
        .expect("runtime_link_probe should run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("PANIC: Runtime Error"));
    assert!(stderr.contains("Location: ffi/runtime_link_integration.reml:27"));
    assert!(stderr.contains("Message:  ffi-native-panic-at"));
}

#[test]
fn link_runtime_integration_boxes_record_like_payload_and_exposes_record_tag() {
    let left = ForeignPtr::allocate_payload(8);
    let right = ForeignPtr::allocate_payload(16);
    let mut fields = vec![left.as_ptr(), right.as_ptr()];

    let record = record_from_ptrs(&mut fields);
    assert_eq!(unsafe { type_tag_of_ptr(record.as_ptr()) }, TYPE_TAG_RECORD);

    release_transferred_ptr(record);
}

#[test]
fn link_runtime_integration_explicit_release_helper_consumes_transferred_ptr() {
    let source = ForeignPtr::allocate_payload(18);
    let raw = source.as_ptr();

    let transferred = acquire_transferred_result(source);
    assert_eq!(transferred.as_ptr(), raw);

    release_transferred_ptr(transferred);
}

#[test]
fn link_runtime_integration_boxes_tuple_adt_and_result_payloads() {
    let left = ForeignPtr::allocate_payload(12);
    let right = ForeignPtr::allocate_payload(24);
    let mut items = vec![left.as_ptr(), right.as_ptr()];

    let tuple = tuple_from_ptrs(&mut items);
    assert_eq!(unsafe { type_tag_of_ptr(tuple.as_ptr()) }, TYPE_TAG_TUPLE);
    assert_eq!(unsafe { tuple_item_ptr(tuple.as_ptr(), 0) }, left.as_ptr());
    assert_eq!(unsafe { tuple_item_ptr(tuple.as_ptr(), 1) }, right.as_ptr());

    let adt = adt_new_ptr(7, &tuple);
    assert_eq!(unsafe { type_tag_of_ptr(adt.as_ptr()) }, TYPE_TAG_ADT);
    assert!(adt_has_tag(&adt, 7));
    assert_eq!(unsafe { adt_payload_ptr(adt.as_ptr()) }, tuple.as_ptr());

    let ok = result_ok_payload(tuple.clone());
    assert!(result_is_ok(&ok));
    assert_eq!(unsafe { type_tag_of_ptr(ok.as_ptr()) }, TYPE_TAG_ADT);
    assert_eq!(
        unsafe { result_ok_payload_ptr(ok.as_ptr()) },
        tuple.as_ptr()
    );

    let err = result_err_payload(adt.clone());
    assert!(result_is_err(&err));
    assert_eq!(unsafe { type_tag_of_ptr(err.as_ptr()) }, TYPE_TAG_ADT);
    assert_eq!(
        unsafe { result_err_payload_ptr(err.as_ptr()) },
        adt.as_ptr()
    );
}

#[test]
fn link_runtime_integration_boxes_array_closure_and_generator_payloads() {
    let first = ForeignPtr::allocate_payload(10);
    let second = ForeignPtr::allocate_payload(14);
    let mut items = vec![first.as_ptr(), second.as_ptr()];

    let array = array_from_ptrs(&mut items);
    assert_eq!(unsafe { type_tag_of_ptr(array.as_ptr()) }, TYPE_TAG_ARRAY);

    let code_ptr = 0x1234usize as *mut std::ffi::c_void;
    let closure = unsafe { closure_new_ptr(Some(&array), code_ptr) };
    assert_eq!(
        unsafe { type_tag_of_ptr(closure.as_ptr()) },
        TYPE_TAG_CLOSURE
    );
    assert_eq!(unsafe { closure_env_ptr(closure.as_ptr()) }, array.as_ptr());
    assert_eq!(unsafe { closure_code_ptr(closure.as_ptr()) }, code_ptr);

    let generator = generator_new_ptr(&closure);
    assert_eq!(
        unsafe { type_tag_of_ptr(generator.as_ptr()) },
        TYPE_TAG_GENERATOR
    );
}

#[test]
fn link_runtime_integration_advances_generator_once_with_test_helper() {
    let payload = ForeignPtr::allocate_payload(21);
    let closure = unsafe {
        closure_new_ptr(
            Some(&payload),
            test_generator_once_closure as *const () as *mut c_void,
        )
    };
    let generator = generator_new_ptr(&closure);
    drop(closure);

    assert_eq!(
        unsafe { type_tag_of_ptr(generator.as_ptr()) },
        TYPE_TAG_GENERATOR
    );
    assert_eq!(generator_next_value(&generator), payload.as_ptr());
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_advances_native_two_step_generator_helper() {
    let first = ForeignPtr::allocate_payload(28);
    let second = ForeignPtr::allocate_payload(29);
    let generator = generator_two_step_ptr(&first, &second);

    assert_eq!(generator_next_value(&generator), first.as_ptr());
    assert_eq!(generator_next_value(&generator), second.as_ptr());
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_advances_native_generator_sequence_helper() {
    let first = ForeignPtr::allocate_payload(31);
    let second = ForeignPtr::allocate_payload(32);
    let third = ForeignPtr::allocate_payload(33);
    let generator = generator_sequence_ptr(&[&first, &second, &third]);

    assert_eq!(generator_next_value(&generator), first.as_ptr());
    assert_eq!(generator_next_value(&generator), second.as_ptr());
    assert_eq!(generator_next_value(&generator), third.as_ptr());
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_handles_empty_generator_sequence_helper() {
    let generator = generator_sequence_ptr(&[]);
    assert!(generator_next_value(&generator).is_null());
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_next_after_completion_returns_null_repeatedly() {
    let first = ForeignPtr::allocate_payload(58);
    let second = ForeignPtr::allocate_payload(59);
    let generator = generator_sequence_ptr(&[&first, &second]);

    assert_eq!(generator_next_value(&generator), first.as_ptr());
    assert_eq!(generator_next_value(&generator), second.as_ptr());
    assert!(generator_next_value(&generator).is_null());
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_drops_incomplete_generator_sequence_helper() {
    let first = ForeignPtr::allocate_payload(61);
    let second = ForeignPtr::allocate_payload(62);
    let third = ForeignPtr::allocate_payload(63);
    let generator = generator_sequence_ptr(&[&first, &second, &third]);

    assert_eq!(generator_next_value(&generator), first.as_ptr());
    generator_drop_ptr(generator);
}

#[test]
fn link_runtime_integration_next_after_drop_returns_null() {
    let first = ForeignPtr::allocate_payload(64);
    let second = ForeignPtr::allocate_payload(65);
    let generator = generator_sequence_ptr(&[&first, &second]);

    generator_drop_in_place(&generator);
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_double_drop_in_place_is_idempotent() {
    let first = ForeignPtr::allocate_payload(66);
    let second = ForeignPtr::allocate_payload(67);
    let generator = generator_sequence_ptr(&[&first, &second]);

    generator_drop_in_place(&generator);
    generator_drop_in_place(&generator);
    assert!(generator_next_value(&generator).is_null());
}

#[test]
fn link_runtime_integration_generator_panic_helper_exits_with_banner() {
    let output = Command::new(env!("CARGO_BIN_EXE_runtime_link_probe"))
        .arg("generator-panic")
        .output()
        .expect("runtime_link_probe should run");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("PANIC: Runtime Error"));
    assert!(stderr.contains("Message: ffi generator helper panic"));
}
