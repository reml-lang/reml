//! C ABI for the Reml runtime iteration APIs.
//!
//! Wraps raw pointers as handles and boxes and unboxes values so that
//! Reml iterators can interoperate with generators and closures.
//! Enabled only with the `iter_ffi_exports` feature.

use reml_contracts::stdlib::IteratorCollectorAudit;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::{cell::RefCell, ffi::c_void};

use super::{Iter, IterError, IterStep, IteratorStageSnapshot};
use crate::prelude::generator::Generator;
use crate::{reml_call_propagating, reml_panic_generation};

/// Tag for a boxed Reml integer.
const REML_TAG_INT: u32 = 1;
/// Tag for a boxed Reml floating-point value.
const REML_TAG_FLOAT: u32 = 2;
/// Tag for a boxed Reml boolean.
const REML_TAG_BOOL: u32 = 3;
/// Tag for a boxed Reml string.
#[allow(dead_code)]
const REML_TAG_STRING: u32 = 4;
/// Tag for a boxed Reml character.
const REML_TAG_CHAR: u32 = 10;
/// Type tag used by the C runtime's `Generator.from_fn`.
const REML_TAG_GENERATOR_FN: u32 = 14;
/// Magic value identifying Rust embedded provider iterator payloads.
const REML_RUST_ITER_HANDLE_MAGIC: u64 = 0x5245_4D4C_5249_5452;

extern "C" {
    /// Gets the next value from a Reml generator.
    fn reml_generator_pull(generator: *mut c_void, value: *mut *mut c_void) -> bool;
    /// Gets the type tag of a Reml value.
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    /// Calls a Reml closure with an argument array.
    fn reml_call(callee: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void;
    fn reml_generator_from_fn_pull(
        generator: *mut c_void,
        propagating: bool,
        out: *mut *mut c_void,
    ) -> bool;
    /// Builds a Reml tuple.
    fn reml_tuple_from(len: i64, values: *mut *mut c_void) -> *mut c_void;
    /// Boxes an `i64` as a Reml value.
    fn reml_box_i64(value: i64) -> *mut c_void;
    /// Unboxes a Reml value as an `i64`.
    fn reml_unbox_i64(ptr: *mut c_void) -> i64;
    /// Boxes a `bool` as a Reml value.
    fn reml_box_bool(value: u8) -> *mut c_void;
    /// Unboxes a Reml value as a `bool`.
    fn reml_unbox_bool(ptr: *mut c_void) -> bool;
    /// Boxes an `f64` as a Reml value.
    fn reml_box_float(value: f64) -> *mut c_void;
    /// Unboxes a Reml value as an `f64`.
    fn reml_unbox_float(ptr: *mut c_void) -> f64;
    /// Boxes a `char` as a Reml value.
    fn reml_box_char(value: u32) -> *mut c_void;
    /// Unboxes a Reml value as a `char`.
    fn reml_unbox_char(ptr: *mut c_void) -> u32;
    /// Increments the Reml reference count.
    fn inc_ref(ptr: *mut c_void);
    /// Decrements the Reml reference count.
    fn dec_ref(ptr: *mut c_void);
    /// Wraps a Rust-allocated payload in a Reml reference-counted owner.
    fn reml_foreign_owner_new(payload: *mut c_void, release_fn: *mut c_void) -> *mut c_void;
    /// Borrows a Rust-allocated payload from a Reml reference-counted owner.
    fn reml_foreign_owner_payload(owner: *mut c_void) -> *mut c_void;
}

/// Wraps a `*mut c_void` in a type that implements `Send` and `Sync`.
#[derive(Copy, Clone)]
struct RawPtr(*mut c_void);

unsafe impl Send for RawPtr {}
unsafe impl Sync for RawPtr {}

struct OwnedValue(*mut c_void);

// Retained native values can move with the exclusively advanced iterator cursor.
unsafe impl Send for OwnedValue {}

impl OwnedValue {
    fn retain(value: *mut c_void) -> Self {
        unsafe { inc_ref(value) };
        Self(value)
    }

    fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).0
    }

    fn as_raw(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

thread_local! {
    /// Ownership of the item retrieved or transformed by the current pull.
    static ITER_PULL: RefCell<Option<PulledValues>> = const { RefCell::new(None) };
}

struct PulledValues {
    propagating: bool,
    values: Vec<OwnedValue>,
}

struct PullScope(Option<PulledValues>);

impl PullScope {
    fn replace(current: Option<PulledValues>) -> Self {
        Self(ITER_PULL.with(|slot| slot.replace(current)))
    }

    fn start(propagating: bool) -> Self {
        Self::replace(Some(PulledValues {
            propagating,
            values: Vec::new(),
        }))
    }

    fn for_candidate() -> Self {
        let propagating =
            ITER_PULL.with(|slot| slot.borrow().as_ref().is_some_and(|pull| pull.propagating));
        Self::start(propagating)
    }
}

impl Drop for PullScope {
    fn drop(&mut self) {
        ITER_PULL.with(|slot| slot.replace(self.0.take()));
    }
}

fn with_suspended_pull<T>(callback: impl FnOnce(bool) -> T) -> T {
    // Treat iteration started by the callback itself as a separate pull.
    let suspended = PullScope::replace(None);
    callback(suspended.0.as_ref().is_some_and(|pull| pull.propagating))
}

fn call_pull_callback(closure: &ClosureHandle, value: RawPtr) -> Option<*mut c_void> {
    let mut args = [value.0];
    with_suspended_pull(|propagating| unsafe {
        if propagating {
            let before = reml_panic_generation();
            let result = reml_call_propagating(closure.ptr.0, 1, args.as_mut_ptr());
            (before == reml_panic_generation()).then_some(result)
        } else {
            Some(reml_call(closure.ptr.0, 1, args.as_mut_ptr()))
        }
    })
}

/// Reference-counted handle to a Reml generator pointer.
struct GeneratorHandle {
    ptr: RawPtr,
}

/// Shared owner of a Reml closure retained by a lazy adapter.
struct ClosureHandle {
    ptr: RawPtr,
}

/// Keeps generated or retained values alive for the lifetime of the resulting iterator.
struct RetainedValues {
    values: Mutex<Vec<RawPtr>>,
}

impl Drop for RetainedValues {
    fn drop(&mut self) {
        let values = self
            .values
            .get_mut()
            .expect("iter retained value lock poisoned");
        for value in values.drain(..) {
            unsafe { dec_ref(value.0) };
        }
    }
}

impl RetainedValues {
    fn keep_pulled(&self, value: *mut c_void) -> RawPtr {
        if !value.is_null() {
            ITER_PULL.with(|slot| {
                if let Some(pull) = slot.borrow_mut().as_mut() {
                    pull.values.push(OwnedValue(value));
                } else {
                    self.values
                        .lock()
                        .expect("iter retained value lock poisoned")
                        .push(RawPtr(value));
                }
            });
        }
        RawPtr(value)
    }
}

impl Drop for ClosureHandle {
    fn drop(&mut self) {
        unsafe {
            dec_ref(self.ptr.0);
        }
    }
}

fn retain_closure(closure: *mut c_void) -> Option<Arc<ClosureHandle>> {
    if closure.is_null() {
        return None;
    }
    unsafe {
        inc_ref(closure);
    }
    Some(Arc::new(ClosureHandle {
        ptr: RawPtr(closure),
    }))
}

impl Drop for GeneratorHandle {
    fn drop(&mut self) {
        unsafe {
            dec_ref(self.ptr.0);
        }
    }
}

/// Heap-allocated FFI handle for an `Iter<RawPtr>`.
#[repr(C)]
struct IterHandle {
    magic: u64,
    iter: Iter<RawPtr>,
    collector_audit: Mutex<IteratorCollectorAudit>,
}

unsafe extern "C" fn release_iter_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut IterHandle) });
        #[cfg(test)]
        ITER_HANDLE_DROP_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(test)]
static ITER_HANDLE_DROP_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn iter_into_owner(iter: Iter<RawPtr>) -> *mut c_void {
    iter_into_owner_with_audit(iter, IteratorCollectorAudit::default())
}

#[export_name = "reml_std_collections_iter_range_v1"]
pub extern "C" fn range_owner(start: i64, end: i64, step: i64) -> *mut c_void {
    use reml_analysis_model::fixed_integer_semantics::{SteppedRange, INVALID_RANGE_STEP_MESSAGE};
    let Some(mut range) = SteppedRange::new(start, end, step) else {
        raise_for_iteration_error(INVALID_RANGE_STEP_MESSAGE);
        return std::ptr::null_mut();
    };
    let retained = RetainedValues { values: Mutex::new(Vec::new()) };
    iter_into_owner(Iter::from_fn(move || {
        let value = range.next()?;
        Some(retained.keep_pulled(unsafe { reml_box_i64(value) }))
    }))
}

/// 入力を保持し、取り出した値の所有権を現在の走査に移す。
pub(crate) fn result_iter_from_pull(
    input: *mut c_void,
    pull: unsafe fn(*mut c_void) -> Option<*mut c_void>,
) -> *mut c_void {
    let input = OwnedValue::retain(input);
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let mut done = false;
    iter_into_owner(Iter::from_fn(move || {
        if done {
            return None;
        }
        let item = with_suspended_pull(|_| unsafe { pull(input.as_raw()) });
        done =
            item.is_none_or(|item| unsafe { crate::reml_is_ctor_tag(item, crate::RESULT_TAG_ERR) });
        item.map(|item| retained.keep_pulled(item))
    }))
}

fn iter_into_owner_with_audit(iter: Iter<RawPtr>, audit: IteratorCollectorAudit) -> *mut c_void {
    let payload = Box::into_raw(Box::new(IterHandle {
        magic: REML_RUST_ITER_HANDLE_MAGIC,
        iter,
        collector_audit: Mutex::new(audit),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_iter_handle as *mut c_void) }
}

unsafe fn derived_iter_into_owner(iter: Iter<RawPtr>, input: *mut c_void) -> *mut c_void {
    let audit = unsafe { iterator_collector_audit(input) }.unwrap_or_default();
    iter_into_owner_with_audit(iter, audit)
}

// Keep audit state separate from the C owner's layout and remove it on final drop.
static MATERIALIZED_COLLECTOR_AUDIT: Mutex<()> = Mutex::new(());

pub(crate) unsafe fn merge_iterator_collector_audit(owner: *mut c_void, audit: *mut c_void) {
    let Some(audit) = crate::collections_error_abi::runtime_read_iterator_collector_audit(audit)
    else {
        return;
    };
    if audit.is_empty() {
        return;
    }
    if unsafe { crate::collections_iter_owner::is_owned_materialized_iter(owner) } {
        let _lock = MATERIALIZED_COLLECTOR_AUDIT
            .lock()
            .expect("collector audit lock poisoned");
        let mut merged = materialized_collector_audit(owner).unwrap_or_default();
        merged.merge(audit);
        store_materialized_collector_audit(owner, merged);
    } else if let Some(handle) = unsafe { iter_from_owner(owner) } {
        let mut merged = handle
            .collector_audit
            .lock()
            .expect("collector audit lock poisoned");
        handle.iter.merge_collector_effect_metadata(&audit.metadata);
        merged.merge(audit);
    }
}

pub(crate) unsafe fn iterator_collector_audit(
    owner: *mut c_void,
) -> Option<IteratorCollectorAudit> {
    if unsafe { crate::collections_iter_owner::is_owned_materialized_iter(owner) } {
        let _lock = MATERIALIZED_COLLECTOR_AUDIT
            .lock()
            .expect("collector audit lock poisoned");
        return materialized_collector_audit(owner);
    }
    let handle = unsafe { iter_from_owner(owner) }?;
    let audit = handle
        .collector_audit
        .lock()
        .expect("collector audit lock poisoned");
    (!audit.is_empty()).then(|| audit.clone())
}

fn materialized_collector_audit(owner: *mut c_void) -> Option<IteratorCollectorAudit> {
    let snapshot = crate::audit_context_abi::runtime_audit_context_sidecar(owner)?;
    serde_json::from_value(snapshot).ok()
}

fn store_materialized_collector_audit(owner: *mut c_void, audit: IteratorCollectorAudit) {
    crate::audit_context_abi::runtime_register_audit_context_sidecar(
        owner,
        &serde_json::to_value(audit).expect("collector audit serialization"),
    );
}

pub(crate) unsafe fn inherit_materialized_collector_audit(
    owner: *mut c_void,
    sources: &[*mut c_void],
) {
    let mut audit = IteratorCollectorAudit::default();
    for &source in sources {
        if let Some(source) = unsafe { iterator_collector_audit(source) } {
            audit.merge(source);
        }
    }
    if !audit.is_empty() && !owner.is_null() {
        store_materialized_collector_audit(owner, audit);
    }
}

#[cfg(test)]
pub(crate) fn test_iter_effect_labels(owner: *mut c_void) -> super::EffectLabels {
    unsafe { iter_from_owner(owner) }
        .unwrap()
        .iter
        .effect_labels()
}

#[cfg(test)]
pub(crate) fn test_range_owner(start: i64, end: i64, step: i64, item: *mut c_void) -> *mut c_void {
    let pending = RetainedValues {
        values: Mutex::new(vec![RawPtr(item)]),
    };
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    iter_into_owner(Iter::range(start, end, step).map(move |_| {
        let value = pending
            .values
            .lock()
            .unwrap()
            .pop()
            .expect("試験の唯一の要素");
        retained.keep_pulled(value.0)
    }))
}

unsafe fn iter_from_owner(owner: *mut c_void) -> Option<&'static IterHandle> {
    if owner.is_null() || unsafe { crate::collections_iter_owner::is_bare_materialized_iter(owner) }
    {
        return None;
    }
    if unsafe { reml_get_type_tag(owner) } != 16 {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(owner) } as *const IterHandle;
    if payload.is_null() || unsafe { (*payload).magic } != REML_RUST_ITER_HANDLE_MAGIC {
        return None;
    }
    Some(unsafe { &*payload })
}

/// Drains a Rust embedded provider iterator into a sequence of type-erased values.
///
/// Returned pointers are borrowed. The caller must retain any pointer it stores beyond the borrow.
pub(crate) unsafe fn try_owner_values(owner: *mut c_void) -> Option<Vec<*mut c_void>> {
    let handle = unsafe { iter_from_owner(owner) }?;
    let iter = handle.iter.clone();
    let mut values = Vec::new();
    while let Some(value) = iter.next() {
        values.push(value.0);
    }
    Some(values)
}

unsafe fn iter_source(owner: *mut c_void) -> Option<Iter<RawPtr>> {
    if let Some(mut values) =
        unsafe { crate::collections_iter_owner::RetainedIterInput::new(owner) }
    {
        let iter = Iter::from_fn(move || values.next().map(RawPtr));
        if let Some(audit) = unsafe { iterator_collector_audit(owner) } {
            // Restore the effects when creating a Rust cursor from a C owner.
            iter.merge_collector_effect_metadata(&audit.metadata);
        }
        Some(iter)
    } else {
        Some(unsafe { iter_from_owner(owner) }?.iter.clone())
    }
}

/// 上流から取得した値に 0 始まりの添字を付ける遅延アダプタ。
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_enumerate_v1(owner: *mut c_void) -> *mut c_void {
    let Some(source) = (unsafe { iter_source(owner) }) else {
        return std::ptr::null_mut();
    };
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let iter = source.enumerate().map_while(move |(index, value)| {
        let Ok(index) = i64::try_from(index) else {
            raise_for_iteration_error("iterator index out of int range");
            return None;
        };
        let index = OwnedValue(unsafe { reml_box_i64(index) });
        let mut fields = [index.as_raw(), value.0];
        let tuple = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
        Some(retained.keep_pulled(tuple))
    });
    unsafe { derived_iter_into_owner(iter, owner) }
}

fn raise_for_iteration_error(message: &str) {
    extern "C" {
        fn reml_panic_raise(message: *const u8, length: i64);
    }
    unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
}

/// Creates the loop's owned cursor without pulling an element.
#[no_mangle]
pub extern "C" fn reml_iter_for_open_v1(source: *mut c_void) -> *mut c_void {
    match (!source.is_null())
        .then(|| unsafe { iter_source(source) })
        .flatten()
    {
        Some(iter) => iter_into_owner(iter),
        None => {
            raise_for_iteration_error("for の Iter 入力が無効です");
            std::ptr::null_mut()
        }
    }
}

/// Returns an owned Option, including Some when the item itself has a null representation.
#[no_mangle]
pub extern "C" fn reml_iter_for_next_v1(cursor: *mut c_void) -> *mut c_void {
    let Some(handle) = (unsafe { iter_from_owner(cursor) }) else {
        raise_for_iteration_error("for の Iter カーソルが無効です");
        return std::ptr::null_mut();
    };
    let generation = unsafe { reml_panic_generation() };
    loop {
        let _pull = PullScope::start(true);
        let step = handle.iter.next_step();
        let _values = PullScope::replace(None);
        if unsafe { reml_panic_generation() } != generation {
            return std::ptr::null_mut();
        }
        match step {
            IterStep::Ready(value) => {
                unsafe { crate::inc_ref(value.0) };
                return crate::errors_adt_abi::reml_std_errors_option_some_v1(value.0);
            }
            IterStep::Pending => continue,
            IterStep::Finished => return std::ptr::null_mut(),
            IterStep::Error(error) => {
                raise_for_iteration_error(&format!("for の Iter 取得に失敗しました ({error:?})"));
                return std::ptr::null_mut();
            }
        }
    }
}

/// Retains the input and lazily transforms only the requested items.
pub(crate) unsafe fn try_map_owner(
    owner: *mut c_void,
    closure: *mut c_void,
) -> Option<*mut c_void> {
    let closure = retain_closure(closure)?;
    let source = unsafe { iter_source(owner) }?;
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let iter = source.map_while(move |value| {
        let result = call_pull_callback(&closure, value)?;
        Some(retained.keep_pulled(result))
    });
    Some(unsafe { derived_iter_into_owner(iter, owner) })
}

/// Handles candidate ownership when the predicate fails, accepts, or rejects.
pub(crate) unsafe fn try_filter_owner(
    owner: *mut c_void,
    closure: *mut c_void,
) -> Option<*mut c_void> {
    let closure = retain_closure(closure)?;
    let source = unsafe { iter_source(owner) }?;
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let iter = source.filter_while(PullScope::for_candidate, move |value, candidate| {
        let result = OwnedValue(call_pull_callback(&closure, *value)?);
        let matched = !result.0.is_null() && unsafe { reml_unbox_bool(result.0) };
        if matched {
            // Let the next adapter borrow only accepted items.
            unsafe { inc_ref(value.0) };
        }
        drop(candidate);
        if matched {
            retained.keep_pulled(value.0);
        }
        Some(matched)
    });
    Some(unsafe { derived_iter_into_owner(iter, owner) })
}

/// Builds a lazy `flat_map` for a Rust embedded provider owner.
pub(crate) unsafe fn try_flat_map_owner(
    owner: *mut c_void,
    closure: *mut c_void,
) -> Option<*mut c_void> {
    let handle = unsafe { iter_from_owner(owner) }?;
    let closure = retain_closure(closure)?;
    let retained = Arc::new(RetainedValues {
        values: Mutex::new(Vec::new()),
    });
    let iter = handle.iter.clone().flat_map(move |value| {
        let mut args = [value.0];
        let inner_owner = unsafe { reml_call(closure.ptr.0, 1, args.as_mut_ptr()) };
        if inner_owner.is_null() {
            return Iter::from_list(Vec::new());
        }
        let inner_values =
            unsafe { crate::runtime_iter_values_from_input(inner_owner) }.unwrap_or_default();
        for inner in &inner_values {
            unsafe { inc_ref(*inner) };
        }
        retained
            .values
            .lock()
            .expect("flat_map retained value lock poisoned")
            .extend(inner_values.iter().copied().map(RawPtr));
        unsafe { dec_ref(inner_owner) };
        Iter::from_list(inner_values.into_iter().map(RawPtr).collect::<Vec<_>>())
    });
    Some(unsafe { derived_iter_into_owner(iter, owner) })
}

fn call_predicate(closure: *mut c_void, value: *mut c_void) -> bool {
    let mut args = [value];
    let result = unsafe { reml_call(closure, 1, args.as_mut_ptr()) };
    if result.is_null() {
        return false;
    }
    let matched = unsafe { reml_unbox_bool(result) };
    unsafe { dec_ref(result) };
    matched
}

/// Iterates synchronously over a Rust embedded provider owner and short-circuits `all`.
pub(crate) unsafe fn try_all_owner(owner: *mut c_void, closure: *mut c_void) -> Option<bool> {
    let handle = unsafe { iter_from_owner(owner) }?;
    if closure.is_null() {
        return Some(false);
    }
    Some(
        handle
            .iter
            .clone()
            .all(|value| call_predicate(closure, value.0)),
    )
}

/// Iterates synchronously over a Rust embedded provider owner and short-circuits `any`.
pub(crate) unsafe fn try_any_owner(owner: *mut c_void, closure: *mut c_void) -> Option<bool> {
    let handle = unsafe { iter_from_owner(owner) }?;
    if closure.is_null() {
        return Some(false);
    }
    Some(
        handle
            .iter
            .clone()
            .any(|value| call_predicate(closure, value.0)),
    )
}

/// Iterates synchronously over a Rust embedded provider owner and returns the first match as an owned value.
pub(crate) unsafe fn try_find_owner(
    owner: *mut c_void,
    closure: *mut c_void,
) -> Option<Option<*mut c_void>> {
    let handle = unsafe { iter_from_owner(owner) }?;
    if closure.is_null() {
        return Some(None);
    }
    let found = handle
        .iter
        .clone()
        .find(|value| call_predicate(closure, value.0));
    if let Some(value) = found {
        unsafe { inc_ref(value.0) };
        Some(Some(value.0))
    } else {
        Some(None)
    }
}

/// Builds a lazy `drop` for a Rust embedded provider owner.
pub(crate) unsafe fn try_drop_owner(owner: *mut c_void, count: i64) -> Option<*mut c_void> {
    let handle = unsafe { iter_from_owner(owner) }?;
    Some(unsafe { derived_iter_into_owner(handle.iter.clone().drop(count.max(0) as usize), owner) })
}

/// Builds a lazy `take` for a Rust embedded provider owner.
pub(crate) unsafe fn try_take_owner(owner: *mut c_void, count: i64) -> Option<*mut c_void> {
    let handle = unsafe { iter_from_owner(owner) }?;
    Some(unsafe { derived_iter_into_owner(handle.iter.clone().take(count.max(0) as usize), owner) })
}

/// Builds a lazy `zip` when both owners come from the Rust embedded provider.
pub(crate) unsafe fn try_zip_owners(left: *mut c_void, right: *mut c_void) -> Option<*mut c_void> {
    let left_handle = unsafe { iter_from_owner(left) }?;
    let right_handle = unsafe { iter_from_owner(right) }?;
    let mut audit = unsafe { iterator_collector_audit(left) }.unwrap_or_default();
    if let Some(right) = unsafe { iterator_collector_audit(right) } {
        audit.merge(right);
    }
    let retained = Arc::new(RetainedValues {
        values: Mutex::new(Vec::new()),
    });
    let iter = left_handle
        .iter
        .clone()
        .zip(right_handle.iter.clone())
        .map(move |(lhs, rhs)| {
            let mut fields = [lhs.0, rhs.0];
            let tuple = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
            if !tuple.is_null() {
                retained
                    .values
                    .lock()
                    .expect("zip retained value lock poisoned")
                    .push(RawPtr(tuple));
            }
            RawPtr(tuple)
        });
    Some(iter_into_owner_with_audit(iter, audit))
}

/// Retrieves one value from a C runtime `Generator.from_fn` handle.
fn generator_from_fn_next(ptr: *mut c_void, retained: &RetainedValues) -> Option<RawPtr> {
    let mut value = std::ptr::null_mut();
    let present = with_suspended_pull(|propagating| unsafe {
        reml_generator_from_fn_pull(ptr, propagating, &mut value)
    });
    present.then(|| retained.keep_pulled(value))
}

/// Boxes a `u64` accumulator as a Reml value according to its tag.
fn box_acc(value: u64, acc_tag: u32) -> *mut c_void {
    unsafe {
        match acc_tag {
            REML_TAG_BOOL => reml_box_bool((value != 0) as u8),
            REML_TAG_INT => reml_box_i64(value as i64),
            REML_TAG_FLOAT => reml_box_float(f64::from_bits(value)),
            REML_TAG_CHAR => reml_box_char(value as u32),
            _ => value as *mut c_void,
        }
    }
}

/// Unboxes a Reml value into a `u64` accumulator according to its tag.
fn unbox_acc(value: *mut c_void, acc_tag: u32) -> u64 {
    unsafe {
        match acc_tag {
            REML_TAG_BOOL => reml_unbox_bool(value) as u64,
            REML_TAG_INT => reml_unbox_i64(value) as u64,
            REML_TAG_FLOAT => reml_unbox_float(value).to_bits(),
            REML_TAG_CHAR => reml_unbox_char(value) as u64,
            _ => value as u64,
        }
    }
}

/// Builds an `Iter` from a Reml generator pointer.
///
/// Pulls values one at a time from the Reml generator and exposes them as an `Iter<RawPtr>`.
/// A successful pull can carry a null value, such as Unit.
///
/// # Examples
///
/// ```ignore
/// # use std::ptr;
/// # use reml_runtime::prelude::iter::ffi::reml_std_collections_iter_from_generator;
/// let iter = reml_std_collections_iter_from_generator(ptr::null_mut());
/// assert!(iter.is_null());
/// ```
///
/// # Notes
///
/// - `generator` must be a valid pointer managed by the Reml runtime.
/// - Returns an owned Reml reference-counted pointer. `take` and `fold` borrow it.
/// - Increments the generator reference count here and decrements it when the handle is dropped.
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_from_generator(generator: *mut c_void) -> *mut c_void {
    if generator.is_null() {
        return std::ptr::null_mut();
    }
    let is_generator_from_fn = unsafe { reml_get_type_tag(generator) == REML_TAG_GENERATOR_FN };
    unsafe {
        inc_ref(generator);
    }
    let handle = Arc::new(GeneratorHandle {
        ptr: RawPtr(generator),
    });
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let gen = if is_generator_from_fn {
        Generator::from_fn(move || generator_from_fn_next(handle.ptr.0, &retained))
    } else {
        Generator::from_fn(move || {
            let mut value = std::ptr::null_mut();
            let present =
                with_suspended_pull(|_| unsafe { reml_generator_pull(handle.ptr.0, &mut value) });
            present.then(|| retained.keep_pulled(value))
        })
    };
    let iter = Iter::from_generator(gen);
    iter_into_owner(iter)
}

/// Retains the initial state and callback, and starts running the callback on the first pull.
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_unfold(
    state: *mut c_void,
    callback: *mut c_void,
) -> *mut c_void {
    let Some(callback) = retain_closure(callback) else {
        return std::ptr::null_mut();
    };
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let iter = Iter::unfold(OwnedValue::retain(state), move |state| {
        let option = OwnedValue(call_pull_callback(&callback, RawPtr(state.0))?);
        let (item, next) = unsafe { unfold_payload(option.0) }?;
        Some((OwnedValue::retain(item), OwnedValue::retain(next)))
    })
    .map(move |item| retained.keep_pulled(item.into_raw()));
    iter_into_owner(iter)
}

/// Retains the initial state and callback for an iterator that can yield an error.
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_try_unfold(
    state: *mut c_void,
    callback: *mut c_void,
) -> *mut c_void {
    let Some(callback) = retain_closure(callback) else {
        return std::ptr::null_mut();
    };
    let retained = RetainedValues {
        values: Mutex::new(Vec::new()),
    };
    let iter = Iter::try_unfold(OwnedValue::retain(state), move |state| {
        let Some(result) = call_pull_callback(&callback, RawPtr(state.0)) else {
            return Ok(None);
        };
        let result = OwnedValue(result);
        if unsafe { crate::reml_is_ctor_tag(result.0, crate::RESULT_TAG_ERR) } {
            return Err(result);
        }
        let next = if unsafe { crate::reml_is_ctor_tag(result.0, crate::RESULT_TAG_OK) } {
            unsafe { unfold_payload(crate::reml_adt_payload(result.0)) }
        } else {
            None
        };
        Ok(next.map(|(item, state)| (OwnedValue::retain(item), OwnedValue::retain(state))))
    })
    .map(move |item| {
        let result = match item {
            Ok(value) => unsafe { crate::reml_result_ok_payload(value.into_raw()) },
            Err(error) => error.into_raw(),
        };
        retained.keep_pulled(result)
    });
    iter_into_owner(iter)
}

unsafe fn unfold_payload(option: *mut c_void) -> Option<(*mut c_void, *mut c_void)> {
    extern "C" {
        fn reml_option_payload(option: *mut c_void) -> *mut c_void;
    }
    let tuple = unsafe { reml_option_payload(option) };
    if tuple.is_null() || unsafe { reml_get_type_tag(tuple) } != crate::REML_TAG_TUPLE {
        return None;
    }
    let tuple = unsafe { &*tuple.cast::<crate::native_value_access::RemlTuple>() };
    if tuple.len != 2 || tuple.items.is_null() {
        return None;
    }
    Some(unsafe { (*tuple.items, *tuple.items.add(1)) })
}

/// Takes the first `count` items from an `Iter`.
///
/// Borrows the shared handle at `iter_ptr` and returns a new iterator handle.
/// Returns an empty iterator when `count` is zero or negative.
///
/// # Examples
///
/// ```ignore
/// # use std::ptr;
/// # use reml_runtime::prelude::iter::ffi::reml_std_collections_iter_generator_take;
/// let new_iter = reml_std_collections_iter_generator_take(ptr::null_mut(), 10);
/// assert!(new_iter.is_null());
/// ```
///
/// # Notes
///
/// - `iter_ptr` must point to a valid `IterHandle`.
/// - Borrows `iter_ptr` to build a new `take` adapter over the shared cursor.
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_generator_take(
    iter_ptr: *mut c_void,
    count: i64,
) -> *mut c_void {
    if iter_ptr.is_null() {
        return std::ptr::null_mut();
    }
    let take_count = if count <= 0 { 0 } else { count as usize };
    let Some(handle) = (unsafe { iter_from_owner(iter_ptr) }) else {
        return std::ptr::null_mut();
    };
    unsafe { derived_iter_into_owner(handle.iter.clone().take(take_count), iter_ptr) }
}

/// Borrows items one at a time for the terminal operation and releases the current item's owner on early exit.
///
/// Returns `None` for unrecognized inputs or `Break(NULL)` if iteration panics.
pub(crate) unsafe fn visit_iter(
    iter_ptr: *mut c_void,
    propagating: bool,
    visit: Option<impl FnMut(*mut c_void) -> ControlFlow<*mut c_void>>,
) -> Option<ControlFlow<*mut c_void>> {
    // The existing value-only ABI continues to use Option for terminal results.
    unsafe {
        visit_iter_steps(iter_ptr, propagating, visit, "", |iter| {
            iter.next().map_or(IterStep::Finished, IterStep::Ready)
        })
    }
    .unwrap_or(Some(ControlFlow::Continue(())))
}

pub(crate) struct IterVisitError {
    pub(crate) error: IterError,
    pub(crate) stage: IteratorStageSnapshot,
}

/// Distinguishes pending, end of input, and failure when collection can report stream errors.
pub(crate) unsafe fn visit_iter_with_errors(
    iter_ptr: *mut c_void,
    propagating: bool,
    source: &str,
    visit: impl FnMut(*mut c_void) -> ControlFlow<*mut c_void>,
) -> Result<Option<ControlFlow<*mut c_void>>, Box<IterVisitError>> {
    unsafe { visit_iter_steps(iter_ptr, propagating, Some(visit), source, Iter::next_step) }
}

unsafe fn visit_iter_steps(
    iter_ptr: *mut c_void,
    propagating: bool,
    visit: Option<impl FnMut(*mut c_void) -> ControlFlow<*mut c_void>>,
    source: &str,
    step: impl Fn(&Iter<RawPtr>) -> IterStep<RawPtr>,
) -> Result<Option<ControlFlow<*mut c_void>>, Box<IterVisitError>> {
    let Some(iter) = (unsafe { iter_source(iter_ptr) }) else {
        return Ok(None);
    };
    let Some(mut visit) = visit else {
        return Ok(Some(ControlFlow::Continue(())));
    };
    let before = propagating.then(|| unsafe { reml_panic_generation() });
    loop {
        let _pull = PullScope::start(propagating);
        let item = step(&iter);
        let _values = PullScope::replace(None);
        if before.is_some_and(|old| unsafe { reml_panic_generation() } != old) {
            return Ok(Some(ControlFlow::Break(std::ptr::null_mut())));
        }
        let value = match item {
            IterStep::Ready(value) => value,
            IterStep::Pending => continue,
            IterStep::Finished => return Ok(Some(ControlFlow::Continue(()))),
            IterStep::Error(error) => {
                return Err(Box::new(IterVisitError {
                    error,
                    stage: iter.stage_snapshot(source),
                }))
            }
        };
        if let ControlFlow::Break(result) = visit(value.0) {
            return Ok(Some(ControlFlow::Break(result)));
        }
    }
}

/// Borrows the arguments and returns only a successful accumulator as an owned reference.
#[no_mangle]
pub extern "C" fn reml_iter_fold_propagating(
    iter_ptr: *mut c_void,
    init: *mut c_void,
    closure: *mut c_void,
) -> *mut c_void {
    unsafe { inc_ref(init) };
    let mut acc = OwnedValue(init);
    let before = unsafe { reml_panic_generation() };
    if !closure.is_null() {
        let outcome = unsafe {
            visit_iter(
                iter_ptr,
                true,
                Some(|element| {
                    let mut args = [acc.0, element];
                    let value = reml_call_propagating(closure, 2, args.as_mut_ptr());
                    if reml_panic_generation() != before {
                        return ControlFlow::Break(std::ptr::null_mut());
                    }
                    acc = OwnedValue(value);
                    ControlFlow::Continue(())
                }),
            )
        };
        if let Some(ControlFlow::Break(result)) = outcome {
            return result;
        }
    }
    std::mem::replace(&mut acc.0, std::ptr::null_mut())
}

/// Folds an `Iter` with a Reml closure.
///
/// Boxes the accumulator according to `acc_tag` and calls `closure` with `(acc, value)`.
/// Keeps the previous accumulator if `closure` returns null.
///
/// # Examples
///
/// ```ignore
/// # use std::ptr;
/// # use reml_runtime::prelude::iter::ffi::reml_std_collections_iter_fold;
/// let result = reml_std_collections_iter_fold(ptr::null_mut(), 0, 1, ptr::null_mut());
/// assert_eq!(result, 0);
/// ```
///
/// # Notes
///
/// - `iter_ptr` and `closure` must be valid pointers managed by the Reml runtime.
/// - Borrows `iter_ptr`, which can be reused after the call while its owner is alive.
/// - `acc_tag` must be one of the `REML_TAG_*` values.
#[no_mangle]
pub extern "C" fn reml_std_collections_iter_fold(
    iter_ptr: *mut c_void,
    init: u64,
    acc_tag: u32,
    closure: *mut c_void,
) -> u64 {
    if iter_ptr.is_null() || closure.is_null() {
        return init;
    }
    let fold_value = |acc: u64, value: *mut c_void| {
        let boxed_acc = box_acc(acc, acc_tag);
        let mut args = [boxed_acc, value];
        let out = unsafe { reml_call(closure, 2, args.as_mut_ptr()) };
        if matches!(
            acc_tag,
            REML_TAG_BOOL | REML_TAG_INT | REML_TAG_FLOAT | REML_TAG_CHAR
        ) {
            unsafe { dec_ref(boxed_acc) };
        }
        if out.is_null() {
            acc
        } else {
            let next = unbox_acc(out, acc_tag);
            if matches!(
                acc_tag,
                REML_TAG_BOOL | REML_TAG_INT | REML_TAG_FLOAT | REML_TAG_CHAR
            ) {
                unsafe { dec_ref(out) };
            }
            next
        }
    };
    if let Some(handle) = unsafe { iter_from_owner(iter_ptr) } {
        return handle
            .iter
            .clone()
            .fold(init, |acc, value| fold_value(acc, value.0));
    }
    let Some(values) = (unsafe { crate::runtime_iter_values_from_input(iter_ptr) }) else {
        return init;
    };
    values.into_iter().fold(init, fold_value)
}

#[cfg(test)]
mod tests {
    use super::{
        dec_ref, inc_ref, iter_from_owner, iter_into_owner, reml_foreign_owner_payload,
        reml_get_type_tag, try_drop_owner, try_flat_map_owner, try_map_owner, try_owner_values,
        try_take_owner, try_zip_owners, Iter, RawPtr, ITER_HANDLE_DROP_COUNT,
        REML_RUST_ITER_HANDLE_MAGIC,
    };
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static FLAT_MAP_CALL_COUNT: AtomicUsize = AtomicUsize::new(0);
    static MAP_CALL_COUNT: AtomicUsize = AtomicUsize::new(0);
    static TRY_UNFOLD_CALL_COUNT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn for_cursor_distinguishes_driver_failure_from_exhaustion() {
        extern "C" {
            fn reml_panic_take_task_failure(include_cancellation: bool) -> *mut c_void;
            fn reml_panic_dispose_task_failure(failure: *mut c_void);
        }
        unsafe {
            let source = super::test_range_owner(i64::MAX - 1, i64::MAX, 2, crate::reml_box_i64(7));
            let cursor = super::reml_iter_for_open_v1(source);
            dec_ref(source);
            let item = super::reml_iter_for_next_v1(cursor);
            assert_eq!(crate::reml_unbox_i64(item), 7);
            dec_ref(item);
            let generation = super::reml_panic_generation();
            let step = super::reml_iter_for_next_v1(cursor);
            let failed = super::reml_panic_generation() != generation;
            let failure = reml_panic_take_task_failure(true);
            if !failure.is_null() {
                reml_panic_dispose_task_failure(failure);
            }
            dec_ref(cursor);
            assert!(step.is_null() && failed);

            let source = crate::collections_iter_abi::reml_std_collections_iter_empty();
            let cursor = super::reml_iter_for_open_v1(source);
            dec_ref(source);
            let generation = super::reml_panic_generation();
            assert!(super::reml_iter_for_next_v1(cursor).is_null());
            assert_eq!(super::reml_panic_generation(), generation);
            dec_ref(cursor);
        }
    }

    #[test]
    fn statistics_pulls_each_element_once_and_stops_at_the_first_non_finite_sample() {
        use std::sync::Arc;
        for (samples, compute, pulls, success) in [
            (
                [1.0, f64::NAN, 3.0],
                crate::std_u002Emath_u002Emean as extern "C" fn(*mut c_void) -> *mut c_void,
                2,
                false,
            ),
            ([1.0, 2.0, 3.0], crate::std_u002Emath_u002Evariance, 3, true),
        ] {
            let values = crate::runtime_box_iter_values_owned(
                samples
                    .into_iter()
                    .map(|value| unsafe { crate::reml_box_float(value) })
                    .collect(),
            );
            let mut cursor =
                unsafe { crate::collections_iter_owner::RetainedIterInput::new(values) }
                    .expect("materialized iterator");
            unsafe { dec_ref(values) };
            let visits = Arc::new(AtomicUsize::new(0));
            let observed = Arc::clone(&visits);
            let iter = iter_into_owner(Iter::from_fn(move || {
                let value = cursor.next()?;
                observed.fetch_add(1, Ordering::SeqCst);
                Some(RawPtr(value))
            }));
            let outcome = compute(iter);
            let expected = if success {
                crate::RESULT_TAG_OK
            } else {
                crate::RESULT_TAG_ERR
            };
            assert!(unsafe { crate::reml_is_ctor_tag(outcome, expected) });
            assert_eq!(visits.load(Ordering::SeqCst), pulls);
            if !success {
                let error = unsafe { crate::reml_adt_payload(outcome) };
                let kind = crate::p50_record_field(error, 0, 2).expect("StatisticsError.kind");
                assert!(unsafe { crate::reml_is_ctor_tag(kind, 3) });
            }
            unsafe {
                dec_ref(outcome);
                dec_ref(iter);
            }
        }
    }

    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn flat_map_callback(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        FLAT_MAP_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
        let value = unsafe { super::reml_unbox_i64(*argv) };
        crate::runtime_box_iter_values_owned(vec![unsafe { super::reml_box_i64(value) }, unsafe {
            super::reml_box_i64(value + 10)
        }])
    }

    unsafe extern "C" fn map_callback(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        MAP_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
        let value = unsafe { super::reml_unbox_i64(*argv) };
        unsafe { super::reml_box_i64(value + 10) }
    }

    unsafe extern "C" fn stop_with_err(
        _env: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        unsafe { crate::reml_adt_new(crate::RESULT_TAG_ERR, std::ptr::null_mut()) }
    }

    unsafe extern "C" fn unfold_step(
        _env: *mut c_void,
        argc: i64,
        args: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        TRY_UNFOLD_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
        let state = unsafe { super::reml_unbox_i64(*args) };
        match state {
            0 => unsafe {
                let mut fields = [super::reml_box_i64(7), super::reml_box_i64(1)];
                let tuple = super::reml_tuple_from(2, fields.as_mut_ptr());
                for field in fields {
                    dec_ref(field);
                }
                crate::reml_result_ok_payload(tuple)
            },
            1 => unsafe { crate::reml_result_err_payload(super::reml_box_i64(83)) },
            _ => unsafe { crate::reml_result_ok_payload(std::ptr::null_mut()) },
        }
    }

    #[test]
    fn try_unfold_abi_keeps_the_original_error_and_fuses_both_endings() {
        for (initial, expected, calls) in [
            (
                0,
                vec![(crate::RESULT_TAG_OK, 7), (crate::RESULT_TAG_ERR, 83)],
                2,
            ),
            (1, vec![(crate::RESULT_TAG_ERR, 83)], 1),
            (2, vec![], 1),
        ] {
            TRY_UNFOLD_CALL_COUNT.store(0, Ordering::SeqCst);
            unsafe {
                let state = super::reml_box_i64(initial);
                let callback = reml_closure_new(std::ptr::null_mut(), unfold_step as *mut c_void);
                let owner = super::reml_std_collections_iter_try_unfold(state, callback);
                dec_ref(state);
                dec_ref(callback);
                assert_eq!(TRY_UNFOLD_CALL_COUNT.load(Ordering::SeqCst), 0);
                let mut output = Vec::new();
                for _ in 0..3 {
                    let result = super::visit_iter(
                        owner,
                        true,
                        Some(|value: *mut c_void| {
                            let adt = &*value.cast::<crate::native_value_access::RemlAdt>();
                            output.push((adt.tag, super::reml_unbox_i64(adt.payload)));
                            std::ops::ControlFlow::Continue(())
                        }),
                    );
                    assert_eq!(result, Some(std::ops::ControlFlow::Continue(())));
                }
                dec_ref(owner);
                assert_eq!(output, expected);
                assert_eq!(TRY_UNFOLD_CALL_COUNT.load(Ordering::SeqCst), calls);
            }
        }
    }

    #[test]
    fn both_try_fold_paths_stop_pulling_on_the_first_error() {
        for entry in [
            crate::Iter_u002Etry_fold,
            crate::collections_iter_abi::reml_iter_try_fold_propagating,
        ] {
            let pulls = std::sync::Arc::new(AtomicUsize::new(0));
            let source_pulls = pulls.clone();
            let source = iter_into_owner(Iter::from_fn(move || {
                let index = source_pulls.fetch_add(1, Ordering::SeqCst);
                (index < 3).then_some(RawPtr(std::ptr::null_mut()))
            }));
            unsafe {
                let closure = reml_closure_new(std::ptr::null_mut(), stop_with_err as *mut c_void);
                let initial = super::reml_box_i64(0);
                let outcome = entry(source, initial, closure);
                assert!(crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_ERR));
                assert_eq!(pulls.load(Ordering::SeqCst), 1);
                dec_ref(outcome);
                dec_ref(initial);
                dec_ref(closure);
                dec_ref(source);
            }
        }
    }

    struct FilterSample {
        index: usize,
        released: std::sync::Arc<AtomicUsize>,
    }

    unsafe extern "C" fn release_filter_sample(payload: *mut c_void) {
        let sample = unsafe { Box::from_raw(payload.cast::<FilterSample>()) };
        sample.released.fetch_add(1, Ordering::SeqCst);
    }

    unsafe extern "C" fn accept_last_candidate(
        _env: *mut c_void,
        _argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        unsafe {
            let sample = &*reml_foreign_owner_payload(*argv).cast::<FilterSample>();
            super::reml_box_bool(u8::from(sample.index == 255))
        }
    }

    #[test]
    fn filter_releases_rejected_generated_values_before_requesting_another() {
        for propagating in [false, true] {
            let released = std::sync::Arc::new(AtomicUsize::new(0));
            let released_by_source = released.clone();
            let retained = super::RetainedValues {
                values: std::sync::Mutex::new(Vec::new()),
            };
            let mut index = 0;
            let source = iter_into_owner(Iter::from_fn(move || {
                assert_eq!(released_by_source.load(Ordering::SeqCst), index);
                let sample = Box::new(FilterSample {
                    index,
                    released: released_by_source.clone(),
                });
                index += 1;
                let owner = unsafe {
                    super::reml_foreign_owner_new(
                        Box::into_raw(sample).cast(),
                        release_filter_sample as *mut c_void,
                    )
                };
                Some(retained.keep_pulled(owner))
            }));
            let predicate = unsafe {
                reml_closure_new(std::ptr::null_mut(), accept_last_candidate as *mut c_void)
            };
            let selected = unsafe { super::try_filter_owner(source, predicate) }.unwrap();
            unsafe {
                dec_ref(source);
                dec_ref(predicate);
            }

            let scope = propagating.then(|| super::PullScope::start(true));
            let value = unsafe { iter_from_owner(selected) }
                .unwrap()
                .iter
                .next()
                .unwrap();
            assert_eq!(released.load(Ordering::SeqCst), 255);
            assert_eq!(
                unsafe { (*reml_foreign_owner_payload(value.0).cast::<FilterSample>()).index },
                255
            );
            drop(scope);
            unsafe { dec_ref(selected) };
            assert_eq!(released.load(Ordering::SeqCst), 256);
        }
    }

    #[test]
    fn rust_iterator_payload_is_destroyed_once_on_final_owner_release() {
        let before = ITER_HANDLE_DROP_COUNT.load(Ordering::SeqCst);
        let owner = iter_into_owner(Iter::empty());
        assert!(!owner.is_null());
        assert_eq!(unsafe { reml_get_type_tag(owner) }, 16);
        let payload = unsafe { reml_foreign_owner_payload(owner) };
        assert!(!payload.is_null());
        assert_eq!(
            unsafe { *(payload as *const u64) },
            REML_RUST_ITER_HANDLE_MAGIC
        );

        unsafe { inc_ref(owner) };
        unsafe { dec_ref(owner) };
        assert_eq!(ITER_HANDLE_DROP_COUNT.load(Ordering::SeqCst), before);
        unsafe { dec_ref(owner) };
        assert_eq!(ITER_HANDLE_DROP_COUNT.load(Ordering::SeqCst), before + 1);
    }

    #[test]
    fn lazy_drop_take_and_zip_share_the_rust_iterator_carrier() {
        let source = iter_into_owner(Iter::from_list(vec![RawPtr(std::ptr::null_mut()); 3]));
        let dropped = unsafe { try_drop_owner(source, 1) }.expect("drop owner");
        unsafe { dec_ref(source) };
        let taken = unsafe { try_take_owner(dropped, 1) }.expect("take owner");
        unsafe { dec_ref(dropped) };
        let taken_handle = unsafe { iter_from_owner(taken) }.expect("taken payload");
        assert!(taken_handle.iter.next().is_some());
        assert!(taken_handle.iter.next().is_none());
        unsafe { dec_ref(taken) };

        let left = iter_into_owner(Iter::from_list(vec![RawPtr(std::ptr::null_mut())]));
        let right = iter_into_owner(Iter::from_list(vec![RawPtr(std::ptr::null_mut())]));
        let zipped = unsafe { try_zip_owners(left, right) }.expect("zip owner");
        unsafe {
            dec_ref(left);
            dec_ref(right);
        }
        let zipped_handle = unsafe { iter_from_owner(zipped) }.expect("zipped payload");
        let tuple = zipped_handle.iter.next().expect("zipped tuple").0;
        assert_eq!(unsafe { reml_get_type_tag(tuple) }, 5);
        unsafe { dec_ref(zipped) };
    }

    #[test]
    fn lazy_map_retains_generated_values_until_result_release() {
        let inputs = [unsafe { super::reml_box_i64(1) }, unsafe {
            super::reml_box_i64(2)
        }];
        let source = iter_into_owner(Iter::from_list(
            inputs.into_iter().map(RawPtr).collect::<Vec<_>>(),
        ));
        let closure =
            unsafe { reml_closure_new(std::ptr::null_mut(), map_callback as *mut c_void) };
        MAP_CALL_COUNT.store(0, Ordering::SeqCst);
        let mapped = unsafe { try_map_owner(source, closure) }.expect("map owner");
        unsafe {
            dec_ref(source);
            dec_ref(closure);
        }
        let values = unsafe { try_owner_values(mapped) }.expect("mapped values");
        assert_eq!(MAP_CALL_COUNT.load(Ordering::SeqCst), 2);
        assert_eq!(
            values
                .into_iter()
                .map(|value| unsafe { super::reml_unbox_i64(value) })
                .collect::<Vec<_>>(),
            vec![11, 12]
        );
        unsafe {
            dec_ref(mapped);
            for input in inputs {
                dec_ref(input);
            }
        }
    }

    #[test]
    fn materialized_iterator_map_retains_input_and_transforms_only_taken_items() {
        let source =
            crate::runtime_box_iter_values_owned(vec![unsafe { super::reml_box_i64(1) }, unsafe {
                super::reml_box_i64(2)
            }]);
        let closure =
            unsafe { reml_closure_new(std::ptr::null_mut(), map_callback as *mut c_void) };
        MAP_CALL_COUNT.store(0, Ordering::SeqCst);
        let mapped = unsafe { try_map_owner(source, closure) }.expect("mapped owner");
        unsafe {
            dec_ref(source);
            dec_ref(closure);
        }
        assert_eq!(MAP_CALL_COUNT.load(Ordering::SeqCst), 0);
        let taken = unsafe { try_take_owner(mapped, 1) }.expect("take owner");
        unsafe { dec_ref(mapped) };
        let values = unsafe { try_owner_values(taken) }.expect("taken values");
        assert_eq!(MAP_CALL_COUNT.load(Ordering::SeqCst), 1);
        assert_eq!(values.len(), 1);
        assert_eq!(unsafe { super::reml_unbox_i64(values[0]) }, 11);
        unsafe { dec_ref(taken) };
    }

    #[test]
    fn rust_iterator_terminal_bridge_drains_the_shared_cursor() {
        let owner = iter_into_owner(Iter::from_list(vec![RawPtr(std::ptr::null_mut()); 2]));
        let values = unsafe { try_owner_values(owner) }.expect("Rust iter owner values");
        assert_eq!(values, vec![std::ptr::null_mut(); 2]);
        assert_eq!(
            unsafe { try_owner_values(owner) }.expect("consumed Rust iter owner"),
            Vec::<*mut std::ffi::c_void>::new()
        );
        unsafe { dec_ref(owner) };
    }

    #[test]
    fn lazy_flat_map_retains_closure_and_inner_values_until_result_release() {
        let inputs = [unsafe { super::reml_box_i64(1) }, unsafe {
            super::reml_box_i64(2)
        }];
        let source = iter_into_owner(Iter::from_list(
            inputs.into_iter().map(RawPtr).collect::<Vec<_>>(),
        ));
        let closure =
            unsafe { reml_closure_new(std::ptr::null_mut(), flat_map_callback as *mut c_void) };

        FLAT_MAP_CALL_COUNT.store(0, Ordering::SeqCst);
        let flattened = unsafe { try_flat_map_owner(source, closure) }.expect("flat_map owner");
        unsafe {
            dec_ref(source);
            dec_ref(closure);
        }
        let values = unsafe { try_owner_values(flattened) }.expect("flattened values");
        assert_eq!(FLAT_MAP_CALL_COUNT.load(Ordering::SeqCst), 2);
        assert_eq!(
            values
                .into_iter()
                .map(|value| unsafe { super::reml_unbox_i64(value) })
                .collect::<Vec<_>>(),
            vec![1, 11, 2, 12]
        );

        unsafe {
            dec_ref(flattened);
            for input in inputs {
                dec_ref(input);
            }
        }
    }
}
