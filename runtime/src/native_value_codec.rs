//! Borrowed decoding of native strings and bytes, and owned buffer creation.
//! Public ABI types remain at the crate root. Array headers and buffer registration are implemented here.
use crate::native_value_access::net_field_ptr;
use crate::{
    abi, mem_alloc, reml_box_string, reml_get_type_tag, reml_string_register_owned_data,
    reml_string_release, reml_unbox_i64, reml_unbox_string, RuntimeAbiString, REML_TAG_INT,
    REML_TAG_RECORD, REML_TAG_STRING,
};
use std::ffi::c_void;

pub(crate) fn runtime_abi_string_from_abi(value: RuntimeAbiString) -> Option<String> {
    let input = abi::AbiStrInput::new(value.data.cast(), value.length);
    unsafe { input.decode_utf8_lossy() }
        .ok()
        .filter(|text| !text.is_empty())
        .map(|text| text.into_owned())
}

pub(crate) fn runtime_abi_string_from_abi_allow_empty(value: RuntimeAbiString) -> Option<String> {
    let input = abi::AbiStrInput::new(value.data.cast(), value.length);
    unsafe { input.decode_utf8_lossy() }
        .ok()
        .map(|text| text.into_owned())
}

pub(crate) unsafe fn runtime_box_string(value: &str) -> *mut c_void {
    unsafe { box_owned_bytes(value.as_bytes()) }
}

pub(crate) unsafe fn config_string_from_value(
    value: *mut c_void,
) -> Result<Option<String>, String> {
    if value.is_null() {
        return Ok(None);
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_STRING => {
            let raw = unsafe { reml_unbox_string(value) };
            Ok(Some(unsafe { runtime_string_from_abi(raw) }))
        }
        _ => Err("value is not a string".into()),
    }
}

pub(crate) unsafe fn net_string_from_value(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_STRING => {
            let raw = unsafe { reml_unbox_string(value) };
            Some(unsafe { runtime_string_from_abi(raw) })
        }
        REML_TAG_RECORD => unsafe { net_string_from_value(net_field_ptr(value, 0)) },
        _ => None,
    }
}

pub(crate) unsafe fn net_bytes_from_value(value: *mut c_void) -> Result<Vec<u8>, String> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_STRING => {
            let raw = unsafe { reml_unbox_string(value) };
            if raw.data.is_null() || raw.length <= 0 {
                Ok(Vec::new())
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(raw.data, raw.length as usize) };
                Ok(bytes.to_vec())
            }
        }
        11 => unsafe { decode_byte_array(value.cast()) },
        _ => Err("bytes must be String or Array<i64>".into()),
    }
}

enum BorrowedBytes<'a> {
    Contiguous(&'a [u8]),
    Boxed(&'a [*mut c_void]),
}

impl BorrowedBytes<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Contiguous(bytes) => bytes.len(),
            Self::Boxed(bytes) => bytes.len(),
        }
    }

    fn get(&self, index: usize) -> Option<u8> {
        match self {
            Self::Contiguous(bytes) => bytes.get(index).copied(),
            Self::Boxed(bytes) => unsafe { decode_byte_item(*bytes.get(index)?) }.ok(),
        }
    }
}

pub(crate) unsafe fn compare_bytes_values(
    left: *mut c_void,
    right: *mut c_void,
) -> Option<std::cmp::Ordering> {
    let left = unsafe { borrowed_bytes(left) }?;
    let right = unsafe { borrowed_bytes(right) }?;
    if let (BorrowedBytes::Contiguous(left), BorrowedBytes::Contiguous(right)) = (&left, &right) {
        return Some(left.cmp(right));
    }
    for index in 0..left.len().min(right.len()) {
        let order = left.get(index)?.cmp(&right.get(index)?);
        if !order.is_eq() {
            return Some(order);
        }
    }
    Some(left.len().cmp(&right.len()))
}

/// 内容を写さずに `bytes` の要素を読む。
pub(crate) unsafe fn bytes_len(value: *mut c_void) -> i64 {
    unsafe { borrowed_bytes(value) }.map_or(0, |bytes| bytes.len() as i64)
}

pub(crate) unsafe fn read_bytes<T>(
    value: *mut c_void,
    read: impl FnOnce(&dyn Fn(usize) -> Option<u8>) -> Option<T>,
) -> Option<T> {
    let bytes = unsafe { borrowed_bytes(value) }?;
    read(&|index| bytes.get(index))
}

unsafe fn borrowed_bytes<'a>(value: *mut c_void) -> Option<BorrowedBytes<'a>> {
    if value.is_null() {
        return Some(BorrowedBytes::Contiguous(&[]));
    }
    match unsafe { reml_get_type_tag(value) } {
        REML_TAG_STRING => {
            let raw = unsafe { reml_unbox_string(value) };
            let len = usize::try_from(raw.length).ok()?;
            if len == 0 {
                Some(BorrowedBytes::Contiguous(&[]))
            } else if raw.data.is_null() {
                None
            } else {
                Some(BorrowedBytes::Contiguous(unsafe {
                    std::slice::from_raw_parts(raw.data, len)
                }))
            }
        }
        crate::REML_TAG_ARRAY => {
            let array = unsafe { &*value.cast::<RemlArray>() };
            let len = usize::try_from(array.len).ok()?;
            if len == 0 {
                Some(BorrowedBytes::Boxed(&[]))
            } else if array.items.is_null() {
                None
            } else {
                Some(BorrowedBytes::Boxed(unsafe {
                    std::slice::from_raw_parts(array.items, len)
                }))
            }
        }
        _ => None,
    }
}

/// Compares immutable Bytes without changing either representation or allocating.
#[no_mangle]
pub unsafe extern "C" fn reml_bytes_equals_v1(left: *mut c_void, right: *mut c_void) -> bool {
    let (Some(left), Some(right)) = (
        (unsafe { borrowed_bytes(left) }),
        (unsafe { borrowed_bytes(right) }),
    ) else {
        return false;
    };
    if let (BorrowedBytes::Contiguous(left), BorrowedBytes::Contiguous(right)) = (&left, &right) {
        return left == right;
    }
    left.len() == right.len()
        && (0..left.len()).all(|index| {
            left.get(index)
                .is_some_and(|byte| right.get(index) == Some(byte))
        })
}

pub(crate) unsafe fn net_box_string(value: &str) -> *mut c_void {
    unsafe { box_owned_bytes(value.as_bytes()) }
}

pub(crate) unsafe fn net_box_bytes(bytes: &[u8]) -> *mut c_void {
    unsafe { box_owned_bytes(bytes) }
}

pub(crate) unsafe fn runtime_string_from_abi(value: crate::parse::ffi::reml_string_t) -> String {
    if value.data.is_null() || value.length <= 0 {
        return String::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(value.data, value.length as usize) };
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) unsafe fn runtime_release_string_abi(value: crate::parse::ffi::reml_string_t) {
    unsafe { reml_string_release(value) };
}

pub(crate) unsafe fn runtime_string_to_abi(value: &str) -> crate::parse::ffi::reml_string_t {
    if value.is_empty() {
        return crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
    }
    let data = unsafe { allocate_registered_bytes(value.as_bytes()) };
    if data.is_null() {
        return crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
    }
    crate::parse::ffi::reml_string_t {
        data,
        length: value.len() as i64,
    }
}

#[repr(C)]
pub(crate) struct RemlArray {
    pub(crate) len: i64,
    pub(crate) items: *mut *mut c_void,
}
// This function allocates, copies, and registers nonempty buffers. The ABI or Box owns the returned data.
unsafe fn allocate_registered_bytes(bytes: &[u8]) -> *mut u8 {
    let data = unsafe { mem_alloc(bytes.len()) as *mut u8 };
    if data.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len()) };
    unsafe { reml_string_register_owned_data(data.cast()) };
    data
}

pub(crate) unsafe fn box_owned_bytes(bytes: &[u8]) -> *mut c_void {
    if bytes.is_empty() {
        return unsafe {
            reml_box_string(crate::parse::ffi::reml_string_t {
                data: std::ptr::null(),
                length: 0,
            })
        };
    }
    let data = unsafe { allocate_registered_bytes(bytes) };
    if data.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        reml_box_string(crate::parse::ffi::reml_string_t {
            data,
            length: bytes.len() as i64,
        })
    }
}

// Keep the header and output Vec in one scope while borrowing the children.
unsafe fn decode_byte_array(array: *mut RemlArray) -> Result<Vec<u8>, String> {
    let Some(array) = (unsafe { array.as_ref() }) else {
        return Err("bytes array is invalid".into());
    };
    let len = usize::try_from(array.len).map_err(|_| String::from("bytes array is invalid"))?;
    if len != 0 && array.items.is_null() {
        return Err("bytes array is invalid".into());
    }
    let mut out = Vec::with_capacity(len);
    for index in 0..len {
        let item = unsafe { *array.items.add(index) };
        out.push(unsafe { decode_byte_item(item) }?);
    }
    Ok(out)
}

unsafe fn decode_byte_item(item: *mut c_void) -> Result<u8, String> {
    if item.is_null() || unsafe { reml_get_type_tag(item) } != REML_TAG_INT {
        return Err("bytes array contains non-integer".into());
    }
    let byte = unsafe { reml_unbox_i64(item) };
    if !(0..=255).contains(&byte) {
        return Err("bytes array contains value out of range".into());
    }
    Ok(byte as u8)
}

#[cfg(test)]
mod native_codec_boundary_tests {
    use super::*;
    use crate::{dec_ref, reml_array_from, reml_box_i64, reml_record_from};

    #[test]
    fn raw_bytes_owned_box_and_lossy_text_policies() {
        unsafe {
            let bytes = vec![b'a', 0, 0xff, b'z'];
            let boxed = net_box_bytes(&bytes);
            drop(bytes);
            assert_eq!(net_bytes_from_value(boxed).unwrap(), [b'a', 0, 0xff, b'z']);
            assert_eq!(net_string_from_value(boxed).unwrap(), "a\0�z");
            assert_eq!(config_string_from_value(boxed).unwrap().unwrap(), "a\0�z");
            let mut fields = [boxed];
            let record = reml_record_from(1, fields.as_mut_ptr());
            dec_ref(boxed);
            assert_eq!(net_string_from_value(record).unwrap(), "a\0�z");
            assert_eq!(
                config_string_from_value(record).unwrap_err(),
                "value is not a string"
            );
            dec_ref(record);
            assert!(net_string_from_value(std::ptr::null_mut()).is_none());
            assert_eq!(
                config_string_from_value(std::ptr::null_mut()).unwrap(),
                None
            );
            assert!(net_bytes_from_value(std::ptr::null_mut())
                .unwrap()
                .is_empty());
            for make in [runtime_box_string, net_box_string] {
                let source = String::from("界\0🙂");
                let value = make(&source);
                drop(source);
                assert_eq!(net_string_from_value(value).unwrap(), "界\0🙂");
                dec_ref(value);
                let empty = make("");
                assert_eq!(net_string_from_value(empty).unwrap(), "");
                dec_ref(empty);
            }
            let mut invalid = [0xff, b'x'];
            let value = RuntimeAbiString {
                data: invalid.as_mut_ptr().cast(),
                length: 2,
            };
            assert_eq!(runtime_abi_string_from_abi(value).as_deref(), Some("�x"));
            assert_eq!(
                runtime_abi_string_from_abi_allow_empty(value).as_deref(),
                Some("�x")
            );
            let empty = RuntimeAbiString {
                data: std::ptr::null(),
                length: 0,
            };
            assert_eq!(runtime_abi_string_from_abi(empty), None);
            assert_eq!(
                runtime_abi_string_from_abi_allow_empty(empty).as_deref(),
                Some("")
            );
        }
    }

    #[test]
    fn byte_array_rejections_and_borrowed_children() {
        unsafe {
            for (numbers, expected) in [
                (vec![0, 255, 7], Ok(vec![0, 255, 7])),
                (vec![-1], Err("bytes array contains value out of range")),
                (vec![256], Err("bytes array contains value out of range")),
            ] {
                let mut children: Vec<_> = numbers.into_iter().map(|v| reml_box_i64(v)).collect();
                let array = reml_array_from(children.len() as i64, children.as_mut_ptr());
                for child in children {
                    dec_ref(child);
                }
                assert_eq!(net_bytes_from_value(array), expected.map_err(String::from));
                dec_ref(array);
            }
            let text = net_box_string("0");
            let mut children = [text];
            let array = reml_array_from(1, children.as_mut_ptr());
            dec_ref(text);
            assert_eq!(
                net_bytes_from_value(array).unwrap_err(),
                "bytes array contains non-integer"
            );
            dec_ref(array);
            let mut children = [std::ptr::null_mut()];
            let array = reml_array_from(1, children.as_mut_ptr());
            assert_eq!(
                net_bytes_from_value(array).unwrap_err(),
                "bytes array contains non-integer"
            );
            dec_ref(array);
            let empty = reml_array_from(0, std::ptr::null_mut());
            assert!(net_bytes_from_value(empty).unwrap().is_empty());
            dec_ref(empty);
            let integer = reml_box_i64(3);
            assert_eq!(
                net_bytes_from_value(integer).unwrap_err(),
                "bytes must be String or Array<i64>"
            );
            dec_ref(integer);
        }
    }

    #[test]
    fn raw_abi_buffer_has_independent_owned_lifetime() {
        unsafe {
            let source = String::from("a\0界🙂");
            let encoded = runtime_string_to_abi(&source);
            assert!(!encoded.data.is_null());
            assert_eq!(encoded.length, source.len() as i64);
            assert_ne!(encoded.data, source.as_ptr());
            drop(source);
            assert_eq!(runtime_string_from_abi(encoded), "a\0界🙂");
            runtime_release_string_abi(encoded);
            let empty = runtime_string_to_abi("");
            assert!(empty.data.is_null());
            assert_eq!(empty.length, 0);
            runtime_release_string_abi(empty);
            let invalid = crate::parse::ffi::reml_string_t {
                data: std::ptr::null(),
                length: 5,
            };
            assert_eq!(runtime_string_from_abi(invalid), "");
            let negative = crate::parse::ffi::reml_string_t {
                data: b"x".as_ptr(),
                length: -1,
            };
            assert_eq!(runtime_string_from_abi(negative), "");
        }
    }
}
/// LLVM の `&int[]` が参照する記述子。呼び出し中だけ要素を読み取る。
#[repr(C)]
pub(crate) struct BorrowedIntSlice {
    pub(crate) length: i64,
    pub(crate) data: *const i64,
}

impl BorrowedIntSlice {
    /// `value` は有効な記述子を指し、要素は返した借用の間読み取り可能でなければならない。
    pub(crate) unsafe fn read<'a>(value: *const std::ffi::c_void) -> Option<&'a [i64]> {
        let slice = unsafe { value.cast::<Self>().as_ref() }?;
        let length = usize::try_from(slice.length).ok()?;
        if length == 0 {
            return Some(&[]);
        }
        if slice.data.is_null() || std::alloc::Layout::array::<i64>(length).is_err() {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(slice.data, length) })
    }
}
