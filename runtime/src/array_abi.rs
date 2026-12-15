//! ボックス化した固定長配列の変換と要素の置き換え。

use std::ffi::c_void;

unsafe extern "C" {
    fn reml_array_length(array: *mut c_void) -> i64;
    fn reml_array_get(array: *mut c_void, index: i64) -> *mut c_void;
    fn reml_panic_raise(message: *const u8, length: i64);
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_collections_array_map_v1(
    array: *mut c_void,
    callback: *mut c_void,
) -> *mut c_void {
    let length = unsafe { reml_array_length(array) };
    let mut elements = Vec::new();
    if elements.try_reserve_exact(length as usize).is_err() {
        raise("array allocation failed");
        return std::ptr::null_mut();
    }
    let before = unsafe { crate::reml_panic_generation() };
    for index in 0..length {
        let argument = unsafe { reml_array_get(array, index) };
        let mut args = [argument];
        elements.push(unsafe { crate::reml_call_propagating(callback, 1, args.as_mut_ptr()) });
        if unsafe { crate::reml_panic_generation() } != before {
            break;
        }
    }
    let mapped = if unsafe { crate::reml_panic_generation() } == before {
        unsafe { crate::reml_array_from(length, elements.as_mut_ptr()) }
    } else {
        std::ptr::null_mut()
    };
    for element in elements {
        unsafe { crate::dec_ref(element) };
    }
    mapped
}

/// Updates an exclusive array place while preserving independent copies of its value.
///
/// The slot holds one owning reference. The replacement element is borrowed.
#[no_mangle]
pub unsafe extern "C" fn reml_fixed_array_write_checked_v1(
    slot: *mut *mut c_void,
    index: i64,
    value: *mut c_void,
) {
    let array = unsafe { slot.read() };
    let length = unsafe { reml_array_length(array) };
    if index < 0 || index >= length {
        raise("array index is out of range");
        return;
    }
    if let Some(updated) = unsafe { replacing_element(array, length, index, value) } {
        unsafe {
            slot.write(updated);
            crate::dec_ref(array);
        }
    }
}

/// 二次元配列の選んだ行だけを作り直し、両方の添字を検査してから元の格納先を置き換える。
#[no_mangle]
pub unsafe extern "C" fn reml_fixed_matrix_write_checked_v1(
    slot: *mut *mut c_void,
    row: i64,
    column: i64,
    value: *mut c_void,
) {
    let matrix = unsafe { slot.read() };
    let rows = unsafe { reml_array_length(matrix) };
    if row < 0 || row >= rows {
        raise("array index is out of range");
        return;
    }
    let old_row = unsafe { reml_array_get(matrix, row) };
    let columns = unsafe { reml_array_length(old_row) };
    if column < 0 || column >= columns {
        raise("array index is out of range");
        return;
    }
    let Some(new_row) = (unsafe { replacing_element(old_row, columns, column, value) }) else {
        return;
    };
    let updated = unsafe { replacing_element(matrix, rows, row, new_row) };
    unsafe { crate::dec_ref(new_row) };
    if let Some(updated) = updated {
        unsafe {
            slot.write(updated);
            crate::dec_ref(matrix);
        }
    }
}

unsafe fn replacing_element(
    array: *mut c_void,
    length: i64,
    index: i64,
    value: *mut c_void,
) -> Option<*mut c_void> {
    let mut elements = Vec::new();
    if elements.try_reserve_exact(length as usize).is_err() {
        raise("array allocation failed");
        return None;
    }
    for position in 0..length {
        elements.push(if position == index {
            value
        } else {
            unsafe { reml_array_get(array, position) }
        });
    }
    Some(unsafe { crate::reml_array_from(length, elements.as_mut_ptr()) })
}

fn raise(message: &str) {
    unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) }
}
