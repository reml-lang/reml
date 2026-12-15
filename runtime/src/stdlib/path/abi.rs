//! `std.path` generated ABI ownership boundary.

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.path.")
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_path_exists_v2"]
pub extern "C" fn exists(path: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
    use crate::stdlib::io::rooted::{check_provider, outcome, read_path};

    let result = (|| {
        let text = unsafe { read_path(path) }?;
        check_provider()?;
        let present = std::fs::exists(text)?;
        Ok(unsafe { crate::reml_box_bool(u8::from(present)) })
    })();
    outcome(result, "exists", path)
}

#[cfg(not(target_family = "wasm"))]
mod relative {
    use crate::parse::ffi::reml_string_t;
    use crate::{
        dec_ref, reml_adt_new, reml_result_err_payload, reml_unbox_string, runtime_box_string,
        runtime_owned_record,
    };
    use reml_runtime_core::path::{relative_path, EffectiveStyle};
    use std::{ffi::c_void, ptr::null_mut};

    unsafe extern "C" {
        fn reml_path_effective_style(value: *mut c_void) -> u32;
        fn reml_std_path_parse_with_style(text: reml_string_t, style: *mut c_void) -> *mut c_void;
    }

    /// 呼出し元が所有するPathを借用する。
    unsafe fn path_parts<'a>(
        value: *mut c_void,
    ) -> Result<(&'a str, EffectiveStyle), &'static str> {
        let style = match unsafe { reml_path_effective_style(value) } {
            1 => EffectiveStyle::Posix,
            2 => EffectiveStyle::Windows,
            _ => return Err("relative_to requires Path values"),
        };
        let raw = unsafe { reml_unbox_string(value) };
        let length = usize::try_from(raw.length).map_err(|_| "invalid Path length")?;
        let text = if length == 0 {
            ""
        } else if raw.data.is_null() || length > isize::MAX as usize {
            return Err("invalid Path text");
        } else {
            std::str::from_utf8(unsafe { std::slice::from_raw_parts(raw.data, length) })
                .map_err(|_| "Path text is not UTF-8")?
        };
        Ok((text, style))
    }

    fn path_error(tag: i32, message: &str, path: &str) -> *mut c_void {
        unsafe {
            let kind = reml_adt_new(tag, null_mut());
            let message = runtime_box_string(message);
            let path = if path.is_empty() {
                null_mut()
            } else {
                runtime_box_string(path)
            };
            let record = runtime_owned_record(vec![kind, message, path]);
            reml_result_err_payload(record)
        }
    }

    #[export_name = "reml_std_path_relative_to"]
    pub extern "C" fn reml_runtime_path_relative_to(
        base: *mut c_void,
        target: *mut c_void,
    ) -> *mut c_void {
        let base = match unsafe { path_parts(base) } {
            Ok(base) => base,
            Err(message) => return path_error(2, message, ""),
        };
        let target = match unsafe { path_parts(target) } {
            Ok(target) => target,
            Err(message) => return path_error(2, message, ""),
        };
        match relative_path(base, target) {
            Ok(relative) => unsafe {
                let style = reml_adt_new(
                    match base.1 {
                        EffectiveStyle::Posix => 1,
                        EffectiveStyle::Windows => 2,
                    },
                    null_mut(),
                );
                let result = reml_std_path_parse_with_style(
                    reml_string_t {
                        data: relative.as_ptr(),
                        length: relative.len() as i64,
                    },
                    style,
                );
                dec_ref(style);
                result
            },
            Err((error, path)) => {
                let (_, tag, message) = error.diagnostic();
                path_error(tag, message, path)
            }
        }
    }
}
