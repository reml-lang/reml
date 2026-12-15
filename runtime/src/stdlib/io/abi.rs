//! `std.io` Rust strong ABI facade / contract owner.

use std::ffi::c_void;

/// Canonical Rust provider that takes precedence over the native archive's weak fallback.
#[export_name = "reml_std_io_copy"]
pub extern "C" fn copy(reader: *mut c_void, writer: *mut c_void) -> *mut c_void {
    crate::reml_runtime_io_copy(reader, writer)
}

/// Canonical Rust provider that takes precedence over the native archive's weak fallback.
#[export_name = "reml_std_io_metadata"]
pub extern "C" fn metadata(path: *mut c_void) -> *mut c_void {
    crate::reml_runtime_io_metadata(path)
}

/// 借用した `IoError` のネイティブ配置から、一行の表示文字列を作る。
///
/// # Safety
/// `error` は呼び出し中に有効な、契約順の `IoError` レコードを指すこと。
#[cfg(not(target_family = "wasm"))]
#[no_mangle]
pub unsafe extern "C" fn reml_std_io_format_error_v1(
    error: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let line = unsafe { format_error_line(error) };
    unsafe { crate::runtime_string_to_abi(&line) }
}

/// `IoError` を一行に整形し、末尾改行とともに標準エラーへ書く。
///
/// # Safety
/// `error` は呼び出し中に有効な、契約順の `IoError` レコードを指すこと。
#[cfg(not(target_family = "wasm"))]
#[no_mangle]
pub unsafe extern "C" fn reml_std_io_eprintln_error_v1(error: *mut c_void) -> *mut c_void {
    extern "C" {
        fn reml_std_io_eprintln(text: *mut c_void) -> *mut c_void;
    }

    let line = unsafe { format_error_line(error) };
    unsafe {
        let text = crate::runtime_box_string(&line);
        let result = reml_std_io_eprintln(text);
        crate::dec_ref(text);
        result
    }
}

#[cfg(not(target_family = "wasm"))]
unsafe fn format_error_line(error: *mut c_void) -> String {
    extern "C" {
        fn reml_record_get(record: *mut c_void, index: i64) -> *mut c_void;
    }

    // 契約順の kind, message, path, operation, capability, read_exact_eof を受け取る。
    let text_field = |index| unsafe {
        crate::config_string_from_value(reml_record_get(error, index))
            .ok()
            .flatten()
    };
    let operation = text_field(3);
    let path = text_field(2);
    let message = text_field(1).unwrap_or_default();
    reml_runtime_core::io_error::format_line(operation.as_deref(), path.as_deref(), &message)
}

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.io.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_io;

    #[test]
    fn io_provider_profile_preserves_rust_and_c_providers() {
        assert_eq!(
            generated_v3_io::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "strong_rust")
                .count(),
            20
        );
        assert_eq!(
            generated_v3_io::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "strong_c")
                .count(),
            7
        );
        assert_eq!(
            generated_v3_io::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "weak_c")
                .count(),
            38
        );
    }
}
