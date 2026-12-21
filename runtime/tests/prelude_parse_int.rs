// Windows には弱いシンボルの代替がないため、Rust 側の定義をリンクに含める。
#[cfg(windows)]
use reml_runtime as _;

use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;

#[repr(C)]
struct RemlString {
    data: *const c_char,
    length: i64,
}

#[link(name = "reml_runtime", kind = "static")]
extern "C" {
    fn reml_is_ctor_Ok(ptr: *mut c_void) -> bool;
    fn reml_is_ctor_Err(ptr: *mut c_void) -> bool;
    fn reml_ctor_payload_Ok(ptr: *mut c_void) -> *mut c_void;
    fn reml_ctor_payload_Err(ptr: *mut c_void) -> *mut c_void;
    fn reml_unbox_i64(value: *mut c_void) -> i64;
    fn reml_unbox_string(value: *mut c_void) -> RemlString;
    #[link_name = "std_u002Eparse_u002Eparse_i64_v1"]
    fn parse_i64_v1(value: RemlString) -> *mut c_void;
    #[link_name = "std_u002Eparse_u002Eparse_i64"]
    fn parse_i64(value: RemlString, radix: i64) -> *mut c_void;
    #[link_name = "std_u002Eparse_u002Eparse_i64_v2"]
    fn parse_i64_v2(value: RemlString, radix: i64) -> *mut c_void;
    fn inc_ref(ptr: *mut c_void);
    fn dec_ref(ptr: *mut c_void);
}

fn reml_str(text: &str) -> CString {
    CString::new(text).expect("string should not contain NUL")
}

#[test]
fn prelude_parse_int_returns_ok_for_valid_integer() {
    let input = reml_str("42");
    let result = unsafe {
        parse_i64(
            RemlString {
                data: input.as_ptr(),
                length: 2,
            },
            10,
        )
    };

    assert!(unsafe { reml_is_ctor_Ok(result) });
    assert!(!unsafe { reml_is_ctor_Err(result) });

    let payload = unsafe { reml_ctor_payload_Ok(result) };
    assert_eq!(unsafe { reml_unbox_i64(payload) }, 42);

    unsafe {
        inc_ref(result);
        dec_ref(result);
    }
    assert!(unsafe { reml_is_ctor_Ok(result) });
    assert_eq!(unsafe { reml_unbox_i64(reml_ctor_payload_Ok(result)) }, 42);
    unsafe { dec_ref(result) }
}

#[test]
fn prelude_parse_int_returns_err_for_invalid_integer() {
    let input = reml_str("abc");
    let result = unsafe {
        parse_i64(
            RemlString {
                data: input.as_ptr(),
                length: 3,
            },
            10,
        )
    };

    assert!(unsafe { reml_is_ctor_Err(result) });

    let payload = unsafe { reml_ctor_payload_Err(result) };
    #[repr(C)]
    struct RemlRecord {
        field_count: i64,
        values: *mut *mut c_void,
    }
    let error = unsafe { &*(payload.cast::<RemlRecord>()) };
    assert_eq!(error.field_count, 3);
    let fields = unsafe { std::slice::from_raw_parts(error.values, 3) };
    assert_eq!(unsafe { reml_unbox_i64(fields[0]) }, 0);
    assert_eq!(unsafe { reml_unbox_i64(fields[1]) }, i64::from(b'a'));
    let err = unsafe { reml_unbox_string(fields[2]) };
    let message = unsafe { CStr::from_ptr(err.data) }
        .to_str()
        .expect("error should be utf-8");
    assert_eq!(message, "parse_int failed");

    unsafe {
        dec_ref(result);
    }
}

#[test]
fn parse_i64_rejects_empty_overflow_and_embedded_nul_as_owned_errors() {
    for bytes in [
        b"".as_slice(),
        b"9223372036854775808".as_slice(),
        b"42\0junk".as_slice(),
    ] {
        let result = unsafe {
            parse_i64_v1(RemlString {
                data: bytes.as_ptr().cast(),
                length: bytes.len() as i64,
            })
        };
        assert!(!result.is_null());
        assert!(unsafe { reml_is_ctor_Err(result) });
        unsafe { dec_ref(result) };
    }
}

#[test]
fn parse_i64_entry_points_require_radix_and_check_input_and_range() {
    let hex = b"7f";
    for provider in [parse_i64, parse_i64_v2] {
        let ok = unsafe {
            provider(
                RemlString {
                    data: hex.as_ptr().cast(),
                    length: hex.len() as i64,
                },
                16,
            )
        };
        assert!(unsafe { reml_is_ctor_Ok(ok) });
        assert_eq!(unsafe { reml_unbox_i64(reml_ctor_payload_Ok(ok)) }, 127);
        unsafe { dec_ref(ok) };

        for (bytes, radix) in [
            (b"2".as_slice(), 2),
            (b"42\0junk".as_slice(), 10),
            (b"42".as_slice(), 1),
            (b"42".as_slice(), 37),
        ] {
            let result = unsafe {
                provider(
                    RemlString {
                        data: bytes.as_ptr().cast(),
                        length: bytes.len() as i64,
                    },
                    radix,
                )
            };
            assert!(!result.is_null());
            assert!(unsafe { reml_is_ctor_Err(result) });
            unsafe { dec_ref(result) };
        }
    }
}
