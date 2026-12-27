//! Materializes a C array for the duration of a static C call.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use reml_mir::c_scalar::CScalarType;

use super::{raise_ffi_borrow_panic, register_raw_handle, RawMemoryScopeV1};

extern "C" {
    fn reml_array_get(array: *mut c_void, index: i64) -> *mut c_void;
}

#[derive(Debug)]
pub(super) struct ArrayStorage {
    words: Vec<u64>,
    bytes: usize,
    scalar: CScalarType,
    writable: bool,
}

/// The output owner keeps the temporary C array alive until the generated caller releases it.
///
/// # Safety
/// `array` is a Reml array value and both output pointers are valid writable storage.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_register_c_array_handle_v2(
    array: *mut c_void,
    length: u64,
    scalar_tag: u32,
    row_length: u64,
    unit: u32,
    writable: bool,
    out_owner: *mut *mut c_void,
) -> *mut c_void {
    unsafe { out_owner.write(ptr::null_mut()) };
    let storage = unsafe { copy_region(array, length, scalar_tag, row_length, unit, writable) };
    unsafe { register_storage(storage, out_owner) }
}

/// Registers a temporary copy of a contiguous integer slice.
///
/// # Safety
/// `data` points to `count` initialized elements of the scalar type, and `out_owner` is valid
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_register_c_slice_handle_v1(
    data: *const u8,
    count: u64,
    length: u64,
    scalar_tag: u32,
    unit: u32,
    out_owner: *mut *mut c_void,
) -> *mut c_void {
    unsafe { out_owner.write(ptr::null_mut()) };
    let storage = unsafe { copy_slice(data, count, length, scalar_tag, unit) };
    unsafe { register_storage(storage, out_owner) }
}

unsafe fn register_storage(
    storage: Option<ArrayStorage>,
    out_owner: *mut *mut c_void,
) -> *mut c_void {
    let Some(mut storage) = storage else {
        return ptr::null_mut();
    };
    let writable = storage.writable;
    let mut handle = ptr::null_mut();
    let result = unsafe {
        register_raw_handle(
            storage.words.as_mut_ptr() as usize as u64,
            storage.bytes as u64,
            storage.bytes as u64,
            true,
            writable,
            None,
            &mut handle,
            out_owner,
        )
    };
    unsafe { crate::dec_ref(result) };
    if !handle.is_null() {
        let owner = unsafe { out_owner.read() };
        let scope = unsafe { crate::reml_foreign_owner_payload(owner) }.cast::<RawMemoryScopeV1>();
        unsafe { (*scope).array_storage = Some(storage) };
    }
    handle
}

unsafe fn copy_slice(
    data: *const u8,
    count: u64,
    length: u64,
    scalar_tag: u32,
    unit: u32,
) -> Option<ArrayStorage> {
    let scalar = CScalarType::from_ffi_descriptor_tag(u8::try_from(scalar_tag).ok()?)?;
    let size = usize::try_from(scalar.byte_size()).ok()?;
    let length = usize::try_from(length).ok()?;
    let available = usize::try_from(count).ok()?.checked_mul(size)?;
    let bytes = match unit {
        0 => length.checked_mul(size)?,
        1 => length,
        _ => return None,
    };
    if bytes > available || (data.is_null() && bytes != 0) {
        return None;
    }
    let mut words = Vec::new();
    let count = bytes.div_ceil(size_of::<u64>()).max(1);
    words.try_reserve_exact(count).ok()?;
    words.resize(count, 0_u64);
    if bytes != 0 {
        unsafe { ptr::copy_nonoverlapping(data, words.as_mut_ptr().cast::<u8>(), bytes) };
    }
    Some(ArrayStorage {
        words,
        bytes,
        scalar,
        writable: false,
    })
}

unsafe fn copy_region(
    array: *mut c_void,
    length: u64,
    scalar_tag: u32,
    row_length: u64,
    unit: u32,
    writable: bool,
) -> Option<ArrayStorage> {
    if array.is_null() || unsafe { crate::reml_get_type_tag(array) } != crate::REML_TAG_ARRAY {
        return None;
    }
    let scalar = CScalarType::from_ffi_descriptor_tag(u8::try_from(scalar_tag).ok()?)?;
    let size = usize::try_from(scalar.byte_size()).ok()?;
    let length = usize::try_from(length).ok()?;
    let row_length = usize::try_from(row_length).ok()?;
    if writable && row_length != 0 {
        return None;
    }
    let columns = row_length.max(1);
    let stride = columns.checked_mul(size)?;
    let bytes = match unit {
        0 => length.checked_mul(stride)?,
        1 => length,
        _ => return None,
    };
    isize::try_from(bytes).ok()?;
    let elements = bytes.div_ceil(size);
    let rows = elements.div_ceil(columns);
    let count = usize::try_from(unsafe { crate::reml_array_length(array) }).ok()?;
    if rows > count {
        return None;
    }
    let words = elements
        .checked_mul(size)?
        .div_ceil(size_of::<u64>())
        .max(1);
    let mut storage = ArrayStorage {
        words: Vec::new(),
        bytes,
        scalar,
        writable,
    };
    storage.words.try_reserve_exact(words).ok()?;
    storage.words.resize(words, 0_u64);
    let start = storage.words.as_mut_ptr().cast::<u8>();
    if row_length == 0 {
        unsafe { copy_elements(array, start, elements, scalar, size) }?;
    } else {
        for row_index in 0..rows {
            let row = unsafe { reml_array_get(array, i64::try_from(row_index).ok()?) };
            if row.is_null()
                || unsafe { crate::reml_get_type_tag(row) } != crate::REML_TAG_ARRAY
                || usize::try_from(unsafe { crate::reml_array_length(row) }).ok()? != columns
            {
                return None;
            }
            let first = row_index * columns;
            let destination = unsafe { start.add(first * size) };
            unsafe {
                copy_elements(
                    row,
                    destination,
                    (elements - first).min(columns),
                    scalar,
                    size,
                )
            }?;
        }
    }
    Some(storage)
}

unsafe fn copy_elements(
    array: *mut c_void,
    destination: *mut u8,
    count: usize,
    scalar: CScalarType,
    size: usize,
) -> Option<()> {
    for index in 0..count {
        let element = unsafe { reml_array_get(array, i64::try_from(index).ok()?) };
        unsafe { store_scalar(element, scalar, destination.add(index * size)) }?;
    }
    Some(())
}

#[repr(C)]
pub struct CArrayUpdate {
    slot: *mut *mut c_void,
    owner: *mut c_void,
}

/// Replaces the mutable locals after the C boundary completes successfully.
///
/// # Safety
/// Every slot must be a distinct initialized mutable local. Each owner must come from
/// `reml_raw_memory_register_c_array_handle_v2` for that local's value.
#[no_mangle]
pub unsafe extern "C" fn reml_raw_memory_commit_c_arrays_v1(
    updates: *const CArrayUpdate,
    count: usize,
    completed: bool,
) {
    if !completed || count == 0 {
        return;
    }
    let updates = unsafe { std::slice::from_raw_parts(updates, count) };
    let mut replacements = Vec::new();
    if replacements.try_reserve_exact(count).is_err() {
        raise_ffi_borrow_panic("E7201: C 配列の書き戻し用領域を確保できません");
        return;
    }
    for update in updates {
        if update.owner.is_null() {
            continue;
        }
        let scope =
            unsafe { crate::reml_foreign_owner_payload(update.owner) }.cast::<RawMemoryScopeV1>();
        let storage = unsafe { (*scope).array_storage.as_ref() }.filter(|storage| storage.writable);
        let Some(storage) = storage else {
            raise_ffi_borrow_panic("E7201: C 配列の書き戻し領域が無効です");
            return;
        };
        if storage.bytes == 0 {
            continue;
        }
        let Some(value) = (unsafe { rebuild_array(update.slot.read(), storage) }) else {
            raise_ffi_borrow_panic("E7201: C 配列の書き戻し値が無効です");
            return;
        };
        replacements.push((update.slot, ArrayReplacement(value)));
    }
    for (slot, mut replacement) in replacements {
        let old = unsafe { slot.replace(replacement.0) };
        replacement.0 = ptr::null_mut();
        unsafe { crate::dec_ref(old) };
    }
}

struct ArrayReplacement(*mut c_void);

impl Drop for ArrayReplacement {
    fn drop(&mut self) {
        unsafe { crate::dec_ref(self.0) };
    }
}

unsafe fn rebuild_array(array: *mut c_void, storage: &ArrayStorage) -> Option<*mut c_void> {
    let count = usize::try_from(unsafe { crate::reml_array_length(array) }).ok()?;
    let size = usize::try_from(storage.scalar.byte_size()).ok()?;
    let changed = storage.bytes.div_ceil(size);
    if changed > count {
        return None;
    }
    let start = storage.words.as_ptr().cast::<u8>();
    if storage.scalar == CScalarType::Bool
        && (0..changed).any(|index| unsafe { start.add(index).read() } > 1)
    {
        return None;
    }
    let mut elements = Vec::new();
    elements.try_reserve_exact(count).ok()?;
    for index in 0..count {
        let value = if index < changed {
            unsafe { box_scalar(start.add(index * size), storage.scalar) }
        } else {
            unsafe { reml_array_get(array, index as i64) }
        };
        elements.push(value);
    }
    let result = unsafe { crate::reml_array_from(count as i64, elements.as_mut_ptr()) };
    for value in elements.into_iter().take(changed) {
        unsafe { crate::dec_ref(value) };
    }
    Some(result)
}

unsafe fn box_scalar(address: *const u8, scalar: CScalarType) -> *mut c_void {
    unsafe {
        match scalar {
            CScalarType::Bool => crate::reml_box_bool(address.read()),
            CScalarType::Float32 => crate::reml_box_float(f64::from(address.cast::<f32>().read())),
            CScalarType::Float64 => crate::reml_box_float(address.cast::<f64>().read()),
            CScalarType::Integer(integer) if integer.signed => {
                let value = match integer.bits {
                    8 => i64::from(address.cast::<i8>().read()),
                    16 => i64::from(address.cast::<i16>().read()),
                    32 => i64::from(address.cast::<i32>().read()),
                    64 => address.cast::<i64>().read(),
                    _ => unreachable!("C ABI integer size"),
                };
                crate::reml_box_i64(value)
            }
            CScalarType::Integer(integer) => {
                let value = match integer.bits {
                    8 => u64::from(address.read()),
                    16 => u64::from(address.cast::<u16>().read()),
                    32 => u64::from(address.cast::<u32>().read()),
                    64 => address.cast::<u64>().read(),
                    _ => unreachable!("C ABI integer size"),
                };
                crate::reml_box_u64(value)
            }
        }
    }
}

unsafe fn store_scalar(
    value: *mut c_void,
    scalar: CScalarType,
    destination: *mut u8,
) -> Option<()> {
    if value.is_null() {
        return None;
    }
    let tag = unsafe { crate::reml_get_type_tag(value) };
    match scalar {
        CScalarType::Bool if tag == crate::REML_TAG_BOOL => unsafe {
            destination.write(u8::from(crate::reml_unbox_bool(value)));
        },
        CScalarType::Float32 if tag == crate::REML_TAG_FLOAT => unsafe {
            destination
                .cast::<f32>()
                .write(crate::reml_unbox_float(value) as f32);
        },
        CScalarType::Float64 if tag == crate::REML_TAG_FLOAT => unsafe {
            destination
                .cast::<f64>()
                .write(crate::reml_unbox_float(value));
        },
        CScalarType::Integer(integer) if tag == crate::REML_TAG_INT => {
            let raw = unsafe { crate::reml_unbox_i64(value) };
            let value = if integer.signed {
                i128::from(raw)
            } else {
                i128::from(raw as u64)
            };
            let (minimum, maximum) = integer.bounds()?;
            if !(minimum..=maximum).contains(&value) {
                return None;
            }
            unsafe {
                match integer.bits {
                    8 => destination.write(raw as u8),
                    16 => destination.cast::<u16>().write(raw as u16),
                    32 => destination.cast::<u32>().write(raw as u32),
                    64 => destination.cast::<u64>().write(raw as u64),
                    _ => return None,
                }
            }
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_slices_are_copied_within_their_length() {
        let samples = [1_u16, 2, 3, 0xabcd];
        let tag = u32::from(
            CScalarType::from_type_token("u16")
                .and_then(CScalarType::ffi_descriptor_tag)
                .unwrap(),
        );
        let copy = |length, unit| unsafe {
            copy_slice(
                samples.as_ptr().cast(),
                samples.len() as u64,
                length,
                tag,
                unit,
            )
        };
        let all = copy(4, 0).unwrap();
        assert_eq!(all.bytes, 8);
        let copied =
            unsafe { std::slice::from_raw_parts(all.words.as_ptr().cast::<u16>(), samples.len()) };
        assert_eq!(copied, samples);
        assert_eq!(copy(3, 1).unwrap().bytes, 3);
        assert_eq!(copy(0, 0).unwrap().bytes, 0);
        assert!(copy(5, 0).is_none());
        assert!(copy(9, 1).is_none());
        assert!(copy(u64::MAX, 0).is_none());
        assert!(copy(1, 2).is_none());
    }
}
