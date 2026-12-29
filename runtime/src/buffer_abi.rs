//! ネイティブ Slot、Buffer、Queue、ReadView、Table の所有参照と借用。

use crate::{
    dec_ref, inc_ref, reml_box_i64_shared, reml_box_u64, reml_foreign_owner_new,
    reml_get_type_tag, reml_private_table_insert, reml_unbox_i64, REML_TAG_ARRAY,
    REML_TAG_FOREIGN_OWNER, REML_TAG_INT, REML_TAG_LIST,
};
use reml_contracts::stdlib::v3::{BUFFER_FROM_ITER, ITER_COLLECT_BUFFER};
use reml_contracts::stdlib::IteratorCollectorAudit;
use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{fence, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

mod parallel;

type Value = *mut c_void;

unsafe extern "C" {
    fn reml_array_get(array: Value, index: i64) -> Value;
    fn reml_panic_raise_storage_v1(reason: *const u8, message: *const u8, length: i64);
}

struct OwnedValue(Value);

// 保持するのはネイティブ ARC の所有参照であり、内容には触れない。
unsafe impl Send for OwnedValue {}

impl OwnedValue {
    unsafe fn retain(value: Value) -> Self {
        unsafe { inc_ref(value) };
        Self(value)
    }

    fn into_raw(self) -> Value {
        let value = self.0;
        std::mem::forget(self);
        value
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

enum Items {
    Slot(OwnedValue),
    Values(Vec<OwnedValue>),
    Ints(Vec<i64>),
    Floats(Vec<f64>),
    Bytes(Vec<u8>),
    Queue(VecDeque<OwnedValue>),
    Table(OwnedValue),
}

impl Items {
    fn len(&self) -> usize {
        match self {
            Self::Slot(_) => 1,
            Self::Values(values) => values.len(),
            Self::Ints(ints) => ints.len(),
            Self::Floats(floats) => floats.len(),
            Self::Bytes(bytes) => bytes.len(),
            Self::Queue(items) => items.len(),
            Self::Table(_) => unreachable!("Table には列の添字がない"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HandleKind {
    Slot,
    Buffer,
    Queue,
    ReadView,
    Table,
}

#[derive(Clone, Copy, Debug)]
enum StorageError {
    Conflict,
    ReadOnly,
    OwnerRequired,
    Bounds,
    InvalidHandle,
    InvalidElement,
    Allocation,
    QueueAllocation,
    TableAllocation,
}

impl StorageError {
    fn diagnostic(self) -> (&'static [u8], &'static str) {
        match self {
            Self::Conflict => (
                b"ownership.storage.borrow_conflict\0",
                "同じ格納位置への借用が競合しました。",
            ),
            Self::ReadOnly => (
                b"ownership.storage.read_only\0",
                "読み取り借用から書き込み権限を取得できません。",
            ),
            Self::OwnerRequired => (
                b"ownership.storage.share_requires_owner\0",
                "格納位置の共有には所有するハンドルが必要です。",
            ),
            Self::Bounds => (b"\0", "格納領域の添字が範囲外です"),
            Self::InvalidHandle => (b"\0", "格納操作に必要なハンドルがありません"),
            Self::InvalidElement => (
                b"ownership.storage.element_borrow_type\0",
                "短期借用できる格納要素がありません。",
            ),
            Self::Allocation => (b"\0", "Buffer の要素を追加する領域を確保できません"),
            Self::QueueAllocation => (b"\0", "Queue の領域を確保できません"),
            Self::TableAllocation => (b"\0", "Table の項目を追加する領域を確保できません"),
        }
    }
}

#[repr(C)]
struct RemlObjectHeader {
    refcount: AtomicU32,
    type_tag: u32,
}

#[inline]
unsafe fn owner_is_unique(owner: Value) -> bool {
    let header = unsafe { &*owner.cast::<RemlObjectHeader>().sub(1) };
    header.refcount.load(Ordering::Acquire) == 1
}

#[inline]
unsafe fn signed_i64(value: Value) -> Option<i64> {
    if !value.is_null()
        && unsafe { reml_get_type_tag(value) } == REML_TAG_INT
        && !unsafe { crate::reml_boxed_int_is_unsigned(value) }
    {
        Some(unsafe { reml_unbox_i64(value) })
    } else {
        None
    }
}

fn promote_ints_to_values(ints: &[i64]) -> Result<Vec<OwnedValue>, StorageError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(ints.len())
        .map_err(|_| StorageError::Allocation)?;
    for &v in ints {
        let boxed = unsafe { reml_box_i64_shared(v) };
        if boxed.is_null() {
            return Err(StorageError::Allocation);
        }
        values.push(OwnedValue(boxed));
    }
    Ok(values)
}

unsafe fn float_f64(value: Value) -> Option<f64> {
    (!value.is_null() && unsafe { reml_get_type_tag(value) } == crate::REML_TAG_FLOAT)
        .then(|| unsafe { crate::reml_unbox_float(value) })
}

fn promote_floats_to_values(floats: &[f64]) -> Result<Vec<OwnedValue>, StorageError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(floats.len())
        .map_err(|_| StorageError::Allocation)?;
    for &v in floats {
        let boxed = unsafe { crate::reml_box_float(v) };
        if boxed.is_null() {
            return Err(StorageError::Allocation);
        }
        values.push(OwnedValue(boxed));
    }
    Ok(values)
}

#[derive(Default)]
struct Permissions {
    readers: usize,
    writer: bool,
}

struct Location {
    items: UnsafeCell<Items>,
    items_lock: Mutex<()>,
    permissions: Mutex<Permissions>,
}

// `items` is accessed in one of three ways:
// - while `items_lock` is held,
// - through a handle that `StorageHandle::is_exclusive` accepts, or
// - for reading only, through a live read loan. Writers then fail on the parent's permissions.
unsafe impl Sync for Location {}

enum LoanSource {
    Owner(Arc<Location>),
    Loan(Arc<Loan>),
}

impl LoanSource {
    fn permissions(&self) -> &Mutex<Permissions> {
        match self {
            Self::Owner(location) => &location.permissions,
            Self::Loan(parent) => &parent.children,
        }
    }
}

struct Loan {
    source: LoanSource,
    children: Mutex<Permissions>,
    writable: bool,
    _container: Option<Arc<Loan>>,
}

impl Drop for Loan {
    fn drop(&mut self) {
        if let Ok(mut permission) = self.source.permissions().lock() {
            if self.writable {
                permission.writer = false;
            } else {
                permission.readers -= 1;
            }
        }
    }
}

struct StorageHandle {
    location: Arc<Location>,
    loan: Option<Arc<Loan>>,
    kind: HandleKind,
}

impl StorageHandle {
    fn new(items: Items) -> Self {
        let kind = match items {
            Items::Slot(_) => HandleKind::Slot,
            Items::Table(_) => HandleKind::Table,
            Items::Queue(_) => HandleKind::Queue,
            Items::Values(_) | Items::Ints(_) | Items::Floats(_) | Items::Bytes(_) => {
                HandleKind::Buffer
            }
        };
        Self {
            location: Arc::new(Location {
                items: UnsafeCell::new(items),
                items_lock: Mutex::new(()),
                permissions: Mutex::default(),
            }),
            loan: None,
            kind,
        }
    }

    fn permission(&self, write: bool) -> Result<MutexGuard<'_, Permissions>, StorageError> {
        if write
            && (self.kind == HandleKind::ReadView
                || self.loan.as_ref().is_some_and(|loan| !loan.writable))
        {
            return Err(StorageError::ReadOnly);
        }
        let permissions = self
            .loan
            .as_ref()
            .map_or(&self.location.permissions, |loan| &loan.children);
        let permissions = permissions.lock().map_err(|_| StorageError::Conflict)?;
        if permissions.writer || (write && permissions.readers != 0) {
            return Err(StorageError::Conflict);
        }
        Ok(permissions)
    }

    fn with_items<T>(
        &self,
        write: bool,
        access: impl FnOnce(&mut Items) -> T,
    ) -> Result<T, StorageError> {
        let _permission = self.permission(write)?;
        let _guard = self
            .location
            .items_lock
            .lock()
            .map_err(|_| StorageError::Conflict)?;
        Ok(access(unsafe { &mut *self.location.items.get() }))
    }

    /// 要素を読む。書き込みがほかから届かないことが分かれば、ロックを取らない。
    #[inline]
    fn read_items_for<T>(
        &self,
        owner: Value,
        access: impl FnOnce(&Items) -> T,
    ) -> Result<T, StorageError> {
        // 読み取りの借用が生きている間は、元のハンドルからの書き込みがすべて競合になる。
        let shared_read = self.loan.as_ref().is_some_and(|loan| !loan.writable);
        if shared_read || unsafe { self.is_exclusive(owner) } {
            return Ok(access(unsafe { &*self.location.items.get() }));
        }
        self.with_items(false, |items| access(items))
    }

    /// 要素を書き換える。ほかから触れないことが分かれば、ロックを取らない。
    #[inline]
    fn write_items_for<T>(
        &self,
        owner: Value,
        access: impl FnOnce(&mut Items) -> T,
    ) -> Result<T, StorageError> {
        if unsafe { self.is_exclusive(owner) } {
            return Ok(access(unsafe { &mut *self.location.items.get() }));
        }
        self.with_items(true, access)
    }

    /// 要素に触れるのが、このハンドルの唯一の参照だけかを調べる。
    #[inline]
    unsafe fn is_exclusive(&self, owner: Value) -> bool {
        let unshared = match &self.loan {
            None => Arc::strong_count(&self.location) == 1,
            // 元のハンドルは競合になり、ここから分けた借用はこの `Arc` を保持する。
            Some(loan) => {
                loan.writable
                    && self.kind != HandleKind::ReadView
                    && Arc::strong_count(loan) == 1
            }
        };
        if !unshared || !unsafe { owner_is_unique(owner) } {
            return false;
        }
        // `strong_count` は順序を保証しない。別のスレッドで終わった借用の読み書きを先に終わらせる。
        fence(Ordering::Acquire);
        true
    }

    fn borrow(&self, writable: bool) -> Result<Self, StorageError> {
        self.borrow_with_container(writable, None)
    }

    fn borrow_with_container(
        &self,
        writable: bool,
        container: Option<Arc<Loan>>,
    ) -> Result<Self, StorageError> {
        let mut permission = self.permission(writable)?;
        let source = self.loan.as_ref().map_or_else(
            || LoanSource::Owner(Arc::clone(&self.location)),
            |parent| LoanSource::Loan(Arc::clone(parent)),
        );
        if writable {
            permission.writer = true;
        } else {
            permission.readers = permission
                .readers
                .checked_add(1)
                .ok_or(StorageError::Conflict)?;
        }
        Ok(Self {
            location: Arc::clone(&self.location),
            loan: Some(Arc::new(Loan {
                source,
                children: Mutex::default(),
                writable,
                _container: container,
            })),
            kind: self.kind,
        })
    }

    fn owned_alias(&self, kind: HandleKind) -> Result<Self, StorageError> {
        if self.loan.is_some() {
            return Err(StorageError::OwnerRequired);
        }
        let _permission = self.permission(kind != HandleKind::ReadView)?;
        Ok(Self {
            location: Arc::clone(&self.location),
            loan: None,
            kind,
        })
    }
}

extern "C" fn release_buffer(payload: Value) {
    unsafe { drop(Box::from_raw(payload.cast::<StorageHandle>())) };
}

fn box_buffer(buffer: StorageHandle) -> Value {
    let payload = Box::into_raw(Box::new(buffer)).cast();
    let owner = unsafe { reml_foreign_owner_new(payload, release_buffer as Value) };
    if owner.is_null() {
        release_buffer(payload);
    }
    owner
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) unsafe fn snapshot_f32(owner: Value) -> Option<Vec<f32>> {
    let owner = unsafe { expect_storage(owner, HandleKind::Buffer) }.ok()?;
    owner
        .with_items(false, |items| {
            let Items::Values(values) = items else {
                return matches!(items, Items::Bytes(bytes) if bytes.is_empty())
                    .then(Vec::new)
                    .or_else(|| matches!(items, Items::Ints(ints) if ints.is_empty()).then(Vec::new));
            };
            let mut snapshot = Vec::new();
            snapshot.try_reserve_exact(values.len()).ok()?;
            for value in values {
                if value.0.is_null()
                    || unsafe { reml_get_type_tag(value.0) } != crate::REML_TAG_FLOAT
                {
                    return None;
                }
                snapshot.push(unsafe { crate::reml_unbox_float(value.0) } as f32);
            }
            Some(snapshot)
        })
        .ok()
        .flatten()
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(crate) fn buffer_from_f32(values: &[f32]) -> Option<Value> {
    let mut items = Vec::new();
    items.try_reserve_exact(values.len()).ok()?;
    for &value in values {
        let boxed = unsafe { crate::reml_box_float(f64::from(value)) };
        if boxed.is_null() {
            return None;
        }
        items.push(OwnedValue(boxed));
    }
    let buffer = box_buffer(StorageHandle::new(Items::Values(items)));
    (!buffer.is_null()).then_some(buffer)
}

const REML_TYPE_TAG_MASK: u32 = 0xffff;

#[repr(C)]
struct RemlForeignOwner {
    payload: *mut c_void,
    release: *const c_void,
}

/// 呼び出し元が owner を保持する間だけ参照できる。
#[inline(always)]
unsafe fn storage<'a>(owner: Value) -> Option<&'a StorageHandle> {
    if owner.is_null() {
        return None;
    }
    let header = unsafe { &*owner.cast::<RemlObjectHeader>().sub(1) };
    if (header.type_tag & REML_TYPE_TAG_MASK) != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let foreign = unsafe { &*owner.cast::<RemlForeignOwner>() };
    if foreign.release != release_buffer as *const c_void {
        return None;
    }
    unsafe { foreign.payload.cast::<StorageHandle>().as_ref() }
}

unsafe fn expect_storage<'a>(
    owner: Value,
    kind: HandleKind,
) -> Result<&'a StorageHandle, StorageError> {
    unsafe { storage(owner) }
        .filter(|owner| owner.kind == kind)
        .ok_or(StorageError::InvalidHandle)
}

unsafe fn byte(value: Value) -> Option<u8> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
        return None;
    }
    u8::try_from(unsafe { reml_unbox_i64(value) }).ok()
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_from_array_v1(array: Value) -> Value {
    if array.is_null() || unsafe { reml_get_type_tag(array) } != REML_TAG_ARRAY {
        return ptr::null_mut();
    }
    let len = unsafe { crate::reml_array_length(array) };
    let Ok(count) = usize::try_from(len) else {
        return ptr::null_mut();
    };
    let mut items = Vec::new();
    if items.try_reserve_exact(count).is_err() {
        return ptr::null_mut();
    }
    for index in 0..len {
        items.push(unsafe { OwnedValue::retain(reml_array_get(array, index)) });
    }
    box_buffer(StorageHandle::new(Items::Values(items)))
}

#[no_mangle]
pub extern "C" fn reml_buffer_zero_bytes_v1(len: usize) -> Value {
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(len).is_err() {
        return ptr::null_mut();
    }
    bytes.resize(len, 0);
    box_buffer(StorageHandle::new(Items::Bytes(bytes)))
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_borrow_mut_v1(owner: Value) -> Value {
    unsafe { expect_storage(owner, HandleKind::Buffer) }
        .and_then(|owner| owner.borrow(true))
        .map_or(ptr::null_mut(), box_buffer)
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_len_v1(owner: Value, len: *mut usize) -> bool {
    let Some(len) = (unsafe { len.as_mut() }) else {
        return false;
    };
    let Ok(count) = unsafe { expect_storage(owner, HandleKind::Buffer) }
        .and_then(|owner| owner.with_items(false, |items| items.len()))
    else {
        return false;
    };
    *len = count;
    true
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_get_v1(owner: Value, index: i64, out: *mut Value) -> bool {
    let Some(out) = (unsafe { out.as_mut() }) else {
        return false;
    };
    let Ok(value) = (unsafe { storage_get(owner, index, HandleKind::Buffer) }) else {
        return false;
    };
    *out = value;
    true
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_set_v1(owner: Value, index: i64, value: Value) -> bool {
    unsafe { storage_set(owner, index, value, HandleKind::Buffer) }.is_ok()
}

unsafe fn storage_get(owner: Value, index: i64, kind: HandleKind) -> Result<Value, StorageError> {
    let raw_owner = owner;
    let owner = unsafe { expect_storage(raw_owner, kind) }?;
    let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
    owner
        .read_items_for(raw_owner, |items| {
            let value = match items {
                Items::Slot(value) => unsafe { OwnedValue::retain(value.0) },
                Items::Values(values) => unsafe {
                    OwnedValue::retain(values.get(index).ok_or(StorageError::Bounds)?.0)
                },
                Items::Ints(ints) => {
                    let v = *ints.get(index).ok_or(StorageError::Bounds)?;
                    OwnedValue(unsafe { reml_box_i64_shared(v) })
                }
                Items::Floats(floats) => {
                    let v = *floats.get(index).ok_or(StorageError::Bounds)?;
                    OwnedValue(unsafe { crate::reml_box_float(v) })
                }
                Items::Bytes(bytes) => OwnedValue(unsafe {
                    reml_box_u64(u64::from(*bytes.get(index).ok_or(StorageError::Bounds)?))
                }),
                Items::Table(_) | Items::Queue(_) => return Err(StorageError::InvalidHandle),
            };
            Ok(value)
        })?
        .map(OwnedValue::into_raw)
}

fn storage_get_at(owner: &StorageHandle, index: usize) -> Result<OwnedValue, StorageError> {
    owner.with_items(false, |items| {
        let value = match items {
            Items::Slot(value) => unsafe { OwnedValue::retain(value.0) },
            Items::Values(values) => unsafe {
                OwnedValue::retain(values.get(index).ok_or(StorageError::Bounds)?.0)
            },
            Items::Ints(ints) => {
                let v = *ints.get(index).ok_or(StorageError::Bounds)?;
                OwnedValue(unsafe { reml_box_i64_shared(v) })
            }
            Items::Floats(floats) => {
                let v = *floats.get(index).ok_or(StorageError::Bounds)?;
                OwnedValue(unsafe { crate::reml_box_float(v) })
            }
            Items::Bytes(bytes) => OwnedValue(unsafe {
                reml_box_u64(u64::from(*bytes.get(index).ok_or(StorageError::Bounds)?))
            }),
            Items::Table(_) | Items::Queue(_) => return Err(StorageError::InvalidHandle),
        };
        Ok(value)
    })?
}

unsafe fn borrow_element(owner: Value, index: i64, kind: HandleKind) -> Value {
    let borrow = || {
        let guard = unsafe { expect_storage(owner, kind) }?.borrow(false)?;
        let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
        let element = guard.with_items(false, |items| match items {
            Items::Slot(item) => Ok(item.0),
            Items::Values(items) => items
                .get(index)
                .map(|item| item.0)
                .ok_or(StorageError::Bounds),
            Items::Bytes(bytes) if index >= bytes.len() => Err(StorageError::Bounds),
            Items::Ints(ints) if index >= ints.len() => Err(StorageError::Bounds),
            Items::Floats(floats) if index >= floats.len() => Err(StorageError::Bounds),
            Items::Bytes(_)
            | Items::Ints(_)
            | Items::Floats(_)
            | Items::Table(_)
            | Items::Queue(_) => Err(StorageError::InvalidElement),
        })??;
        let element = unsafe { storage(element) }.ok_or(StorageError::InvalidElement)?;
        let loan = element.borrow_with_container(false, guard.loan.clone())?;
        require_handle(box_buffer(loan))
    };
    checked(borrow())
}

#[no_mangle]
pub unsafe extern "C" fn reml_slot_borrow_checked_v1(owner: Value) -> Value {
    unsafe { borrow_element(owner, 0, HandleKind::Slot) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_borrow_at_checked_v1(owner: Value, index: i64) -> Value {
    unsafe { borrow_element(owner, index, HandleKind::Buffer) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_read_view_borrow_at_checked_v1(owner: Value, index: i64) -> Value {
    unsafe { borrow_element(owner, index, HandleKind::ReadView) }
}

unsafe fn storage_set(
    owner: Value,
    index: i64,
    value: Value,
    kind: HandleKind,
) -> Result<(), StorageError> {
    let raw_owner = owner;
    let owner = unsafe { expect_storage(raw_owner, kind) }?;
    let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
    // 置き換えた要素の最終解放は、格納領域のロックを外してから行う。
    let replaced = owner.write_items_for(raw_owner, |items| {
        match items {
            Items::Slot(item) => Ok(Some(std::mem::replace(item, unsafe {
                OwnedValue::retain(value)
            }))),
            Items::Values(values) => {
                let item = values.get_mut(index).ok_or(StorageError::Bounds)?;
                Ok(Some(std::mem::replace(item, unsafe {
                    OwnedValue::retain(value)
                })))
            }
            Items::Ints(ints) => {
                if index >= ints.len() {
                    return Err(StorageError::Bounds);
                }
                if let Some(v) = unsafe { signed_i64(value) } {
                    ints[index] = v;
                    return Ok(None);
                }
                let mut values = promote_ints_to_values(ints)?;
                let item = &mut values[index];
                let old = std::mem::replace(item, unsafe { OwnedValue::retain(value) });
                *items = Items::Values(values);
                Ok(Some(old))
            }
            Items::Floats(floats) => {
                if index >= floats.len() {
                    return Err(StorageError::Bounds);
                }
                if let Some(v) = unsafe { float_f64(value) } {
                    floats[index] = v;
                    return Ok(None);
                }
                let mut values = promote_floats_to_values(floats)?;
                let item = &mut values[index];
                let old = std::mem::replace(item, unsafe { OwnedValue::retain(value) });
                *items = Items::Values(values);
                Ok(Some(old))
            }
            Items::Bytes(bytes) => {
                *bytes.get_mut(index).ok_or(StorageError::Bounds)? =
                    unsafe { byte(value) }.ok_or(StorageError::InvalidHandle)?;
                Ok(None)
            }
            Items::Table(_) | Items::Queue(_) => Err(StorageError::InvalidHandle),
        }
    })??;
    drop(replaced);
    Ok(())
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_write_bytes_v1(
    loan: Value,
    source: *const u8,
    len: usize,
) -> bool {
    let Ok(loan) = (unsafe { expect_storage(loan, HandleKind::Buffer) }) else {
        return false;
    };
    if loan.loan.is_none() || (source.is_null() && len != 0) {
        return false;
    }
    let source = if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(source, len) }
    };
    let mut replaced = Vec::new();
    let written = loan.with_items(true, |items| match items {
        Items::Slot(_) | Items::Table(_) | Items::Queue(_) => None,
        Items::Bytes(bytes) => {
            bytes.get_mut(..len)?.copy_from_slice(source);
            Some(())
        }
        Items::Ints(ints) => {
            if len > ints.len() {
                return None;
            }
            let mut values = promote_ints_to_values(ints).ok()?;
            let fields = values.get_mut(..len)?;
            replaced.try_reserve_exact(len).ok()?;
            for (field, byte) in fields.iter_mut().zip(source) {
                replaced.push(std::mem::replace(
                    field,
                    OwnedValue(unsafe { reml_box_u64(u64::from(*byte)) }),
                ));
            }
            *items = Items::Values(values);
            Some(())
        }
        Items::Floats(floats) => {
            if len > floats.len() {
                return None;
            }
            let mut values = promote_floats_to_values(floats).ok()?;
            let fields = values.get_mut(..len)?;
            replaced.try_reserve_exact(len).ok()?;
            for (field, byte) in fields.iter_mut().zip(source) {
                replaced.push(std::mem::replace(
                    field,
                    OwnedValue(unsafe { reml_box_u64(u64::from(*byte)) }),
                ));
            }
            *items = Items::Values(values);
            Some(())
        }
        Items::Values(values) => {
            let fields = values.get_mut(..len)?;
            replaced.try_reserve_exact(len).ok()?;
            for (field, byte) in fields.iter_mut().zip(source) {
                replaced.push(std::mem::replace(
                    field,
                    OwnedValue(unsafe { reml_box_u64(u64::from(*byte)) }),
                ));
            }
            Some(())
        }
    });
    matches!(written, Ok(Some(())))
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_snapshot_bytes_v1(owner: Value, len: usize) -> Value {
    let Ok(owner) = (unsafe { expect_storage(owner, HandleKind::Buffer) }) else {
        return ptr::null_mut();
    };
    let Ok(Some(bytes)) = owner.with_items(false, |items| {
        if len > items.len() {
            return None;
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len).ok()?;
        match items {
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => return None,
            Items::Bytes(items) => bytes.extend_from_slice(items.get(..len)?),
            Items::Ints(items) => {
                for &v in items.get(..len)? {
                    bytes.push(u8::try_from(v).ok()?);
                }
            }
            Items::Floats(_) => return None,
            Items::Values(items) => {
                for value in items.get(..len)? {
                    bytes.push(unsafe { byte(value.0) }?);
                }
            }
        }
        Some(bytes)
    }) else {
        return ptr::null_mut();
    };
    unsafe { crate::native_value_codec::net_box_bytes(&bytes) }
}

fn checked<T: Default>(result: Result<T, StorageError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => {
            let (reason, message) = error.diagnostic();
            unsafe {
                reml_panic_raise_storage_v1(reason.as_ptr(), message.as_ptr(), message.len() as i64)
            };
            T::default()
        }
    }
}

pub(super) unsafe fn shuffle(owner: Value, rng: Value) {
    let result = unsafe { expect_storage(owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.with_items(true, |items| {
            crate::crypto_digest::with_rng(rng, |rng| match items {
                Items::Values(items) => rng.shuffle(items),
                Items::Ints(items) => rng.shuffle(items),
                Items::Floats(items) => rng.shuffle(items),
                Items::Bytes(items) => rng.shuffle(items),
                Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
            })
            .ok_or(StorageError::InvalidHandle)
        })?
    });
    checked(result);
}

fn require_handle(value: Value) -> Result<Value, StorageError> {
    (!value.is_null())
        .then_some(value)
        .ok_or(StorageError::InvalidHandle)
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_from_list_checked_v2(list: Value) -> Value {
    if !list.is_null() && unsafe { reml_get_type_tag(list) } != REML_TAG_LIST {
        return checked(Err(StorageError::InvalidHandle));
    }
    let len = unsafe { crate::collections_list_abi::runtime_random_list_len(list) };
    let mut node = list.cast::<crate::parse::ffi::reml_list_node_t>();
    if let Some(first) = unsafe { node.as_ref() } {
        if unsafe { signed_i64(first.head) }.is_some() {
            let mut ints = Vec::new();
            if ints.try_reserve_exact(len).is_err() {
                return checked(Err(StorageError::InvalidHandle));
            }
            while let Some(item) = unsafe { node.as_ref() } {
                if let Some(v) = unsafe { signed_i64(item.head) } {
                    ints.push(v);
                    node = item.tail;
                } else {
                    let mut values = match promote_ints_to_values(&ints) {
                        Ok(values) => values,
                        Err(error) => return checked(Err(error)),
                    };
                    if values.try_reserve_exact(len.saturating_sub(values.len())).is_err() {
                        return checked(Err(StorageError::InvalidHandle));
                    }
                    while let Some(rest) = unsafe { node.as_ref() } {
                        values.push(unsafe { OwnedValue::retain(rest.head) });
                        node = rest.tail;
                    }
                    return checked(require_handle(box_buffer(StorageHandle::new(
                        Items::Values(values),
                    ))));
                }
            }
            return checked(require_handle(box_buffer(StorageHandle::new(
                Items::Ints(ints),
            ))));
        } else if unsafe { float_f64(first.head) }.is_some() {
            let mut floats = Vec::new();
            if floats.try_reserve_exact(len).is_err() {
                return checked(Err(StorageError::InvalidHandle));
            }
            while let Some(item) = unsafe { node.as_ref() } {
                if let Some(v) = unsafe { float_f64(item.head) } {
                    floats.push(v);
                    node = item.tail;
                } else {
                    let mut values = match promote_floats_to_values(&floats) {
                        Ok(values) => values,
                        Err(error) => return checked(Err(error)),
                    };
                    if values.try_reserve_exact(len.saturating_sub(values.len())).is_err() {
                        return checked(Err(StorageError::InvalidHandle));
                    }
                    while let Some(rest) = unsafe { node.as_ref() } {
                        values.push(unsafe { OwnedValue::retain(rest.head) });
                        node = rest.tail;
                    }
                    return checked(require_handle(box_buffer(StorageHandle::new(
                        Items::Values(values),
                    ))));
                }
            }
            return checked(require_handle(box_buffer(StorageHandle::new(
                Items::Floats(floats),
            ))));
        }
    }
    let mut items = Vec::new();
    if items.try_reserve_exact(len).is_err() {
        return checked(Err(StorageError::InvalidHandle));
    }
    while let Some(item) = unsafe { node.as_ref() } {
        items.push(unsafe { OwnedValue::retain(item.head) });
        node = item.tail;
    }
    checked(require_handle(box_buffer(StorageHandle::new(
        Items::Values(items),
    ))))
}

fn buffer_collect_error(kind: &str, message: &str, audit: Option<IteratorCollectorAudit>) -> Value {
    use crate::collections_error_abi::{
        runtime_box_iterator_collector_audit, runtime_collect_error,
        runtime_collect_error_with_audit,
    };

    let tag =
        reml_contracts::stdlib::v3::collect_error_kind_tag(kind).expect("標準 CollectErrorKind");
    unsafe {
        if let Some(audit) = audit {
            let audit = runtime_box_iterator_collector_audit(audit);
            let error = runtime_collect_error_with_audit(tag, message, audit);
            crate::dec_ref(audit);
            error
        } else {
            runtime_collect_error(tag, message)
        }
    }
}

enum CapacityError {
    Overflow,
    Allocation,
}

impl CapacityError {
    fn collect_result(self, audit: Option<IteratorCollectorAudit>) -> Value {
        let (kind, message) = match self {
            Self::Overflow => ("CapacityOverflow", "Buffer の容量が範囲外です"),
            Self::Allocation => ("OutOfMemory", "Buffer の領域を確保できません"),
        };
        buffer_collect_error(kind, message, audit)
    }
}

fn reserve_items<T>(items: &mut Vec<T>, additional: usize) -> Result<(), CapacityError> {
    items
        .len()
        .checked_add(additional)
        .and_then(|capacity| std::alloc::Layout::array::<T>(capacity).ok())
        .ok_or(CapacityError::Overflow)?;
    items
        .try_reserve_exact(additional)
        .map_err(|_| CapacityError::Allocation)
}

fn shrink_items<T>(items: &mut Vec<T>) -> Result<(), CapacityError> {
    let len = items.len();
    if items.capacity() != len {
        let mut replacement = Vec::new();
        reserve_items(&mut replacement, len)?;
        replacement.append(items);
        *items = replacement;
    }
    Ok(())
}

fn collected_buffer(items: Vec<OwnedValue>, audit: Option<IteratorCollectorAudit>) -> Value {
    let buffer = box_buffer(StorageHandle::new(Items::Values(items)));
    if buffer.is_null() {
        return CapacityError::Allocation.collect_result(audit);
    }
    if let Some(audit) = audit {
        unsafe {
            crate::collections_container_abi::runtime_collect_outcome_with_audit(
                buffer,
                crate::collections_error_abi::runtime_box_iterator_collector_audit(audit),
            )
        }
    } else {
        crate::ok_result(buffer)
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_generate_checked_v1(count: i64, init: Value) -> Value {
    let Ok(length) = usize::try_from(count) else {
        return CapacityError::Overflow.collect_result(None);
    };
    let mut items = Vec::new();
    if let Err(error) = reserve_items(&mut items, length) {
        return error.collect_result(None);
    }
    let before = unsafe { crate::reml_panic_generation() };
    for index in 0..count {
        let input = OwnedValue(unsafe { crate::reml_box_i64(index) });
        let mut args = [input.0];
        let value = OwnedValue(unsafe { crate::reml_call_propagating(init, 1, args.as_mut_ptr()) });
        if unsafe { crate::reml_panic_generation() } != before {
            return ptr::null_mut();
        }
        items.push(value);
    }
    collected_buffer(items, None)
}

#[no_mangle]
pub extern "C" fn reml_buffer_with_capacity_checked_v1(capacity: i64) -> Value {
    let Ok(capacity) = usize::try_from(capacity) else {
        return CapacityError::Overflow.collect_result(None);
    };
    let mut items = Vec::new();
    match reserve_items(&mut items, capacity) {
        Ok(()) => collected_buffer(items, None),
        Err(error) => error.collect_result(None),
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_from_iter_checked_v1(iter: Value) -> Value {
    unsafe { collect_buffer_from_iter(iter, BUFFER_FROM_ITER) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_std_collections_iter_collect_buffer_v1(iter: Value) -> Value {
    unsafe { collect_buffer_from_iter(iter, ITER_COLLECT_BUFFER) }
}

unsafe fn collect_buffer_from_iter(iter: Value, operation: &str) -> Value {
    let audit = |accepted: usize| {
        (operation == ITER_COLLECT_BUFFER).then(|| {
            #[cfg(feature = "iter_ffi_exports")]
            let mut audit = unsafe { crate::prelude::iter::ffi::iterator_collector_audit(iter) }
                .unwrap_or_default();
            #[cfg(not(feature = "iter_ffi_exports"))]
            let mut audit = IteratorCollectorAudit::default();
            audit.set_items_accepted(accepted as u64);
            audit
        })
    };
    let invalid =
        || buffer_collect_error("IteratorFailure", "Buffer の反復入力が無効です", audit(0));
    let mut items = Vec::new();
    #[cfg(feature = "iter_ffi_exports")]
    {
        use std::ops::ControlFlow;

        let mut capacity_error = None;
        let traversed = unsafe {
            crate::prelude::iter::ffi::visit_iter_with_errors(iter, true, operation, |value| {
                if items.len() == items.capacity() {
                    let growth = items.len().max(4);
                    if let Err(error) = reserve_items(&mut items, growth) {
                        capacity_error = Some(error);
                        return ControlFlow::Break(std::ptr::null_mut());
                    }
                }
                items.push(OwnedValue::retain(value));
                ControlFlow::Continue(())
            })
        };
        match traversed {
            Ok(Some(ControlFlow::Continue(()))) => {}
            Ok(Some(ControlFlow::Break(result))) => {
                return match capacity_error {
                    Some(error) => error.collect_result(audit(items.len())),
                    None => result,
                };
            }
            Ok(None) => return invalid(),
            Err(error) => {
                return crate::collections_error_abi::runtime_iter_source_error_with_audit(
                    *error,
                    "Buffer の反復入力で失敗しました",
                    audit(items.len()).unwrap_or_default(),
                );
            }
        }
    }
    #[cfg(not(feature = "iter_ffi_exports"))]
    {
        let Some(values) =
            (unsafe { crate::collections_iter_owner::runtime_iter_values_from_input(iter) })
        else {
            return invalid();
        };
        if let Err(error) = reserve_items(&mut items, values.len()) {
            return error.collect_result(audit(0));
        }
        items.extend(
            values
                .into_iter()
                .map(|value| unsafe { OwnedValue::retain(value) }),
        );
    }
    let audit = audit(items.len());
    collected_buffer(items, audit)
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_get_checked_v1(owner: Value, index: i64) -> Value {
    checked(unsafe { storage_get(owner, index, HandleKind::Buffer) })
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_get_i64_checked_v1(owner: Value, index: i64) -> i64 {
    let raw_owner = owner;
    let get = || -> Result<i64, StorageError> {
        let owner = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }?;
        let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
        owner.read_items_for(raw_owner, |items| match items {
            Items::Ints(ints) => ints.get(index).copied().ok_or(StorageError::Bounds),
            Items::Floats(_) => Err(StorageError::InvalidHandle),
            Items::Values(values) => {
                let ptr = values.get(index).ok_or(StorageError::Bounds)?.0;
                unsafe { signed_i64(ptr) }.ok_or(StorageError::InvalidHandle)
            }
            Items::Bytes(bytes) => bytes
                .get(index)
                .map(|&b| i64::from(b))
                .ok_or(StorageError::Bounds),
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => Err(StorageError::InvalidHandle),
        })?
    };
    checked(get())
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_get_f64_checked_v1(owner: Value, index: i64) -> f64 {
    let raw_owner = owner;
    let get = || -> Result<f64, StorageError> {
        let owner = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }?;
        let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
        owner.read_items_for(raw_owner, |items| match items {
            Items::Floats(floats) => floats.get(index).copied().ok_or(StorageError::Bounds),
            Items::Values(values) => {
                let ptr = values.get(index).ok_or(StorageError::Bounds)?.0;
                unsafe { float_f64(ptr) }.ok_or(StorageError::InvalidHandle)
            }
            Items::Ints(_)
            | Items::Bytes(_)
            | Items::Slot(_)
            | Items::Table(_)
            | Items::Queue(_) => Err(StorageError::InvalidHandle),
        })?
    };
    checked(get())
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_read_at_checked_v1(owner: Value, index: i64) -> Value {
    checked(unsafe { storage_get(owner, index, HandleKind::Buffer) })
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_max_by_key_checked_v1(owner: Value, key: Value) -> Value {
    let select = || {
        let source = unsafe { expect_storage(owner, HandleKind::Buffer) }?.borrow(false)?;
        let length = source.with_items(false, |items| items.len())?;
        let mut best = None;
        let generation = unsafe { crate::reml_panic_generation() };
        for index in 0..length {
            let item = storage_get_at(&source, index)?;
            let mut args = [item.0];
            let score = OwnedValue(unsafe { crate::reml_call_propagating(key, 1, args.as_mut_ptr()) });
            if unsafe { crate::reml_panic_generation() } != generation {
                return Ok(ptr::null_mut());
            }
            if score.0.is_null() || unsafe { reml_get_type_tag(score.0) } != REML_TAG_INT {
                return Err(StorageError::InvalidHandle);
            }
            let bits = unsafe { reml_unbox_i64(score.0) };
            let score = if unsafe { crate::reml_boxed_int_is_unsigned(score.0) } {
                i128::from(bits as u64)
            } else {
                i128::from(bits)
            };
            if best.as_ref().is_none_or(|(previous, _)| score > *previous) {
                best = Some((score, item));
            }
        }
        Ok(best.map_or(ptr::null_mut(), |(_, item)| {
            crate::errors_adt_abi::reml_std_errors_option_some_v1(item.into_raw())
        }))
    };
    checked(select())
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_set_checked_v1(owner: Value, index: i64, value: Value) {
    checked(unsafe { storage_set(owner, index, value, HandleKind::Buffer) });
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_set_i64_checked_v1(owner: Value, index: i64, value: i64) {
    let raw_owner = owner;
    let set = || -> Result<(), StorageError> {
        let owner = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }?;
        let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
        let replaced = owner.write_items_for(raw_owner, |items| match items {
            Items::Ints(ints) => {
                let slot = ints.get_mut(index).ok_or(StorageError::Bounds)?;
                *slot = value;
                Ok(None)
            }
            Items::Floats(floats) => {
                if index >= floats.len() {
                    return Err(StorageError::Bounds);
                }
                let mut values = promote_floats_to_values(floats)?;
                let item = &mut values[index];
                let boxed = unsafe { reml_box_i64_shared(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                let old = std::mem::replace(item, OwnedValue(boxed));
                *items = Items::Values(values);
                Ok(Some(old))
            }
            Items::Values(values) => {
                let item = values.get_mut(index).ok_or(StorageError::Bounds)?;
                let boxed = unsafe { reml_box_i64_shared(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                Ok(Some(std::mem::replace(item, OwnedValue(boxed))))
            }
            Items::Bytes(bytes) => {
                let slot = bytes.get_mut(index).ok_or(StorageError::Bounds)?;
                *slot = u8::try_from(value).map_err(|_| StorageError::InvalidHandle)?;
                Ok(None)
            }
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => Err(StorageError::InvalidHandle),
        })??;
        drop(replaced);
        Ok(())
    };
    checked(set());
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_set_f64_checked_v1(owner: Value, index: i64, value: f64) {
    let raw_owner = owner;
    let set = || -> Result<(), StorageError> {
        let owner = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }?;
        let index = usize::try_from(index).map_err(|_| StorageError::Bounds)?;
        let replaced = owner.write_items_for(raw_owner, |items| match items {
            Items::Floats(floats) => {
                let slot = floats.get_mut(index).ok_or(StorageError::Bounds)?;
                *slot = value;
                Ok(None)
            }
            Items::Values(values) => {
                let item = values.get_mut(index).ok_or(StorageError::Bounds)?;
                let boxed = unsafe { crate::reml_box_float(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                Ok(Some(std::mem::replace(item, OwnedValue(boxed))))
            }
            Items::Ints(ints) => {
                if index >= ints.len() {
                    return Err(StorageError::Bounds);
                }
                let mut values = promote_ints_to_values(ints)?;
                let item = &mut values[index];
                let boxed = unsafe { crate::reml_box_float(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                let old = std::mem::replace(item, OwnedValue(boxed));
                *items = Items::Values(values);
                Ok(Some(old))
            }
            Items::Bytes(_) => Err(StorageError::InvalidHandle),
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => Err(StorageError::InvalidHandle),
        })??;
        drop(replaced);
        Ok(())
    };
    checked(set());
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_swap_checked_v1(owner: Value, first: i64, second: i64) {
    checked(unsafe { buffer_swap(owner, first, second) });
}

unsafe fn buffer_swap(owner: Value, first: i64, second: i64) -> Result<(), StorageError> {
    let raw_owner = owner;
    let owner = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }?;
    let first = usize::try_from(first).map_err(|_| StorageError::Bounds)?;
    let second = usize::try_from(second).map_err(|_| StorageError::Bounds)?;
    owner.write_items_for(raw_owner, |items| {
        if first >= items.len() || second >= items.len() {
            return Err(StorageError::Bounds);
        }
        match items {
            Items::Values(values) => values.swap(first, second),
            Items::Ints(ints) => ints.swap(first, second),
            Items::Floats(floats) => floats.swap(first, second),
            Items::Bytes(bytes) => bytes.swap(first, second),
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => return Err(StorageError::InvalidHandle),
        }
        Ok(())
    })?
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_len_checked_v1(owner: Value) -> i64 {
    let raw_owner = owner;
    checked(
        unsafe { expect_storage(raw_owner, HandleKind::Buffer) }
            .and_then(|owner| owner.read_items_for(raw_owner, |items| items.len() as i64)),
    )
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_borrow_read_checked_v1(owner: Value) -> Value {
    let result = unsafe { expect_storage(owner, HandleKind::Buffer) }
        .and_then(|owner| owner.borrow(false))
        .and_then(|loan| require_handle(box_buffer(loan)));
    checked(result)
}

/// `value` の所有権を受け取り、成功した場合にだけ末尾へ追加する。
#[no_mangle]
pub unsafe extern "C" fn reml_buffer_push_checked_v1(owner: Value, value: Value) {
    let raw_owner = owner;
    let mut value = Some(OwnedValue(value));
    let result = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.write_items_for(raw_owner, |items| {
            match items {
                Items::Values(items) => {
                    items.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                    items.push(value.take().expect("追加する所有要素"));
                }
                Items::Ints(ints) => {
                    let val_ptr = value.as_ref().expect("追加する整数要素").0;
                    if let Some(v) = unsafe { signed_i64(val_ptr) } {
                        ints.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                        ints.push(v);
                    } else {
                        let mut values = promote_ints_to_values(ints)?;
                        values.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                        values.push(value.take().expect("追加する所有要素"));
                        *items = Items::Values(values);
                    }
                }
                Items::Floats(floats) => {
                    let val_ptr = value.as_ref().expect("追加する浮動小数点要素").0;
                    if let Some(v) = unsafe { float_f64(val_ptr) } {
                        floats.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                        floats.push(v);
                    } else {
                        let mut values = promote_floats_to_values(floats)?;
                        values.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                        values.push(value.take().expect("追加する所有要素"));
                        *items = Items::Values(values);
                    }
                }
                Items::Bytes(items) => {
                    let byte = unsafe { byte(value.as_ref().expect("追加するバイト").0) }
                        .ok_or(StorageError::InvalidHandle)?;
                    items.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                    items.push(byte);
                }
                Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
            }
            Ok(())
        })?
    });
    drop(value);
    checked(result);
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_push_i64_checked_v1(owner: Value, value: i64) {
    let raw_owner = owner;
    let result = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.write_items_for(raw_owner, |items| match items {
            Items::Ints(ints) => {
                ints.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                ints.push(value);
                Ok(())
            }
            Items::Floats(floats) => {
                let mut values = promote_floats_to_values(floats)?;
                values.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                let boxed = unsafe { reml_box_i64_shared(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                values.push(OwnedValue(boxed));
                *items = Items::Values(values);
                Ok(())
            }
            Items::Values(values) => {
                if values.is_empty() {
                    let mut ints = Vec::new();
                    ints.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                    ints.push(value);
                    *items = Items::Ints(ints);
                    return Ok(());
                }
                values.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                let boxed = unsafe { reml_box_i64_shared(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                values.push(OwnedValue(boxed));
                Ok(())
            }
            Items::Bytes(bytes) => {
                let b = u8::try_from(value).map_err(|_| StorageError::InvalidHandle)?;
                bytes.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                bytes.push(b);
                Ok(())
            }
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
        })?
    });
    checked(result);
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_push_f64_checked_v1(owner: Value, value: f64) {
    let raw_owner = owner;
    let result = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.write_items_for(raw_owner, |items| match items {
            Items::Floats(floats) => {
                floats.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                floats.push(value);
                Ok(())
            }
            Items::Values(values) => {
                if values.is_empty() {
                    let mut floats = Vec::new();
                    floats.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                    floats.push(value);
                    *items = Items::Floats(floats);
                    return Ok(());
                }
                values.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                let boxed = unsafe { crate::reml_box_float(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                values.push(OwnedValue(boxed));
                Ok(())
            }
            Items::Ints(ints) => {
                let mut values = promote_ints_to_values(ints)?;
                values.try_reserve(1).map_err(|_| StorageError::Allocation)?;
                let boxed = unsafe { crate::reml_box_float(value) };
                if boxed.is_null() {
                    return Err(StorageError::Allocation);
                }
                values.push(OwnedValue(boxed));
                *items = Items::Values(values);
                Ok(())
            }
            Items::Bytes(_) => Err(StorageError::InvalidHandle),
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
        })?
    });
    checked(result);
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_pop_checked_v1(owner: Value) -> Value {
    let raw_owner = owner;
    let result = unsafe { expect_storage(raw_owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.write_items_for(raw_owner, |items| match items {
            Items::Values(items) => items.pop(),
            Items::Ints(ints) => ints
                .pop()
                .map(|v| OwnedValue(unsafe { reml_box_i64_shared(v) })),
            Items::Floats(floats) => floats
                .pop()
                .map(|v| OwnedValue(unsafe { crate::reml_box_float(v) })),
            Items::Bytes(items) => items
                .pop()
                .map(|value| OwnedValue(unsafe { reml_box_u64(u64::from(value)) })),
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
        })
    });
    checked(result).map_or(ptr::null_mut(), |value| {
        crate::errors_adt_abi::reml_std_errors_option_some_v1(value.into_raw())
    })
}

#[no_mangle]
pub extern "C" fn reml_queue_new_checked_v1() -> Value {
    checked(require_handle(box_buffer(StorageHandle::new(Items::Queue(
        VecDeque::new(),
    )))).map_err(|_| StorageError::QueueAllocation))
}

#[no_mangle]
pub unsafe extern "C" fn reml_queue_len_checked_v1(owner: Value) -> i64 {
    let raw_owner = owner;
    checked(
        unsafe { expect_storage(raw_owner, HandleKind::Queue) }
            .and_then(|owner| owner.read_items_for(raw_owner, |items| items.len() as i64)),
    )
}

#[no_mangle]
pub unsafe extern "C" fn reml_queue_push_back_checked_v1(owner: Value, value: Value) {
    let raw_owner = owner;
    let mut value = Some(OwnedValue(value));
    let result = (|| {
        let owner = unsafe { expect_storage(raw_owner, HandleKind::Queue) }?;
        owner.write_items_for(raw_owner, |items| {
            let Items::Queue(items) = items else {
                return Err(StorageError::InvalidHandle);
            };
            items.try_reserve(1).map_err(|_| StorageError::QueueAllocation)?;
            items.push_back(value.take().expect("追加する所有要素"));
            Ok(())
        })?
    })();
    drop(value);
    checked(result);
}

#[no_mangle]
pub unsafe extern "C" fn reml_queue_pop_front_checked_v1(owner: Value) -> Value {
    let raw_owner = owner;
    let take = || {
        let owner = unsafe { expect_storage(raw_owner, HandleKind::Queue) }?;
        owner.write_items_for(raw_owner, |items| {
            let Items::Queue(items) = items else {
                return Err(StorageError::InvalidHandle);
            };
            let Some(value) = items.front() else {
                return Ok(ptr::null_mut());
            };
            // Some(None) などの包みを確保できてから、キューが持つ所有権を解放する。
            let payload = unsafe { OwnedValue::retain(value.0) };
            let result = crate::errors_adt_abi::reml_std_errors_option_some_v1(payload.into_raw());
            if result.is_null() {
                return Err(StorageError::QueueAllocation);
            }
            items.pop_front();
            Ok(result)
        })?
    };
    checked(take())
}

unsafe fn resize_result(
    owner: Value,
    resize: impl FnOnce(&mut Items) -> Result<(), CapacityError>,
) -> Value {
    let result = unsafe { expect_storage(owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.with_items(true, |items| {
            let success = OwnedValue(crate::ok_result(ptr::null_mut()));
            if success.0.is_null() {
                return Err(CapacityError::Allocation);
            }
            resize(items)?;
            Ok(success)
        })
    });
    match checked(result.map(Some)) {
        Some(Ok(value)) => value.into_raw(),
        Some(Err(error)) => error.collect_result(None),
        None => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_reserve_checked_v1(owner: Value, additional: i64) -> Value {
    unsafe {
        resize_result(owner, |items| {
            let additional = usize::try_from(additional).map_err(|_| CapacityError::Overflow)?;
            match items {
                Items::Values(items) => reserve_items(items, additional),
                Items::Ints(items) => reserve_items(items, additional),
                Items::Floats(items) => reserve_items(items, additional),
                Items::Bytes(items) => reserve_items(items, additional),
                Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
            }
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_shrink_to_fit_checked_v1(owner: Value) -> Value {
    unsafe {
        resize_result(owner, |items| match items {
            Items::Values(items) => shrink_items(items),
            Items::Ints(items) => shrink_items(items),
            Items::Floats(items) => shrink_items(items),
            Items::Bytes(items) => shrink_items(items),
            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_slot_new_checked_v1(value: Value) -> Value {
    let value = unsafe { OwnedValue::retain(value) };
    checked(require_handle(box_buffer(StorageHandle::new(Items::Slot(
        value,
    )))))
}

#[no_mangle]
pub unsafe extern "C" fn reml_slot_get_checked_v1(owner: Value) -> Value {
    checked(unsafe { storage_get(owner, 0, HandleKind::Slot) })
}

#[no_mangle]
pub unsafe extern "C" fn reml_slot_set_checked_v1(owner: Value, value: Value) {
    checked(unsafe { storage_set(owner, 0, value, HandleKind::Slot) });
}

unsafe fn alias(owner: Value, from: HandleKind, to: HandleKind) -> Value {
    checked(
        unsafe { expect_storage(owner, from) }
            .and_then(|owner| owner.owned_alias(to))
            .and_then(|alias| require_handle(box_buffer(alias))),
    )
}

#[no_mangle]
pub unsafe extern "C" fn reml_slot_share_checked_v1(owner: Value) -> Value {
    unsafe { alias(owner, HandleKind::Slot, HandleKind::Slot) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_slot_freeze_checked_v1(owner: Value) -> Value {
    checked(unsafe { storage_get(owner, 0, HandleKind::Slot) })
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_share_checked_v1(owner: Value) -> Value {
    unsafe { alias(owner, HandleKind::Buffer, HandleKind::Buffer) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_freeze_checked_v1(owner: Value) -> Value {
    let frozen = unsafe { expect_storage(owner, HandleKind::Buffer) }.and_then(|owner| {
        owner.with_items(false, |items| {
            let mut list = unsafe { crate::List_u002Eempty() };
            match items {
                Items::Ints(ints) => {
                    for &v in ints.iter().rev() {
                        let value = OwnedValue(unsafe { reml_box_i64_shared(v) });
                        list = unsafe {
                            crate::collections_list_abi::runtime_list_push_front_owned_local(
                                list, value.0,
                            )
                        };
                    }
                }
                Items::Floats(floats) => {
                    for &v in floats.iter().rev() {
                        let value = OwnedValue(unsafe { crate::reml_box_float(v) });
                        list = unsafe {
                            crate::collections_list_abi::runtime_list_push_front_owned_local(
                                list, value.0,
                            )
                        };
                    }
                }
                Items::Values(values) => {
                    for value in values.iter().rev() {
                        list = unsafe {
                            crate::collections_list_abi::runtime_list_push_front_owned_local(
                                list, value.0,
                            )
                        };
                    }
                }
                Items::Bytes(bytes) => {
                    for &byte in bytes.iter().rev() {
                        let value = OwnedValue(unsafe { reml_box_u64(u64::from(byte)) });
                        list = unsafe {
                            crate::collections_list_abi::runtime_list_push_front_owned_local(
                                list, value.0,
                            )
                        };
                    }
                }
                Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
            }
            list
        })
    });
    checked(frozen)
}

#[no_mangle]
pub unsafe extern "C" fn reml_buffer_view_checked_v1(owner: Value) -> Value {
    unsafe { alias(owner, HandleKind::Buffer, HandleKind::ReadView) }
}

#[no_mangle]
pub unsafe extern "C" fn reml_read_view_get_checked_v1(owner: Value, index: i64) -> Value {
    checked(unsafe { storage_get(owner, index, HandleKind::ReadView) })
}

#[no_mangle]
pub unsafe extern "C" fn reml_read_view_len_checked_v1(owner: Value) -> i64 {
    checked(
        unsafe { expect_storage(owner, HandleKind::ReadView) }
            .and_then(|owner| owner.with_items(false, |items| items.len() as i64)),
    )
}

/// 内部の Table を一つの所有ハンドルとして公開する。
pub(super) fn wrap_table_owned(table: Value) -> Value {
    checked(require_handle(table).and_then(|table| {
        let handle = StorageHandle::new(Items::Table(OwnedValue(table)));
        require_handle(box_buffer(handle))
    }))
}

unsafe fn with_table<T>(
    owner: Value,
    write: bool,
    body: impl FnOnce(Value) -> T,
) -> Result<T, StorageError> {
    let owner = unsafe { expect_storage(owner, HandleKind::Table) }?;
    owner.with_items(write, |items| match items {
        Items::Table(table) => body(table.0),
        _ => unreachable!("Table の格納領域"),
    })
}

pub(super) unsafe fn call_table<T: Default>(
    owner: Value,
    write: bool,
    body: impl FnOnce(Value) -> T,
) -> T {
    checked(unsafe { with_table(owner, write, body) })
}

/// 解放するまで書き込みの借用を保つハンドルを返す。借用できなければ NULL を返す。
pub(super) unsafe fn hold_table(owner: Value) -> Value {
    checked(
        unsafe { expect_storage(owner, HandleKind::Table) }
            .and_then(|table| table.borrow(true))
            .and_then(|table| require_handle(box_buffer(table))),
    )
}

/// キーと値を受け取り、現在の格納位置を更新する。
#[no_mangle]
pub unsafe extern "C" fn reml_table_insert_checked_v2(owner: Value, key: Value, value: Value) {
    let key = OwnedValue(key);
    let value = OwnedValue(value);
    let mut previous = ptr::null_mut();
    let result = unsafe {
        with_table(owner, true, |table| {
            reml_private_table_insert(table, key.0, value.0, &mut previous)
                .then_some(())
                .ok_or(StorageError::TableAllocation)
        })
    }
    .and_then(|result| result);
    // 最終解放から別の格納操作が呼ばれても、今回のアクセス権を返し終えている。
    drop(OwnedValue(previous));
    drop(key);
    drop(value);
    checked(result);
}

#[no_mangle]
pub unsafe extern "C" fn reml_table_share_checked_v2(owner: Value) -> Value {
    unsafe { alias(owner, HandleKind::Table, HandleKind::Table) }
}

/// 全借用が成立してから、呼び出し中だけ使えるハンドルを公開する。
#[no_mangle]
pub unsafe extern "C" fn reml_storage_scope_acquire_v1(
    count: usize,
    owners: *const Value,
    write_modes: *const u8,
    borrowed: *mut Value,
) -> Value {
    let acquire = || {
        let mut loans = Vec::with_capacity(count);
        for index in 0..count {
            let owner =
                unsafe { storage(*owners.add(index)) }.ok_or(StorageError::InvalidHandle)?;
            let loan = owner.borrow(unsafe { *write_modes.add(index) } != 0)?;
            loans.push(OwnedValue(require_handle(box_buffer(loan))?));
        }
        for (index, loan) in loans.iter().enumerate() {
            unsafe { borrowed.add(index).write(loan.0) };
        }
        Ok(Box::into_raw(Box::new(loans)).cast())
    };
    checked(acquire())
}

#[no_mangle]
pub unsafe extern "C" fn reml_storage_scope_release_v1(scope: Value) {
    unsafe { drop(Box::from_raw(scope.cast::<Vec<OwnedValue>>())) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_value_codec::net_bytes_from_value;
    use crate::parse::ffi::reml_string_t;
    use std::io::Write;

    unsafe extern "C" {
        fn reml_std_io_reader_open(path: reml_string_t) -> Value;
        fn reml_std_io_reader_read_buffer_v2(reader: Value, buffer: Value) -> Value;
        fn reml_std_io_stream_read_v2(reader: Value, limit: i64, callback: Value) -> Value;
        fn reml_std_io_buffered_with_reader_v3(
            reader: Value,
            capacity: i64,
            callback: Value,
        ) -> Value;
        fn reml_std_io_read_line_v2(reader: Value) -> Value;
        fn reml_closure__reml_std_io_reader_read_buffer_v2(
            env: Value,
            argc: i64,
            argv: *mut Value,
        ) -> Value;
        pub(super) fn reml_closure_new(env: Value, entry: *const c_void) -> Value;
        fn reml_is_ctor_Ok(result: Value) -> bool;
        fn reml_is_ctor_Err(result: Value) -> bool;
        fn reml_ctor_payload_Ok(result: Value) -> Value;
    }

    #[test]
    fn element_loan_keeps_the_container_and_element_read_locked() {
        unsafe {
            let value = OwnedValue(crate::reml_box_i64(7));
            let element = OwnedValue(reml_slot_new_checked_v1(value.0));
            let container = OwnedValue(reml_slot_new_checked_v1(element.0));
            let token = OwnedValue(reml_slot_borrow_checked_v1(container.0));
            let reborrow = storage(token.0).unwrap().borrow(false).unwrap();
            drop(token);

            let element = storage(element.0).unwrap();
            let container = storage(container.0).unwrap();
            assert!(matches!(element.borrow(true), Err(StorageError::Conflict)));
            assert!(matches!(
                container.borrow(true),
                Err(StorageError::Conflict)
            ));
            assert!(matches!(reborrow.borrow(true), Err(StorageError::ReadOnly)));
            drop(reborrow);
            assert!(container.borrow(true).is_ok());
            assert!(element.borrow(true).is_ok());
        }
    }

    #[test]
    fn buffer_abi_capacity_reserves_slots_without_creating_elements() {
        unsafe {
            for capacity in [0, 8] {
                let result = OwnedValue(reml_buffer_with_capacity_checked_v1(capacity));
                assert!(reml_is_ctor_Ok(result.0));
                let buffer = reml_ctor_payload_Ok(result.0);
                let handle = expect_storage(buffer, HandleKind::Buffer).unwrap();
                let allocation = || {
                    handle
                        .with_items(false, |items| match items {
                            Items::Values(items) => (items.as_ptr(), items.capacity()),
                            _ => unreachable!("型を消去した Buffer"),
                        })
                        .unwrap()
                };
                let reserved = allocation();
                assert!(reserved.1 >= capacity as usize);
                assert_eq!(reml_buffer_len_checked_v1(buffer), 0);
                for value in 0..capacity {
                    reml_buffer_push_checked_v1(buffer, reml_box_u64(value as u64));
                }
                assert_eq!(allocation(), reserved);
                assert_eq!(reml_buffer_len_checked_v1(buffer), capacity);
            }
        }
    }

    #[test]
    fn buffer_abi_resizes_values_and_compact_bytes_without_changing_elements() {
        unsafe {
            for items in [
                Items::Values(vec![
                    OwnedValue(reml_box_u64(7)),
                    OwnedValue(reml_box_u64(255)),
                ]),
                Items::Bytes(vec![7, 255]),
            ] {
                let buffer = OwnedValue(box_buffer(StorageHandle::new(items)));
                let handle = expect_storage(buffer.0, HandleKind::Buffer).unwrap();
                let capacity = || {
                    handle
                        .with_items(false, |items| match items {
                            Items::Values(items) => items.capacity(),
                            Items::Ints(items) => items.capacity(),
                            Items::Floats(items) => items.capacity(),
                            Items::Bytes(items) => items.capacity(),
                            Items::Slot(_) | Items::Table(_) | Items::Queue(_) => unreachable!("Buffer の格納領域"),
                        })
                        .unwrap()
                };

                let result = OwnedValue(reml_buffer_reserve_checked_v1(buffer.0, 16));
                assert!(reml_is_ctor_Ok(result.0));
                let expanded = capacity();
                assert!(expanded >= 18);
                for invalid in [-1, i64::MAX] {
                    let result = OwnedValue(reml_buffer_reserve_checked_v1(buffer.0, invalid));
                    assert!(reml_is_ctor_Err(result.0));
                    assert_eq!(capacity(), expanded);
                }
                let result = OwnedValue(reml_buffer_shrink_to_fit_checked_v1(buffer.0));
                assert!(reml_is_ctor_Ok(result.0));
                assert_eq!(capacity(), 2);
                assert_eq!(reml_buffer_len_checked_v1(buffer.0), 2);
                for (index, expected) in [7, 255].into_iter().enumerate() {
                    let element = OwnedValue(reml_buffer_get_checked_v1(buffer.0, index as i64));
                    assert_eq!(reml_unbox_i64(element.0), expected);
                }
            }
        }
    }

    #[test]
    fn swap_checks_both_indices_and_requires_exclusive_permission() {
        unsafe {
            let buffer = OwnedValue(box_buffer(StorageHandle::new(Items::Bytes(vec![4, 9]))));
            for (first, second) in [(-1, 1), (0, 2), (2, 2)] {
                assert!(matches!(buffer_swap(buffer.0, first, second), Err(StorageError::Bounds)));
            }
            let snapshot = OwnedValue(reml_buffer_snapshot_bytes_v1(buffer.0, 2));
            assert_eq!(net_bytes_from_value(snapshot.0).unwrap(), [4, 9]);

            let read = storage(buffer.0).unwrap().borrow(false).unwrap();
            assert!(matches!(buffer_swap(buffer.0, 0, 1), Err(StorageError::Conflict)));
            drop(read);
            assert!(buffer_swap(buffer.0, 0, 0).is_ok());
            assert!(buffer_swap(buffer.0, 0, 1).is_ok());
            let snapshot = OwnedValue(reml_buffer_snapshot_bytes_v1(buffer.0, 2));
            assert_eq!(net_bytes_from_value(snapshot.0).unwrap(), [9, 4]);
        }
    }

    #[test]
    fn buffer_abi_blocks_aliases_and_keeps_a_parent_for_live_reborrows() {
        unsafe {
            let buffer = OwnedValue(reml_buffer_zero_bytes_v1(3));
            let first = OwnedValue(reml_buffer_borrow_mut_v1(buffer.0));
            let nested = OwnedValue(reml_buffer_borrow_mut_v1(first.0));
            assert!(!nested.0.is_null());
            let mut len = usize::MAX;
            assert!(!reml_buffer_len_v1(buffer.0, &mut len));
            assert!(!reml_buffer_len_v1(first.0, &mut len));
            assert!(reml_buffer_len_v1(nested.0, &mut len));
            assert_eq!(len, 3);
            drop(first);
            assert!(reml_buffer_borrow_mut_v1(buffer.0).is_null());
            assert!(reml_buffer_write_bytes_v1(nested.0, [0, 255].as_ptr(), 2));
            drop(nested);
            let snapshot = OwnedValue(reml_buffer_snapshot_bytes_v1(buffer.0, 2));
            assert!(reml_buffer_snapshot_bytes_v1(buffer.0, 4).is_null());
            let value = OwnedValue(reml_box_u64(41));
            assert!(reml_buffer_set_v1(buffer.0, 1, value.0));
            assert_eq!(net_bytes_from_value(snapshot.0).unwrap(), [0, 255]);
            let mut result = ptr::null_mut();
            assert!(reml_buffer_get_v1(buffer.0, 1, &mut result));
            let result = OwnedValue(result);
            assert_eq!(reml_unbox_i64(result.0), 41);
        }
    }

    #[test]
    fn buffer_abi_allows_multiple_readers_and_restores_the_parent_after_reborrow() {
        let owner = StorageHandle::new(Items::Bytes(vec![7]));
        let alias = owner.owned_alias(HandleKind::Buffer).unwrap();
        let read_only = owner.owned_alias(HandleKind::ReadView).unwrap();
        let writer = owner.borrow(true).unwrap();
        let readers = [writer.borrow(false).unwrap(), writer.borrow(false).unwrap()];
        assert!(matches!(
            alias.permission(false),
            Err(StorageError::Conflict)
        ));
        assert!(matches!(
            writer.permission(true),
            Err(StorageError::Conflict)
        ));
        assert!(matches!(
            readers[0].permission(true),
            Err(StorageError::ReadOnly)
        ));
        drop(readers);
        assert!(writer.permission(true).is_ok());
        drop(writer);
        assert!(read_only.permission(false).is_ok());
        assert!(matches!(
            read_only.permission(true),
            Err(StorageError::ReadOnly)
        ));
    }

    #[test]
    fn buffer_abi_native_reader_writes_only_the_prefix_and_keeps_eof_stable() {
        let mut input = tempfile::NamedTempFile::new().unwrap();
        input.write_all(&[65, 0, 255]).unwrap();
        let mut path = input.path().to_str().unwrap().as_bytes().to_vec();
        unsafe {
            let opened = OwnedValue(reml_std_io_reader_open(reml_string_t {
                data: path.as_mut_ptr().cast(),
                length: path.len() as i64,
            }));
            assert!(reml_is_ctor_Ok(opened.0));
            let reader = reml_ctor_payload_Ok(opened.0);
            let original = OwnedValue(crate::bytes_array_abi::runtime_box_bytes_array(&[77; 4]));
            let buffer = OwnedValue(reml_buffer_from_array_v1(original.0));
            let rejected = OwnedValue(reml_std_io_reader_read_buffer_v2(reader, original.0));
            assert!(reml_is_ctor_Err(rejected.0));
            let empty = OwnedValue(reml_buffer_zero_bytes_v1(0));
            for (buffer, expected) in [(empty.0, 0), (buffer.0, 3), (buffer.0, 0)] {
                let result = OwnedValue(reml_std_io_reader_read_buffer_v2(reader, buffer));
                assert!(reml_is_ctor_Ok(result.0));
                assert_eq!(reml_unbox_i64(reml_ctor_payload_Ok(result.0)), expected);
            }
            let snapshot = OwnedValue(reml_buffer_snapshot_bytes_v1(buffer.0, 4));
            assert_eq!(net_bytes_from_value(snapshot.0).unwrap(), [65, 0, 255, 77]);
            assert_eq!(net_bytes_from_value(original.0).unwrap(), [77; 4]);
        }
    }

    #[test]
    fn buffer_abi_native_stream_read_snapshots_the_callback_prefix() {
        let mut input = tempfile::NamedTempFile::new().unwrap();
        input.write_all(&[65, 0, 255]).unwrap();
        let mut path = input.path().to_str().unwrap().as_bytes().to_vec();
        unsafe {
            let opened = OwnedValue(reml_std_io_reader_open(reml_string_t {
                data: path.as_mut_ptr().cast(),
                length: path.len() as i64,
            }));
            assert!(reml_is_ctor_Ok(opened.0));
            let reader = reml_ctor_payload_Ok(opened.0);
            let callback = OwnedValue(reml_closure_new(
                ptr::null_mut(),
                reml_closure__reml_std_io_reader_read_buffer_v2 as *const c_void,
            ));
            for expected in [&[65, 0, 255][..], &[][..]] {
                let result = OwnedValue(reml_std_io_stream_read_v2(reader, 8, callback.0));
                assert!(reml_is_ctor_Ok(result.0));
                let bytes = reml_ctor_payload_Ok(result.0);
                assert_eq!(reml_get_type_tag(bytes), crate::REML_TAG_STRING);
                assert_eq!(net_bytes_from_value(bytes).unwrap(), expected);
            }
        }
    }

    #[test]
    fn buffer_abi_native_stream_read_rejects_a_callback_that_changes_the_length() {
        unsafe extern "C" fn resize(_: Value, _: i64, argv: *const Value) -> Value {
            unsafe {
                reml_buffer_push_checked_v1(*argv.add(1), reml_box_u64(255));
                crate::ok_result(crate::reml_box_i64(0))
            }
        }

        unsafe {
            let reader = OwnedValue(crate::reml_box_i64(1));
            let callback = OwnedValue(reml_closure_new(ptr::null_mut(), resize as *const c_void));
            let result = OwnedValue(reml_std_io_stream_read_v2(reader.0, 1, callback.0));
            assert!(reml_is_ctor_Err(result.0));
        }
    }

    #[test]
    fn buffer_abi_native_lines_use_the_typed_callback_and_keep_previous_lines() {
        let mut input = tempfile::NamedTempFile::new().unwrap();
        input.write_all(b"alpha\r\n\nomega").unwrap();
        let mut path = input.path().to_str().unwrap().as_bytes().to_vec();
        unsafe {
            let opened = OwnedValue(reml_std_io_reader_open(reml_string_t {
                data: path.as_mut_ptr().cast(),
                length: path.len() as i64,
            }));
            assert!(reml_is_ctor_Ok(opened.0));
            let reader = reml_ctor_payload_Ok(opened.0);
            let callback = OwnedValue(reml_closure_new(
                ptr::null_mut(),
                reml_closure__reml_std_io_reader_read_buffer_v2 as *const c_void,
            ));
            let buffered = OwnedValue(reml_std_io_buffered_with_reader_v3(reader, 0, callback.0));
            assert!(reml_is_ctor_Ok(buffered.0));
            let buffered = reml_ctor_payload_Ok(buffered.0);
            let mut results = Vec::new();
            for _ in 0..4 {
                let result = OwnedValue(reml_std_io_read_line_v2(buffered));
                assert!(reml_is_ctor_Ok(result.0));
                results.push(result);
            }
            let lines = results
                .iter()
                .map(|result| {
                    crate::native_value_codec::net_string_from_value(reml_ctor_payload_Ok(result.0))
                })
                .collect::<Vec<_>>();
            assert_eq!(
                lines,
                [
                    Some("alpha".into()),
                    Some("".into()),
                    Some("omega".into()),
                    None
                ]
            );
        }
    }

    #[test]
    fn buffer_abi_bytes_equality_uses_content_across_native_representations() {
        unsafe {
            let text = OwnedValue(crate::native_value_codec::runtime_box_string("A\0"));
            let equal = OwnedValue(crate::bytes_array_abi::runtime_box_bytes_array(&[65, 0]));
            let unequal = OwnedValue(crate::bytes_array_abi::runtime_box_bytes_array(&[65, 255]));
            let equals = crate::native_value_codec::reml_bytes_equals_v1;
            assert!(equals(text.0, equal.0));
            assert!(equals(equal.0, text.0));
            assert!(!equals(text.0, unequal.0));
            assert!(!equals(equal.0, unequal.0));
        }
    }

    #[test]
    fn buffer_unboxed_ints_and_shared_fallback_preserve_semantics() {
        unsafe {
            let list = crate::collections_list_abi::runtime_build_ptr_list_payload(&[
                reml_box_i64_shared(1),
                reml_box_i64_shared(2),
            ]);
            let buf = OwnedValue(reml_buffer_from_list_checked_v2(list));
            dec_ref(list);

            let handle = expect_storage(buf.0, HandleKind::Buffer).unwrap();
            assert!(handle
                .with_items(false, |items| matches!(items, Items::Ints(_)))
                .unwrap());

            reml_buffer_push_i64_checked_v1(buf.0, 300);
            assert_eq!(reml_buffer_len_checked_v1(buf.0), 3);
            assert_eq!(reml_buffer_get_i64_checked_v1(buf.0, 0), 1);
            assert_eq!(reml_buffer_get_i64_checked_v1(buf.0, 2), 300);

            reml_buffer_set_i64_checked_v1(buf.0, 1, -42);
            assert_eq!(reml_buffer_get_i64_checked_v1(buf.0, 1), -42);

            // Sharing switches off the unshared fast path while keeping mutations visible.
            let shared = OwnedValue(reml_buffer_share_checked_v1(buf.0));
            reml_buffer_set_i64_checked_v1(shared.0, 0, 99);
            assert_eq!(reml_buffer_get_i64_checked_v1(buf.0, 0), 99);
            drop(shared);

            // Pushing a non-signed-i64 value promotes Items::Ints -> Items::Values seamlessly.
            let text = crate::runtime_box_string("deopt");
            reml_buffer_push_checked_v1(buf.0, text);
            assert!(handle
                .with_items(false, |items| matches!(items, Items::Values(_)))
                .unwrap());
            assert_eq!(reml_buffer_len_checked_v1(buf.0), 4);
            assert_eq!(reml_buffer_get_i64_checked_v1(buf.0, 0), 99);
        }
    }

    fn ints(count: usize) -> OwnedValue {
        OwnedValue(box_buffer(StorageHandle::new(Items::Ints(vec![0; count]))))
    }

    unsafe fn loan(owner: &OwnedValue, writable: bool) -> OwnedValue {
        OwnedValue(box_buffer(unsafe { storage(owner.0) }.unwrap().borrow(writable).unwrap()))
    }

    unsafe fn exclusive(owner: &OwnedValue) -> bool {
        unsafe { storage(owner.0).unwrap().is_exclusive(owner.0) }
    }

    /// ロックを省く経路を持つ読み取りの操作と書き込みの操作が、すべて同じ結果になることを確かめる。
    unsafe fn check_access(
        owner: &OwnedValue,
        read: Option<StorageError>,
        write: Option<StorageError>,
    ) {
        let same = |actual: Result<(), StorageError>, expected: Option<StorageError>| {
            assert_eq!(
                actual.err().map(|error| error.diagnostic().1),
                expected.map(|error| error.diagnostic().1)
            );
        };
        unsafe {
            let value = OwnedValue(crate::reml_box_i64(1000));
            let buffer = HandleKind::Buffer;
            same(storage_get(owner.0, 0, buffer).map(|value| drop(OwnedValue(value))), read);
            same(storage_set(owner.0, 0, value.0, buffer), write);
            same(buffer_swap(owner.0, 0, 1), write);
            let handle = storage(owner.0).unwrap();
            same(handle.read_items_for(owner.0, |_| ()), read);
            same(handle.write_items_for(owner.0, |_| ()), write);
        }
    }

    #[test]
    fn unlocked_access_reports_the_same_conflicts_at_every_loan_depth() {
        use StorageError::{Conflict, ReadOnly};
        unsafe {
            let owner = ints(2);
            assert!(exclusive(&owner));
            check_access(&owner, None, None);

            let writer = loan(&owner, true);
            assert!(exclusive(&writer) && !exclusive(&owner));
            check_access(&writer, None, None);
            check_access(&owner, Some(Conflict), Some(Conflict));

            // 書き込みの借用を、さらに読み取りで借りる。
            let reader = loan(&writer, false);
            assert!(!exclusive(&reader) && !exclusive(&writer));
            check_access(&reader, None, Some(ReadOnly));
            check_access(&writer, None, Some(Conflict));
            check_access(&owner, Some(Conflict), Some(Conflict));
            let second = loan(&reader, false);
            drop(reader);
            check_access(&second, None, Some(ReadOnly));
            check_access(&writer, None, Some(Conflict));
            drop(second);
            assert!(exclusive(&writer));
            check_access(&writer, None, None);

            // さらに書き込みで借りる。中間のハンドルを先に捨てても、元のハンドルは競合のまま。
            let nested = loan(&writer, true);
            check_access(&nested, None, None);
            check_access(&writer, Some(Conflict), Some(Conflict));
            drop(writer);
            assert!(exclusive(&nested));
            check_access(&nested, None, None);
            check_access(&owner, Some(Conflict), Some(Conflict));
            drop(nested);
            assert!(exclusive(&owner));
            check_access(&owner, None, None);
        }
    }

    #[test]
    fn unlocked_access_needs_the_only_reference_to_the_handle() {
        use StorageError::{Conflict, ReadOnly};
        unsafe {
            let owner = ints(2);
            let retained = OwnedValue::retain(owner.0);
            assert!(!exclusive(&owner));
            check_access(&owner, None, None);
            drop(retained);

            let writer = loan(&owner, true);
            let retained = OwnedValue::retain(writer.0);
            assert!(!exclusive(&writer));
            check_access(&writer, None, None);
            drop(retained);
            assert!(exclusive(&writer));
            drop(writer);

            // 共有したハンドルと読み取り専用の表示からも、同じ競合が見える。
            let shared = OwnedValue(reml_buffer_share_checked_v1(owner.0));
            let view = OwnedValue(reml_buffer_view_checked_v1(owner.0));
            assert!(!exclusive(&owner) && !exclusive(&shared) && !exclusive(&view));
            let reader = loan(&shared, false);
            check_access(&owner, None, Some(Conflict));
            check_access(&reader, None, Some(ReadOnly));
            drop(reader);
            let writer = loan(&shared, true);
            check_access(&owner, Some(Conflict), Some(Conflict));
            assert!(matches!(
                storage_get(view.0, 0, HandleKind::ReadView),
                Err(Conflict)
            ));
            check_access(&writer, None, None);
            drop(writer);
            check_access(&owner, None, None);
        }
    }

    /// 書き手は全要素を1ずつ増やす。読み手が違う値の混ざった列を見たら、競合を見逃している。
    #[test]
    fn unlocked_access_keeps_concurrent_borrows_apart() {
        const LENGTH: usize = 64;
        const ROUNDS: usize = 20_000;
        let owner = ints(LENGTH);
        let aliases = (0..4)
            .map(|_| OwnedValue(unsafe { reml_buffer_share_checked_v1(owner.0) }))
            .collect::<Vec<_>>();
        let start = std::sync::Barrier::new(aliases.len());
        let written = std::thread::scope(|scope| {
            let workers = aliases
                .into_iter()
                .enumerate()
                .map(|(worker, alias)| {
                    let start = &start;
                    scope.spawn(move || unsafe {
                        // クロージャが欄だけでなく所有値を捕まえるようにする。
                        let alias = alias;
                        start.wait();
                        let mut written = 0;
                        for round in 0..ROUNDS {
                            let writable = (worker + round) % 2 == 0;
                            let Ok(borrowed) = storage(alias.0).unwrap().borrow(writable) else {
                                continue;
                            };
                            let borrowed = OwnedValue(box_buffer(borrowed));
                            let handle = storage(borrowed.0).unwrap();
                            if writable {
                                for index in 0..LENGTH {
                                    handle
                                        .write_items_for(borrowed.0, |items| match items {
                                            Items::Ints(ints) => ints[index] += 1,
                                            _ => unreachable!(),
                                        })
                                        .unwrap();
                                }
                                written += 1;
                            } else {
                                let read = |index: usize| {
                                    handle
                                        .read_items_for(borrowed.0, |items| match items {
                                            Items::Ints(ints) => ints[index],
                                            _ => unreachable!(),
                                        })
                                        .unwrap()
                                };
                                let first = read(0);
                                assert!((1..LENGTH).all(|index| read(index) == first));
                            }
                        }
                        written
                    })
                })
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .sum::<i64>()
        });
        assert!(written > 0);
        for index in [0, LENGTH - 1] {
            assert_eq!(
                unsafe { reml_buffer_get_i64_checked_v1(owner.0, index as i64) },
                written
            );
        }
    }

    /// 別のスレッドで借用が終わった直後に、元のハンドルがロックなしの経路で続きを書く。
    #[test]
    fn unlocked_access_sees_writes_of_a_loan_that_ended_on_another_thread() {
        unsafe {
            let owner = ints(2);
            let writer = loan(&owner, true);
            let (send, receive) = std::sync::mpsc::channel::<OwnedValue>();
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    for nested in receive {
                        for index in 0..2 {
                            let next = reml_buffer_get_i64_checked_v1(nested.0, index) + 1;
                            reml_buffer_set_i64_checked_v1(nested.0, index, next);
                        }
                    }
                });
                for round in 0..10_000 {
                    send.send(loan(&writer, true)).unwrap();
                    // 通知を使わず、借用の数だけで終わりを知る。
                    while !exclusive(&writer) {
                        std::hint::spin_loop();
                    }
                    for index in 0..2 {
                        assert_eq!(
                            reml_buffer_get_i64_checked_v1(writer.0, index),
                            round * 2 + 1
                        );
                        reml_buffer_set_i64_checked_v1(writer.0, index, round * 2 + 2);
                    }
                }
                drop(send);
            });
        }
    }
}
