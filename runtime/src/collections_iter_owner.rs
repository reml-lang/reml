//! Legacy, materialized, and checked iterator types, shared registry, and owner lifetime.
use super::{
    abi, dec_ref, inc_ref, reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag,
    runtime_build_ptr_list_payload, runtime_collect_ptr_list, REML_TAG_FOREIGN_OWNER,
};
use once_cell::sync::Lazy;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
};

#[repr(C)]
struct RemlIterAdapter {
    magic: u64,
    generator: *mut c_void,
    kind: u8,
}

#[repr(C)]
struct RemlListIterState {
    owner: *mut crate::parse::ffi::reml_list_node_t,
    current: *mut crate::parse::ffi::reml_list_node_t,
}

const REML_ITER_MAGIC: u64 = 0x52454D4C49544552;
const REML_ITER_KIND_LIST: u8 = 2;
const REML_COLLECTIONS_ITER_HANDLE_MAGIC: u64 = 0x52454D4C43495452; // "REMLCITR"
const REML_CHECKED_ITER_HANDLE_MAGIC: u64 = 0x5245_4D4C_4349_5631; // "REMLCIV1"
#[repr(C)]
struct RemlCollectionsIterHandle {
    magic: u64,
    values: Vec<*mut c_void>,
}

#[repr(C)]
struct RemlCheckedCollectionsIterHandle {
    magic: u64,
    generation: u64,
    values: Vec<*mut c_void>,
}

static CHECKED_ITER_GENERATION: AtomicU64 = AtomicU64::new(1);
static CHECKED_ITER_OWNERS: Lazy<Mutex<HashMap<usize, u64>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// A borrow callback panic leaves the registry map intact. Clear the poison flag and continue.
fn lock_checked_iter_owners() -> MutexGuard<'static, HashMap<usize, u64>> {
    match CHECKED_ITER_OWNERS.lock() {
        Ok(owners) => owners,
        Err(poisoned) => {
            let owners = poisoned.into_inner();
            CHECKED_ITER_OWNERS.clear_poison();
            owners
        }
    }
}

/// Clones a legacy iterator into a generation-tagged checked owner.
#[no_mangle]
pub extern "C" fn reml_runtime_collections_iter_checked_from_v1(
    iter_ptr: *mut c_void,
) -> abi::AbiOwnedHandleResult {
    abi::AbiOwnedHandleResult::caught(abi::catch_abi_unwind(|| {
        let values = unsafe { runtime_iter_values_from_input(iter_ptr) }
            .ok_or_else(|| abi::AbiError::from_code(abi::AbiErrorCode::InvalidIteratorInput))?;
        Ok(runtime_box_checked_iter_values_borrowed(values))
    }))
}

/// Borrows a checked iterator and builds a list payload.
#[no_mangle]
pub extern "C" fn reml_runtime_collections_iter_collect_checked_v1(
    handle: abi::AbiOwnedHandle,
) -> abi::AbiResult {
    abi::AbiResult::caught(abi::catch_abi_unwind(|| {
        with_checked_iter_values(handle, |values| unsafe {
            runtime_build_ptr_list_payload(values)
        })
    }))
}

/// Validates the generation before releasing the checked iterator owner.
#[no_mangle]
pub extern "C" fn reml_runtime_collections_iter_release_v1(
    handle: abi::AbiOwnedHandle,
) -> abi::AbiResult {
    abi::AbiResult::caught(abi::catch_abi_unwind(|| {
        release_checked_iter(handle)?;
        Ok(std::ptr::null_mut())
    }))
}

pub(crate) unsafe fn runtime_iter_values_from_input(
    iter_ptr: *mut c_void,
) -> Option<Vec<*mut c_void>> {
    if iter_ptr.is_null() {
        return Some(Vec::new());
    }

    let materialized = unsafe { materialized_iter_values(iter_ptr) };
    match materialized {
        MaterializedIterValues::Owned(values) | MaterializedIterValues::Bare(values) => {
            return Some(values.to_vec());
        }
        MaterializedIterValues::Invalid | MaterializedIterValues::Unsupported => {}
    }

    #[cfg(feature = "iter_ffi_exports")]
    if let Some(values) = unsafe { crate::prelude::iter::ffi::try_owner_values(iter_ptr) } {
        return Some(values);
    }
    if matches!(materialized, MaterializedIterValues::Invalid) {
        return None;
    }
    match unsafe { legacy_list_iter_view(iter_ptr) }? {
        LegacyListIterView::Empty => Some(Vec::new()),
        LegacyListIterView::Current(current) => Some(unsafe { runtime_collect_ptr_list(current) }),
    }
}

unsafe extern "C" fn runtime_release_iter_values(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let handle = unsafe { Box::from_raw(payload as *mut RemlCollectionsIterHandle) };
    for value in &handle.values {
        unsafe { dec_ref(*value) };
    }
    #[cfg(test)]
    RUNTIME_ITER_VALUE_RELEASES.fetch_add(1, Ordering::SeqCst);
}

#[cfg(test)]
pub(super) static RUNTIME_ITER_VALUE_RELEASES: AtomicUsize = AtomicUsize::new(0);

pub(super) fn runtime_box_iter_values_owned(values: Vec<*mut c_void>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RemlCollectionsIterHandle {
        magic: REML_COLLECTIONS_ITER_HANDLE_MAGIC,
        values,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, runtime_release_iter_values as *mut c_void) }
}

pub(super) fn runtime_box_iter_values_borrowed(values: Vec<*mut c_void>) -> *mut c_void {
    for value in &values {
        unsafe { inc_ref(*value) };
    }
    runtime_box_iter_values_owned(values)
}

pub(super) fn runtime_box_iter_values(values: Vec<*mut c_void>) -> *mut c_void {
    runtime_box_iter_values_owned(values)
}

pub(super) fn runtime_box_checked_iter_values_borrowed(
    values: Vec<*mut c_void>,
) -> abi::AbiOwnedHandle {
    for value in &values {
        unsafe { inc_ref(*value) };
    }
    runtime_box_checked_iter_values_owned(values)
}

pub(super) fn runtime_box_checked_iter_values_owned(
    values: Vec<*mut c_void>,
) -> abi::AbiOwnedHandle {
    let generation = CHECKED_ITER_GENERATION.fetch_add(1, Ordering::Relaxed);
    let generation = generation.max(1);
    let pointer = Box::into_raw(Box::new(RemlCheckedCollectionsIterHandle {
        magic: REML_CHECKED_ITER_HANDLE_MAGIC,
        generation,
        values,
    }))
    .cast();
    lock_checked_iter_owners().insert(pointer as usize, generation);
    abi::AbiOwnedHandle {
        pointer,
        generation,
    }
}

pub(super) fn with_checked_iter_values<R>(
    handle: abi::AbiOwnedHandle,
    operation: impl FnOnce(&[*mut c_void]) -> R,
) -> Result<R, abi::AbiError> {
    let owners = lock_checked_iter_owners();
    let checked = checked_iter_handle(&owners, handle)?;
    Ok(operation(&checked.values))
}

pub(super) fn release_checked_iter(handle: abi::AbiOwnedHandle) -> Result<(), abi::AbiError> {
    let checked = {
        let mut owners = lock_checked_iter_owners();
        checked_iter_handle(&owners, handle)?;
        owners.remove(&(handle.pointer as usize));
        // SAFETY: 登録を取り除いたため、新しい借用は開始されない。
        unsafe { Box::from_raw(handle.pointer as *mut RemlCheckedCollectionsIterHandle) }
    };
    // 要素のreleaseが別のchecked handleを解放できるよう、登録簿の外で実行する。
    for value in &checked.values {
        unsafe { dec_ref(*value) };
    }
    Ok(())
}

enum MaterializedIterValues<'a> {
    Owned(&'a [*mut c_void]),
    Bare(&'a [*mut c_void]),
    Invalid,
    Unsupported,
}

#[cfg(feature = "iter_ffi_exports")]
pub(crate) unsafe fn is_owned_materialized_iter(iter_ptr: *mut c_void) -> bool {
    if iter_ptr.is_null() {
        return false;
    }
    match unsafe { materialized_iter_values(iter_ptr) } {
        MaterializedIterValues::Owned(_) => true,
        MaterializedIterValues::Unsupported => unsafe { legacy_list_iter_view(iter_ptr) }.is_some(),
        _ => false,
    }
}

#[cfg(feature = "iter_ffi_exports")]
pub(crate) unsafe fn is_bare_materialized_iter(iter_ptr: *mut c_void) -> bool {
    !iter_ptr.is_null()
        && unsafe { *(iter_ptr as *const u64) } == REML_COLLECTIONS_ITER_HANDLE_MAGIC
}

unsafe fn materialized_iter_values<'a>(iter_ptr: *mut c_void) -> MaterializedIterValues<'a> {
    let magic = unsafe { *(iter_ptr as *const u64) };
    if magic == REML_COLLECTIONS_ITER_HANDLE_MAGIC {
        let handle = unsafe { &*(iter_ptr as *const RemlCollectionsIterHandle) };
        return MaterializedIterValues::Bare(&handle.values);
    }

    if unsafe { reml_get_type_tag(iter_ptr) } == REML_TAG_FOREIGN_OWNER {
        let payload = unsafe { reml_foreign_owner_payload(iter_ptr) };
        if payload.is_null()
            || unsafe { *(payload as *const u64) } != REML_COLLECTIONS_ITER_HANDLE_MAGIC
        {
            return MaterializedIterValues::Invalid;
        }
        let handle = unsafe { &*(payload as *const RemlCollectionsIterHandle) };
        return MaterializedIterValues::Owned(&handle.values);
    }

    MaterializedIterValues::Unsupported
}

/// Traverses immutable elements with an independent cursor that retains the input owner.
pub(crate) struct RetainedIterInput {
    owner: *mut c_void,
    cursor: InputCursor,
}

enum InputCursor {
    Buffer(*const *mut c_void, usize),
    List(*const crate::parse::ffi::reml_list_node_t),
    Snapshot(Vec<*mut c_void>, usize),
}

impl InputCursor {
    unsafe fn from_list(list: *mut c_void) -> Self {
        if !list.is_null() && unsafe { reml_get_type_tag(list) } == super::REML_TAG_ARRAY {
            let array = unsafe { &*list.cast::<super::native_value_codec::RemlArray>() };
            let len = if array.items.is_null() {
                0
            } else {
                array.len.max(0) as usize
            };
            Self::Buffer(array.items.cast_const(), len)
        } else {
            Self::List(list.cast())
        }
    }
}

// Keep the input alive through reference counting and let the Rust iterator advance the cursor exclusively.
unsafe impl Send for RetainedIterInput {}

impl RetainedIterInput {
    /// 畳み込み中にリストの要素を借りられるよう、走査元を保持する。
    pub(crate) unsafe fn from_list(owner: *mut c_void) -> Self {
        let cursor = unsafe { InputCursor::from_list(owner) };
        unsafe { inc_ref(owner) };
        Self { owner, cursor }
    }

    pub(crate) unsafe fn new(owner: *mut c_void) -> Option<Self> {
        let cursor = if owner.is_null() {
            InputCursor::List(std::ptr::null())
        } else {
            match unsafe { materialized_iter_values(owner) } {
                MaterializedIterValues::Owned(values) => {
                    InputCursor::Buffer(values.as_ptr(), values.len())
                }
                MaterializedIterValues::Bare(values) => {
                    // The legacy raw payload has no reference-count header.
                    let values = values.to_vec();
                    for &value in &values {
                        unsafe { inc_ref(value) };
                    }
                    return Some(Self {
                        owner: std::ptr::null_mut(),
                        cursor: InputCursor::Snapshot(values, 0),
                    });
                }
                MaterializedIterValues::Invalid => return None,
                MaterializedIterValues::Unsupported => {
                    match unsafe { legacy_list_iter_view(owner) }? {
                        LegacyListIterView::Empty => InputCursor::List(std::ptr::null()),
                        LegacyListIterView::Current(node) => unsafe { InputCursor::from_list(node) },
                    }
                }
            }
        };
        unsafe { inc_ref(owner) };
        Some(Self { owner, cursor })
    }
}

impl Iterator for RetainedIterInput {
    type Item = *mut c_void;

    fn next(&mut self) -> Option<Self::Item> {
        match &mut self.cursor {
            InputCursor::Buffer(items, remaining) if *remaining > 0 => unsafe {
                let value = **items;
                *items = items.add(1);
                *remaining -= 1;
                Some(value)
            },
            InputCursor::List(current) => unsafe {
                let node = current.as_ref()?;
                *current = node.tail;
                Some(node.head)
            },
            InputCursor::Snapshot(values, index) => {
                let value = *values.get(*index)?;
                *index += 1;
                Some(value)
            }
            InputCursor::Buffer(..) => None,
        }
    }
}

impl Drop for RetainedIterInput {
    fn drop(&mut self) {
        if let InputCursor::Snapshot(values, _) = &self.cursor {
            for &value in values {
                unsafe { dec_ref(value) };
            }
        }
        unsafe { dec_ref(self.owner) };
    }
}

pub(super) enum LegacyListIterView {
    Empty,
    Current(*mut c_void),
}

pub(super) unsafe fn legacy_list_iter_view(iter_ptr: *mut c_void) -> Option<LegacyListIterView> {
    let adapter = iter_ptr as *mut RemlIterAdapter;
    if adapter.is_null()
        || unsafe { (*adapter).magic } != REML_ITER_MAGIC
        || unsafe { (*adapter).kind } != REML_ITER_KIND_LIST
    {
        return None;
    }
    let state = unsafe { (*adapter).generator } as *mut RemlListIterState;
    let state = unsafe { reml_foreign_owner_payload(state.cast()) } as *mut RemlListIterState;
    if state.is_null() {
        return Some(LegacyListIterView::Empty);
    }
    Some(LegacyListIterView::Current(unsafe {
        (*state).current as *mut c_void
    }))
}

fn checked_iter_handle(
    owners: &HashMap<usize, u64>,
    handle: abi::AbiOwnedHandle,
) -> Result<&RemlCheckedCollectionsIterHandle, abi::AbiError> {
    let Some(current_generation) = owners.get(&(handle.pointer as usize)).copied() else {
        return Err(abi::AbiError::from_code(abi::AbiErrorCode::HandleReleased));
    };
    if current_generation != handle.generation {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::HandleGenerationMismatch,
        ));
    }
    let checked = unsafe { &*(handle.pointer as *const RemlCheckedCollectionsIterHandle) };
    if checked.magic != REML_CHECKED_ITER_HANDLE_MAGIC || checked.generation != handle.generation {
        return Err(abi::AbiError::from_code(
            abi::AbiErrorCode::HandleTypeMismatch,
        ));
    }
    Ok(checked)
}

#[cfg(test)]
mod iterator_owner_boundary_tests {
    use super::*;

    #[test]
    fn list_fold_cursor_retains_existing_storage_and_visits_null_elements() {
        unsafe {
            let value = crate::reml_box_i64(7);
            let mut items = [std::ptr::null_mut(), value];
            let array = crate::reml_array_from(2, items.as_mut_ptr());
            let list = crate::collections_list_abi::runtime_build_ptr_list_payload(&items);
            dec_ref(value);

            let array_cursor = RetainedIterInput::from_list(array);
            let list_cursor = RetainedIterInput::from_list(list);
            assert!(matches!(array_cursor.cursor, InputCursor::Buffer(..)));
            assert!(matches!(list_cursor.cursor, InputCursor::List(..)));
            dec_ref(array);
            dec_ref(list);

            for mut cursor in [array_cursor, list_cursor] {
                assert_eq!(cursor.next(), Some(std::ptr::null_mut()));
                assert_eq!(crate::reml_unbox_i64(cursor.next().unwrap()), 7);
                assert_eq!(cursor.next(), None);
            }
        }
    }

    #[cfg(feature = "iter_ffi_exports")]
    #[test]
    fn legacy_list_iter_array_cursor_distinguishes_null_elements_from_end() {
        unsafe {
            let value = crate::reml_box_i64(7);
            let mut items = [std::ptr::null_mut(), value];
            let array = crate::reml_array_from(2, items.as_mut_ptr());
            dec_ref(value);
            let iter = crate::List_u002Eiter(array);
            dec_ref(array);
            let mut cursor = RetainedIterInput::new(iter).expect("array-backed input");
            dec_ref(iter);
            assert_eq!(cursor.next(), Some(std::ptr::null_mut()));
            assert_eq!(crate::reml_unbox_i64(cursor.next().unwrap()), 7);
            assert_eq!(cursor.next(), None);
        }
    }

    #[cfg(feature = "iter_ffi_exports")]
    #[test]
    fn legacy_raw_iter_cursor_retains_elements_after_input_release() {
        unsafe {
            let value = crate::reml_box_i64(7);
            let mut bare = Box::new(RemlCollectionsIterHandle {
                magic: REML_COLLECTIONS_ITER_HANDLE_MAGIC,
                values: vec![value],
            });
            let mut cursor = RetainedIterInput::new(std::ptr::from_mut(bare.as_mut()).cast())
                .expect("raw input");
            drop(bare);
            dec_ref(value);
            assert_eq!(crate::reml_unbox_i64(cursor.next().unwrap()), 7);
            assert_eq!(cursor.next(), None);
        }
    }

    #[test]
    fn checked_owner_validates_registration_and_generation_before_dereference() {
        let unregistered = abi::AbiOwnedHandle {
            pointer: std::ptr::dangling_mut::<u8>().cast(),
            generation: 99,
        };
        assert_eq!(
            with_checked_iter_values(unregistered, |_| ())
                .unwrap_err()
                .code(),
            abi::AbiErrorCode::HandleReleased
        );
        assert_eq!(
            release_checked_iter(unregistered).unwrap_err().code(),
            abi::AbiErrorCode::HandleReleased
        );
        let handle =
            runtime_box_checked_iter_values_owned(vec![unsafe { crate::reml_box_i64(17) }]);
        let checked = handle.pointer as *mut RemlCheckedCollectionsIterHandle;
        let magic = unsafe { (*checked).magic };
        unsafe { (*checked).magic ^= 1 };
        let wrong_generation = abi::AbiOwnedHandle {
            pointer: handle.pointer,
            generation: handle.generation + 1,
        };
        assert_eq!(
            with_checked_iter_values(wrong_generation, |_| ())
                .unwrap_err()
                .code(),
            abi::AbiErrorCode::HandleGenerationMismatch
        );
        assert_eq!(
            release_checked_iter(wrong_generation).unwrap_err().code(),
            abi::AbiErrorCode::HandleGenerationMismatch
        );
        assert_eq!(
            with_checked_iter_values(handle, |_| ()).unwrap_err().code(),
            abi::AbiErrorCode::HandleTypeMismatch
        );
        assert_eq!(
            release_checked_iter(handle).unwrap_err().code(),
            abi::AbiErrorCode::HandleTypeMismatch
        );
        unsafe { (*checked).magic = magic };
        let value =
            with_checked_iter_values(handle, |values| unsafe { crate::reml_unbox_i64(values[0]) })
                .unwrap();
        assert_eq!(value, 17);
        release_checked_iter(handle).unwrap();
        assert_eq!(
            with_checked_iter_values(handle, |_| ()).unwrap_err().code(),
            abi::AbiErrorCode::HandleReleased
        );
        assert!(
            unsafe { runtime_iter_values_from_input(std::ptr::null_mut()) }
                .unwrap()
                .is_empty()
        );
    }
}
