//! Native record, tuple, and ADT layouts, field borrowing and exclusive replacement, and strict config decoding.
use crate::native_value_codec::{config_string_from_value, RemlArray};
use crate::{
    dec_ref, inc_ref, reml_box_i64, reml_field_access, reml_get_type_tag, reml_unbox_bool,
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
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    (record.field_count == expected_fields as i64 && !record.values.is_null())
        .then(|| unsafe { *record.values.add(index) })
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
    let Some(slot) = (unsafe { mutable_record_slot(record, index) }) else {
        return false;
    };
    if !value.is_null() {
        unsafe { inc_ref(value) };
    }
    let previous = unsafe { *slot };
    unsafe { *slot = value };
    if !previous.is_null() {
        unsafe { dec_ref(previous) };
    }
    true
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

unsafe fn mutable_record_slot(record: *mut c_void, index: usize) -> Option<*mut *mut c_void> {
    if record.is_null() || unsafe { reml_get_type_tag(record) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &mut *(record as *mut RemlRecord) };
    if record.field_count < 0 || index >= record.field_count as usize || record.values.is_null() {
        return None;
    }
    Some(unsafe { record.values.add(index) })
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
    use crate::{reml_array_from, reml_box_bool, reml_record_from};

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
}
