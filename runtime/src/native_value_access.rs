//! Native record, tuple, and ADT layouts, field borrowing and exclusive replacement, and strict config decoding.
#[cfg(test)]
use super::dec_ref;
use crate::native_value_codec::{config_string_from_value, RemlArray};
use crate::{
    reml_box_i64, reml_field_access, reml_get_type_tag, reml_unbox_bool,
    reml_unbox_i64, REML_TAG_ARRAY, REML_TAG_BOOL, REML_TAG_INT, REML_TAG_RECORD,
};
use std::ffi::{c_void, CString};

pub(crate) unsafe fn p50_errors_record_fields(
    value: *mut c_void,
    expected_fields: usize,
) -> Option<Vec<*mut c_void>> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    if record.field_count != expected_fields as i64 || record.values.is_null() {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(record.values, expected_fields).to_vec() })
}

pub(crate) fn p50_record_field(
    value: *mut c_void,
    index: usize,
    expected_fields: usize,
) -> Option<*mut c_void> {
    unsafe extern "C" {
        fn reml_record_get_checked(
            value: *mut c_void,
            index: usize,
            expected_fields: usize,
            out_field: *mut *mut c_void,
        ) -> bool;
    }
    let mut field = std::ptr::null_mut();
    unsafe { reml_record_get_checked(value, index, expected_fields, &mut field) }.then_some(field)
}

pub(crate) fn net_field_ptr(record: *mut c_void, index: usize) -> *mut c_void {
    if record.is_null() {
        return std::ptr::null_mut();
    }
    let index = CString::new(index.to_string()).unwrap_or_else(|_| CString::new("0").unwrap());
    unsafe { reml_field_access(record, index.as_ptr()) }
}

/// Replaces a field in a uniquely borrowed record for P50's explicit `&mut` ABI.
/// Retains the new field before releasing the old one, leaving the record unchanged on failure.
pub(crate) unsafe fn p50_record_replace_field(
    record: *mut c_void,
    index: usize,
    value: *mut c_void,
) -> bool {
    unsafe extern "C" {
        fn reml_record_replace_field(record: *mut c_void, index: usize, value: *mut c_void)
            -> bool;
    }
    unsafe { reml_record_replace_field(record, index, value) }
}

pub(crate) unsafe fn config_bool_from_value(value: *mut c_void) -> Result<bool, String> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_BOOL {
        return Err("value is not a bool".into());
    }
    Ok(unsafe { reml_unbox_bool(value) })
}

pub(crate) unsafe fn config_i64_from_value(value: *mut c_void) -> Result<i64, String> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
        return Err("value is not an int".into());
    }
    Ok(unsafe { reml_unbox_i64(value) })
}

/// `ProcessId` の値を読む。プロセス番号でない値は、どの操作も断る `-1` にする。
#[cfg(not(target_family = "wasm"))]
pub(crate) unsafe fn process_id_from_value(value: *mut c_void) -> i64 {
    unsafe { config_i64_from_value(value) }.unwrap_or(-1)
}

pub(crate) unsafe fn config_string_array_from_value(
    value: *mut c_void,
) -> Result<Vec<String>, String> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_ARRAY {
        return Err("value is not an array".into());
    }
    let array = unsafe { &*(value as *const RemlArray) };
    unsafe { decode_config_string_items(array) }
}

pub(crate) unsafe fn net_option_i64(value: *mut c_void) -> Option<i64> {
    if value.is_null() {
        return None;
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
        return None;
    }
    Some(unsafe { reml_unbox_i64(value) })
}

pub(crate) unsafe fn net_box_i64(value: i64) -> *mut c_void {
    unsafe { reml_box_i64(value) }
}

#[repr(C)]
pub(crate) struct RemlRecord {
    pub(crate) field_count: i64,
    pub(crate) values: *mut *mut c_void,
}

#[repr(C)]
pub(crate) struct RemlTuple {
    pub(crate) len: i64,
    pub(crate) items: *mut *mut c_void,
}

#[repr(C)]
pub(crate) struct RemlAdt {
    pub(crate) tag: i32,
    pub(crate) payload: *mut c_void,
}

unsafe fn decode_config_string_items(array: &RemlArray) -> Result<Vec<String>, String> {
    let mut items = Vec::with_capacity(array.len.max(0) as usize);
    for index in 0..array.len.max(0) as usize {
        let item = unsafe { *array.items.add(index) };
        let item = unsafe { config_string_from_value(item) }?.ok_or("array item is null")?;
        items.push(item);
    }
    Ok(items)
}

// mem_alloc payloads are aligned to eight bytes. Reject larger type alignment at compile time.
// Leave tag 0 as an allocator-owned opaque payload and use the finalizer for typed destruction.
pub(crate) fn native_typed_payload<T>(value: T) -> *mut c_void {
    extern "C" {
        // Allocate the payload and finalizer together. Rust handles only OOM termination.
        fn reml_private_object_alloc_with_finalizer(
            size: usize,
            finalizer: extern "C" fn(*mut c_void) -> i32,
        ) -> *mut c_void;
    }
    const {
        assert!(std::mem::align_of::<T>() <= 8);
    }
    let payload = unsafe {
        reml_private_object_alloc_with_finalizer(std::mem::size_of::<T>(), drop_typed_payload::<T>)
    }
    .cast::<T>();
    if payload.is_null() {
        std::alloc::handle_alloc_error(std::alloc::Layout::new::<T>());
    }
    unsafe { payload.write(value) };
    payload.cast()
}

extern "C" fn drop_typed_payload<T>(context: *mut c_void) -> i32 {
    unsafe { std::ptr::drop_in_place(context.cast::<T>()) };
    0
}

#[cfg(test)]
mod native_access_boundary_tests {
    use super::*;
    use crate::native_value_codec::{net_string_from_value, runtime_box_string};
    use crate::{
        inc_ref, ok_result, reml_adt_payload, reml_array_from, reml_box_bool, reml_record_from,
    };

    #[test]
    fn native_field_access_oob_aborts() {
        const CHILD: &str = "REML_CMR_NATIVE_FIELD_OOB_CHILD";
        if std::env::var_os(CHILD).is_some() {
            unsafe {
                let mut children = [std::ptr::null_mut()];
                let record = reml_record_from(1, children.as_mut_ptr());
                let _ = net_field_ptr(record, 1);
                dec_ref(record);
            }
            panic!("範囲外fieldが復帰した");
        }
        let module = module_path!().split_once("::").unwrap().1;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("{module}::native_field_access_oob_aborts"),
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stdout.contains("record field index out of bounds")
                || stderr.contains("record field index out of bounds")
        );
    }

    #[test]
    fn record_borrow_and_replacement_preserve_child_ownership() {
        unsafe {
            let old = runtime_box_string("old");
            let mut children = [old, std::ptr::null_mut()];
            let record = reml_record_from(2, children.as_mut_ptr());
            dec_ref(old);
            let fields = p50_errors_record_fields(record, 2).unwrap();
            assert_eq!(fields[0], old);
            assert_eq!(p50_record_field(record, 1, 2), Some(std::ptr::null_mut()));
            assert_eq!(p50_record_field(record, 0, 3), None);
            assert!(p50_errors_record_fields(record, 3).is_none());
            assert_eq!(net_field_ptr(record, 0), old);
            assert!(!p50_record_replace_field(record, 2, old));
            assert!(!p50_record_replace_field(std::ptr::null_mut(), 0, old));
            assert!(p50_record_replace_field(record, 0, old));
            assert_eq!(
                net_string_from_value(net_field_ptr(record, 0)).as_deref(),
                Some("old")
            );
            let replacement = runtime_box_string("new");
            assert!(p50_record_replace_field(record, 0, replacement));
            dec_ref(replacement);
            assert_eq!(
                net_string_from_value(net_field_ptr(record, 0)).as_deref(),
                Some("new")
            );
            assert!(p50_record_replace_field(record, 1, replacement));
            assert!(p50_record_replace_field(record, 0, std::ptr::null_mut()));
            assert!(net_field_ptr(record, 0).is_null());
            assert_eq!(
                net_string_from_value(net_field_ptr(record, 1)).as_deref(),
                Some("new")
            );
            dec_ref(record);
            assert!(net_field_ptr(std::ptr::null_mut(), 0).is_null());
        }
    }

    #[test]
    fn strict_scalar_and_string_collection_decode() {
        unsafe {
            let integer = net_box_i64(-42);
            let boolean = reml_box_bool(1);
            assert_eq!(config_i64_from_value(integer).unwrap(), -42);
            assert_eq!(net_option_i64(integer), Some(-42));
            assert_eq!(net_option_i64(boolean), None);
            assert!(config_bool_from_value(boolean).unwrap());
            assert_eq!(
                config_i64_from_value(boolean).unwrap_err(),
                "value is not an int"
            );
            assert_eq!(
                config_bool_from_value(integer).unwrap_err(),
                "value is not a bool"
            );
            assert!(config_i64_from_value(std::ptr::null_mut()).is_err());
            assert!(config_bool_from_value(std::ptr::null_mut()).is_err());
            assert_eq!(net_option_i64(std::ptr::null_mut()), None);
            let first = runtime_box_string("界");
            let second = runtime_box_string("");
            let mut children = [first, second];
            let array = reml_array_from(2, children.as_mut_ptr());
            dec_ref(first);
            dec_ref(second);
            let decoded = config_string_array_from_value(array).unwrap();
            dec_ref(array);
            assert_eq!(decoded, ["界", ""]);
            let mut children = [std::ptr::null_mut()];
            let array = reml_array_from(1, children.as_mut_ptr());
            assert_eq!(
                config_string_array_from_value(array).unwrap_err(),
                "array item is null"
            );
            dec_ref(array);
            let mut children = [integer];
            let array = reml_array_from(1, children.as_mut_ptr());
            assert_eq!(
                config_string_array_from_value(array).unwrap_err(),
                "value is not a string"
            );
            dec_ref(array);
            assert_eq!(
                config_string_array_from_value(integer).unwrap_err(),
                "value is not an array"
            );
            assert!(config_string_array_from_value(std::ptr::null_mut())
                .unwrap()
                .is_empty());
            let array = reml_array_from(0, std::ptr::null_mut());
            assert!(config_string_array_from_value(array).unwrap().is_empty());
            dec_ref(array);
            dec_ref(integer);
            dec_ref(boolean);
        }
    }

    #[test]
    fn typed_payload_keeps_typed_layout_and_drops_only_after_last_owner() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        struct Probe {
            drops: Arc<AtomicUsize>,
            value: u64,
        }
        impl Drop for Probe {
            fn drop(&mut self) {
                self.drops.fetch_add(1, Ordering::SeqCst);
            }
        }
        for keep_payload in [false, true] {
            for _ in 0..1000 {
                let drops = Arc::new(AtomicUsize::new(0));
                let result = ok_result(native_typed_payload(Probe {
                    drops: drops.clone(),
                    value: 42,
                }));
                let payload = unsafe { reml_adt_payload(result) }.cast::<Probe>();
                assert_eq!(unsafe { crate::reml_get_type_tag(payload.cast()) }, 0);
                assert_eq!(payload as usize % std::mem::align_of::<Probe>(), 0);
                assert_eq!(unsafe { (*payload).value }, 42);
                unsafe {
                    inc_ref(result);
                    dec_ref(result);
                }
                assert_eq!(drops.load(Ordering::SeqCst), 0);
                if keep_payload {
                    unsafe {
                        inc_ref(payload.cast());
                    }
                }
                unsafe {
                    dec_ref(result);
                }
                if keep_payload {
                    assert_eq!(drops.load(Ordering::SeqCst), 0);
                    assert_eq!(unsafe { (*payload).value }, 42);
                    unsafe {
                        dec_ref(payload.cast());
                    }
                }
                assert_eq!(drops.load(Ordering::SeqCst), 1);
            }
        }
    }

    #[test]
    fn inline_and_regular_finalizers_enforce_unique_registration_and_final_release() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        extern "C" {
            fn reml_object_run_finalizer(object: *mut c_void, registered: *mut bool) -> i32;
        }
        struct Probe(Arc<AtomicUsize>);
        impl Drop for Probe {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        extern "C" fn regular(context: *mut c_void) -> i32 {
            unsafe { &*context.cast::<AtomicUsize>() }.fetch_add(1, Ordering::SeqCst);
            23
        }
        let drops = Arc::new(AtomicUsize::new(0));
        let inline = native_typed_payload(Probe(drops.clone()));
        let separate = unsafe { crate::mem_alloc(8) };
        let context = Arc::as_ptr(&drops).cast_mut().cast();
        unsafe {
            assert!(crate::reml_object_register_finalizer(
                separate, context, regular
            ));
            assert!(!crate::reml_object_register_finalizer(
                inline, context, regular
            ));
            assert!(!crate::reml_object_register_finalizer(
                separate, context, regular
            ));
            let mut registered = false;
            assert_eq!(reml_object_run_finalizer(inline, &mut registered), 0);
            assert!(registered);
            assert_eq!(drops.load(Ordering::SeqCst), 1);
            assert_eq!(reml_object_run_finalizer(inline, &mut registered), 0);
            assert!(!registered);
            assert_eq!(reml_object_run_finalizer(separate, &mut registered), 23);
            assert!(registered);
            assert_eq!(drops.load(Ordering::SeqCst), 2);
            dec_ref(inline);
            dec_ref(separate);
            assert_eq!(drops.load(Ordering::SeqCst), 2);
        }
    }

    #[test]
    fn inline_callback_reenters_registry_and_releases_256_levels_with_fixed_stack() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        struct Probe {
            depth: u16,
            drops: Arc<AtomicUsize>,
        }
        impl Drop for Probe {
            fn drop(&mut self) {
                self.drops.fetch_add(1, Ordering::SeqCst);
                if self.depth != 0 {
                    let child = native_typed_payload(Self {
                        depth: self.depth - 1,
                        drops: self.drops.clone(),
                    });
                    unsafe { dec_ref(child) };
                }
            }
        }
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let drops = Arc::new(AtomicUsize::new(0));
                let value = native_typed_payload(Probe {
                    depth: 256,
                    drops: drops.clone(),
                });
                unsafe { dec_ref(value) };
                assert_eq!(drops.load(Ordering::SeqCst), 257);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
