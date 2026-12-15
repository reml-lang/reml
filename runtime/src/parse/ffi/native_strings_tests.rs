//! Compares native string decoding, buffer allocation, registration, and release with the original implementation.
use super::*;
fn before_string_from_ptr(ptr: *const reml_string_t) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // MIR and LLVM may pass an unaligned pointer.
    // Read the value unaligned without creating a reference.
    let value = unsafe { std::ptr::read_unaligned(ptr) };
    let input = AbiStrInput::new(value.data, value.length);
    unsafe { input.decode_utf8_lossy() }
        .map(|text| text.into_owned())
        .unwrap_or_default()
}

fn before_string_from_ptr_checked(ptr: *const reml_string_t) -> Result<String, ()> {
    if ptr.is_null() {
        return Err(());
    }
    let value = unsafe { std::ptr::read_unaligned(ptr) };
    let input = AbiStrInput::new(value.data, value.length);
    unsafe { input.decode_utf8() }
        .map(str::to_owned)
        .map_err(|_| ())
}

fn before_box_string_from_str(value: &str) -> ParseValue {
    if value.is_empty() {
        let empty = reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
        return ParseValue(unsafe { reml_box_string(empty) });
    }
    let ptr = unsafe { mem_alloc(value.len()) as *mut u8 };
    if ptr.is_null() {
        return ParseValue(std::ptr::null_mut());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), ptr, value.len());
        reml_string_register_owned_data(ptr.cast());
    }
    let raw = reml_string_t {
        data: ptr as *const u8,
        length: value.len() as i64,
    };
    ParseValue(unsafe { reml_box_string(raw) })
}

fn before_string_value_from_str(value: &str) -> reml_string_t {
    if value.is_empty() {
        return reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
    }
    let ptr = unsafe { mem_alloc(value.len()) as *mut u8 };
    if ptr.is_null() {
        return reml_string_t {
            data: std::ptr::null(),
            length: -1,
        };
    }
    unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), ptr, value.len());
        reml_string_register_owned_data(ptr.cast());
    }
    reml_string_t {
        data: ptr,
        length: value.len() as i64,
    }
}

pub extern "C" fn before_reml_parse_string_release(value: reml_string_t) -> bool {
    unsafe { reml_string_release_checked(value) }
}

fn before_string_from_value(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let tag = unsafe { reml_get_type_tag(value) };
    if tag != REML_TAG_STRING {
        return None;
    }
    let raw = unsafe { reml_unbox_string(value) };
    let input = AbiStrInput::new(raw.data, raw.length);
    unsafe { input.decode_utf8_lossy() }
        .ok()
        .map(|text| text.into_owned())
}
use super::super::{dec_ref, reml_box_bool};
fn arg(s: &str) -> reml_string_t {
    reml_string_t {
        data: s.as_ptr(),
        length: s.len() as i64,
    }
}
#[test]
fn borrowed_string_carriers_preserve_lossy_strict_alignment_and_length_rules() {
    let bad = [0xff, 0xfe];
    let invalid_utf8 = reml_string_t {
        data: bad.as_ptr(),
        length: 2,
    };
    let negative = reml_string_t {
        data: std::ptr::dangling(),
        length: -1,
    };
    let absent = reml_string_t {
        data: std::ptr::null(),
        length: 1,
    };
    let empty = reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    let valid = arg("あ\0é\r\n");
    let mut storage = vec![0u8; std::mem::size_of::<reml_string_t>() + 1];
    unsafe {
        std::ptr::copy_nonoverlapping(
            (&valid as *const reml_string_t).cast::<u8>(),
            storage.as_mut_ptr().add(1),
            std::mem::size_of::<reml_string_t>(),
        );
    }
    let unaligned = unsafe { storage.as_ptr().add(1).cast::<reml_string_t>() };
    for input in [
        std::ptr::null(),
        &empty,
        &valid,
        &invalid_utf8,
        &negative,
        &absent,
        unaligned,
    ] {
        assert_eq!(before_string_from_ptr(input), string_from_ptr(input));
        assert_eq!(
            before_string_from_ptr_checked(input),
            string_from_ptr_checked(input)
        );
    }
    assert!(string_from_ptr_checked(&invalid_utf8).is_err());
    assert_eq!(string_from_ptr(&invalid_utf8), "��");
}
#[test]
fn owned_buffers_and_boxed_strings_handle_empty_utf8_nul_and_large_inputs() {
    for text in [
        String::new(),
        "ascii".into(),
        "あ\0é\n".into(),
        "あ".repeat(65536),
    ] {
        let raws = [
            before_string_value_from_str(&text),
            string_value_from_str(&text),
        ];
        let values = [
            before_box_string_from_str(&text),
            box_string_from_str(&text),
        ];
        let expected = text.clone();
        drop(text);
        for raw in raws {
            assert_eq!(string_from_ptr(&raw), expected);
            assert_eq!(before_string_from_ptr_checked(&raw), Ok(expected.clone()));
        }
        for value in values {
            assert_eq!(
                before_string_from_value(value.ptr()),
                Some(expected.clone())
            );
            assert_eq!(string_from_value(value.ptr()), Some(expected.clone()));
            unsafe { dec_ref(value.ptr()) };
        }
        let before_release = before_reml_parse_string_release(raws[0]);
        let after_release = reml_parse_string_release(raws[1]);
        assert_eq!(before_release, after_release);
        assert_eq!(
            before_reml_parse_string_release(raws[0]),
            reml_parse_string_release(raws[1])
        );
    }
}
#[test]
fn native_strings_preserve_tags_borrowed_bytes_and_missing_carriers() {
    let invalid = unsafe { reml_box_bool(1) };
    assert_eq!(before_string_from_value(invalid), None);
    assert_eq!(string_from_value(invalid), None);
    unsafe { dec_ref(invalid) };
    assert_eq!(before_string_from_value(std::ptr::null_mut()), None);
    assert_eq!(string_from_value(std::ptr::null_mut()), None);
    let bytes = [0xff, 0];
    let carrier = reml_string_t {
        data: bytes.as_ptr(),
        length: 2,
    };
    let boxed = unsafe { reml_box_string(carrier) };
    assert_eq!(before_string_from_value(boxed), string_from_value(boxed));
    assert_eq!(string_from_value(boxed), Some("�\0".to_owned()));
    unsafe { dec_ref(boxed) };
    let missing = reml_string_t {
        data: std::ptr::null(),
        length: 1,
    };
    let boxed = unsafe { reml_box_string(missing) };
    assert_eq!(before_string_from_value(boxed), string_from_value(boxed));
    assert_eq!(string_from_value(boxed), None);
    unsafe { dec_ref(boxed) };
}
#[test]
fn string_release_rejects_borrowed_carriers_and_invalid_lengths() {
    for raw in [
        arg("borrowed"),
        reml_string_t {
            data: std::ptr::null(),
            length: 0,
        },
        reml_string_t {
            data: std::ptr::dangling(),
            length: -1,
        },
    ] {
        assert_eq!(
            before_reml_parse_string_release(raw),
            reml_parse_string_release(raw)
        );
    }
}
