//! Windowsの公式資源DLLを版付きネイティブABIに接続する。

use std::ffi::c_void;

use reml_contracts::native_plugin::{STATUS_FAILED, STATUS_OK};

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_open_v1(context: *mut *mut c_void) -> u32 {
    let Some(context) = (unsafe { context.as_mut() }) else {
        return STATUS_FAILED;
    };
    *context = Box::into_raw(Box::new(())).cast();
    STATUS_OK
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_invoke_v1(
    _: *mut c_void,
    _: *const u8,
    _: usize,
    _: *const u8,
    _: usize,
    _: *mut u8,
    _: usize,
    _: *mut usize,
) -> u32 {
    // Processは型付き関数表から呼び出す。
    STATUS_FAILED
}

#[no_mangle]
unsafe extern "C" fn reml_native_plugin_close_v1(context: *mut c_void) -> u32 {
    if context.is_null() {
        return STATUS_FAILED;
    }
    drop(unsafe { Box::from_raw(context.cast::<()>()) });
    STATUS_OK
}
