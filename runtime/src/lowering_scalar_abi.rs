//! Checked integer traps and a raw string concatenation ABI for LLVM lowering.
//! The C runtime (`checked_arithmetic.c` and `string_concat_parts.c`) provides the exported ABI symbols.
use std::ffi::c_void;

unsafe extern "C" {
    fn reml_int_add_checked(left: i64, right: i64) -> i64;
    fn reml_int_sub_checked(left: i64, right: i64) -> i64;
    fn reml_int_mul_checked(left: i64, right: i64) -> i64;
    fn reml_int_div_checked(left: i64, right: i64) -> i64;
    fn reml_int_rem_checked(left: i64, right: i64) -> i64;
    fn reml_str_concat_parts(
        left_data: *const u8,
        left_length: i64,
        right_data: *const u8,
        right_length: i64,
        out_length: *mut i64,
    ) -> *mut c_void;
}

/// Checked signed addition for LLVM lowering. Overflow traps.
pub fn runtime_int_add_checked(left: i64, right: i64) -> i64 {
    unsafe { reml_int_add_checked(left, right) }
}

/// Checked signed subtraction for LLVM lowering. Overflow traps.
pub fn runtime_int_sub_checked(left: i64, right: i64) -> i64 {
    unsafe { reml_int_sub_checked(left, right) }
}

/// Checked signed multiplication for LLVM lowering. Overflow traps.
pub fn runtime_int_mul_checked(left: i64, right: i64) -> i64 {
    unsafe { reml_int_mul_checked(left, right) }
}

/// Checked signed division for LLVM lowering, with the same trap conditions as the C and Wasm runtimes.
pub fn runtime_int_div_checked(left: i64, right: i64) -> i64 {
    unsafe { reml_int_div_checked(left, right) }
}

/// Checked signed remainder for LLVM lowering, with the same trap conditions as the C and Wasm runtimes.
pub fn runtime_int_rem_checked(left: i64, right: i64) -> i64 {
    unsafe { reml_int_rem_checked(left, right) }
}

/// Callback-free string concatenation ABI for LLVM lowering.
///
/// # Safety
///
/// For each positive input length, the corresponding `left_data` or `right_data` pointer
/// must be readable for `left_length` or `right_length` bytes. Lengths must be nonnegative.
/// `out_length` must point to a writable `i64`. The runtime allocator owns the returned
/// buffer, so free it through the same runtime's release ABI.
pub unsafe fn runtime_str_concat_parts(
    left_data: *const u8,
    left_length: i64,
    right_data: *const u8,
    right_length: i64,
    out_length: *mut i64,
) -> *mut c_void {
    unsafe {
        reml_str_concat_parts(
            left_data,
            left_length,
            right_data,
            right_length,
            out_length,
        )
    }
}

#[cfg(test)]
mod lowering_scalar_boundary_tests {
    use super::*;

    unsafe extern "C" {
        fn mem_free(pointer: *mut std::ffi::c_void);
    }

    #[test]
    fn concat_preserves_bytes_nul_termination_and_raw_allocator_ownership() {
        unsafe {
            for (left, right) in [
                (&b"a\0"[..], &b"\xffz"[..]),
                (&b""[..], &b""[..]),
                ("界".as_bytes(), "🙂".as_bytes()),
            ] {
                let left = left.to_vec();
                let right = right.to_vec();
                let expected = [left.as_slice(), right.as_slice()].concat();
                let mut length: i64 = -1;
                let data = runtime_str_concat_parts(
                    left.as_ptr(),
                    left.len() as i64,
                    right.as_ptr(),
                    right.len() as i64,
                    &mut length,
                );
                drop(left);
                drop(right);
                assert!(!data.is_null());
                assert_eq!(length, expected.len() as i64);
                assert_eq!(
                    std::slice::from_raw_parts(data.cast::<u8>(), expected.len()),
                    expected
                );
                assert_eq!(*data.cast::<u8>().add(expected.len()), 0);
                mem_free(data);
            }
            let mut length: i64 = -1;
            let data =
                runtime_str_concat_parts(std::ptr::null(), 0, std::ptr::null(), 0, &mut length);
            assert!(!data.is_null());
            assert_eq!(length, 0);
            assert_eq!(*data.cast::<u8>(), 0);
            mem_free(data);
        }
    }

    #[test]
    #[cfg(unix)]
    fn overflow_zero_division_and_concat_rejection_abort_in_child() {
        use std::os::unix::process::ExitStatusExt;
        const CHILD: &str = "REML_CMR_LOWERING_SCALAR_ABORT_CHILD";
        if let Some(case) = std::env::var_os(CHILD) {
            match case.to_str().unwrap() {
                "add" => {
                    runtime_int_add_checked(i64::MAX, 1);
                }
                "sub" => {
                    runtime_int_sub_checked(i64::MIN, 1);
                }
                "mul" => {
                    runtime_int_mul_checked(i64::MAX, 2);
                }
                "div_zero" => {
                    runtime_int_div_checked(1, 0);
                }
                "div_overflow" => {
                    runtime_int_div_checked(i64::MIN, -1);
                }
                "rem_zero" => {
                    runtime_int_rem_checked(1, 0);
                }
                "rem_overflow" => {
                    runtime_int_rem_checked(i64::MIN, -1);
                }
                case => unsafe {
                    let mut length: i64 = -1;
                    let (left_length, right_length, output) = match case {
                        "concat_negative" => (-1, 0, &mut length as *mut i64),
                        "concat_overflow" => (i64::MAX, 1, &mut length as *mut i64),
                        "concat_output_null" => (0, 0, std::ptr::null_mut()),
                        "concat_input_null" => (1, 0, &mut length as *mut i64),
                        _ => panic!("未知のchild case"),
                    };
                    runtime_str_concat_parts(
                        std::ptr::null(),
                        left_length,
                        std::ptr::null(),
                        right_length,
                        output,
                    );
                },
            }
            panic!("trap条件が復帰した");
        }
        let module = module_path!().split_once("::").unwrap().1;
        for case in [
            "add",
            "sub",
            "mul",
            "div_zero",
            "div_overflow",
            "rem_zero",
            "rem_overflow",
            "concat_negative",
            "concat_overflow",
            "concat_output_null",
            "concat_input_null",
        ] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    &format!(
                        "{module}::overflow_zero_division_and_concat_rejection_abort_in_child"
                    ),
                    "--nocapture",
                ])
                .env(CHILD, case)
                .output()
                .unwrap();
            assert_eq!(
                output.status.signal(),
                Some(6),
                "{case}: {:?}",
                output.status
            );
        }
    }
}
