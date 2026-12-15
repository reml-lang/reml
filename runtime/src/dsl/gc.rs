//! Minimal implementation of `std.dsl.gc`.
//!
//! Provides a GC scaffold and basic root management to exercise audit events
//! and error normalization.

use std::collections::{HashMap, HashSet};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

use serde_json::{Map as JsonMap, Value};

use crate::dsl::{
    emit_audit, AuditPayload, AUDIT_DSL_GC_ALLOC, AUDIT_DSL_GC_RELEASE, AUDIT_DSL_GC_ROOT,
};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};

/// GC strategy.
///
/// Currently used as a strategy identifier in audit events.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::GcStrategy;
/// let strategy = GcStrategy::Arena;
/// assert_eq!(strategy, GcStrategy::Arena);
/// ```
///
/// # Notes
///
/// - The caller owns the value.
/// - The value lives in its owning scope.
/// - Shared reads are thread-safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GcStrategy {
    /// Arena allocation strategy.
    Arena,
    /// Reference counting strategy.
    RefCount,
    /// Mark-and-sweep strategy.
    MarkAndSweep,
}

/// GC heap.
///
/// Tracks handle allocation and roots without managing object memory.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::{Gc, GcStrategy};
/// let heap = Gc::heap(GcStrategy::Arena);
/// assert!(heap.heap_id() > 0);
/// ```
///
/// # Notes
///
/// - The caller owns the `GcHeap` handle.
/// - The heap lives while a reference to it is retained.
/// - A `Mutex` synchronizes internal state for access through shared references.
/// - Cloned `GcHeap` handles share the same internal state.
#[derive(Debug, Clone)]
pub struct GcHeap {
    /// GC strategy included in audit events.
    pub strategy: GcStrategy,
    /// Unique heap ID.
    heap_id: u64,
    /// Counter that assigns the next handle ID.
    next_id: Arc<AtomicU64>,
    /// Heap entries and root state.
    state: Arc<Mutex<GcState>>,
}

impl GcHeap {
    /// Returns the heap ID.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::Arena);
    /// let id = heap.heap_id();
    /// assert!(id > 0);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the result.
    /// - The result is copied by value.
    /// - The result can safely be shared between threads.
    pub fn heap_id(&self) -> u64 {
        self.heap_id
    }
}

/// GC reference.
///
/// Identifies a heap entry without storing its data.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::{Gc, GcStrategy};
/// let heap = Gc::heap(GcStrategy::Arena);
/// Gc::with_scope(heap, |scope| {
///     let handle = Gc::alloc(&scope, 10u64).expect("alloc");
///     let _ = handle;
/// });
/// ```
///
/// # Notes
///
/// - The handle leaves ownership of the referenced entry with the heap.
/// - A `GcRef<T>` is usable while the heap entry is alive.
/// - Reads through shared references are thread-safe.
/// - `T` distinguishes types at compile time. The handle holds no data of that type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GcRef<T> {
    /// ID of the associated heap.
    pub heap_id: u64,
    /// ID of the entry within the heap.
    pub handle: u64,
    /// Marker for the referenced type.
    _marker: std::marker::PhantomData<T>,
}

impl<T> GcRef<T> {
    /// Builds a `GcRef` from its heap and handle IDs.
    fn new(heap_id: u64, handle: u64) -> Self {
        Self {
            heap_id,
            handle,
            _marker: std::marker::PhantomData,
        }
    }
}

/// Root scope.
///
/// RAII container that unregisters roots when the scope ends.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::{Gc, GcStrategy};
/// let heap = Gc::heap(GcStrategy::Arena);
/// Gc::with_scope(heap, |scope| {
///     let _scope = scope;
/// });
/// ```
///
/// # Notes
///
/// - The scope boundary takes ownership of the `RootScope`.
/// - Root registrations live as long as the `RootScope`.
/// - Use each instance from a single thread.
/// - Roots are unregistered on drop.
#[derive(Debug)]
pub struct RootScope {
    /// Associated GC heap.
    pub heap: GcHeap,
    /// Roots registered in this scope.
    pub roots: Vec<u64>,
}

/// GC error.
///
/// Represents internal GC failures with an error kind and message.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::{GcError, GcErrorKind};
/// let err = GcError::new(GcErrorKind::AllocationFailed, "lock failed");
/// assert_eq!(err.kind, GcErrorKind::AllocationFailed);
/// ```
///
/// # Notes
///
/// - The caller owns the error value.
/// - The error is independent of referenced values.
/// - Access through shared references is thread-safe.
#[derive(Debug, Clone)]
pub struct GcError {
    /// Error kind.
    pub kind: GcErrorKind,
    /// User-facing explanation.
    pub message: String,
}

impl GcError {
    /// Creates a GC error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{GcError, GcErrorKind};
    /// let err = GcError::new(GcErrorKind::CollectFailed, "state lock failed");
    /// assert_eq!(err.message, "state lock failed");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the error.
    /// - Copies borrowed input into an owned `String`.
    /// - Access through shared references is thread-safe.
    pub fn new(kind: GcErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// GC error kind.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::GcErrorKind;
/// let kind = GcErrorKind::AllocationFailed;
/// assert_eq!(kind, GcErrorKind::AllocationFailed);
/// ```
///
/// # Notes
///
/// - The caller owns the enum value.
/// - The value is copyable and holds no borrowed references.
/// - Reads through shared references are thread-safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GcErrorKind {
    /// Allocation failed.
    AllocationFailed,
    /// Collection failed.
    CollectFailed,
}

/// Global counter for assigning heap IDs.
static HEAP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Internal GC heap state.
#[derive(Debug, Default)]
struct GcState {
    /// Maps handle IDs to entries.
    entries: HashMap<u64, GcEntry>,
    /// Handles retained as roots.
    roots: HashSet<u64>,
}

/// Minimal metadata for a GC entry.
#[derive(Debug, Clone)]
struct GcEntry {
    /// Root reference count.
    root_count: u64,
    /// Recorded size of the allocation.
    #[allow(dead_code)]
    bytes: usize,
}

/// Namespace for the `std.dsl.gc` facade.
///
/// `Gc` is stateless and exposes functions for operating on heaps.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::{Gc, GcStrategy};
/// let heap = Gc::heap(GcStrategy::Arena);
/// Gc::collect_if_needed(&heap).expect("collect");
/// ```
///
/// # Notes
///
/// - `Gc` owns no heap state.
/// - The value lives in the caller's scope.
/// - A `Mutex` protects operations on a shared heap.
/// - `GcHeap` owns the internal state.
pub struct Gc;

impl Gc {
    /// Creates a new GC heap.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::RefCount);
    /// assert_eq!(heap.strategy, GcStrategy::RefCount);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned heap handle.
    /// - The heap lives while a reference to it is retained.
    /// - Access through shared references is thread-safe.
    /// - Heap IDs increase monotonically within a process.
    pub fn heap(strategy: GcStrategy) -> GcHeap {
        let heap_id = HEAP_COUNTER.fetch_add(1, Ordering::Relaxed);
        GcHeap {
            strategy,
            heap_id,
            next_id: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(GcState::default())),
        }
    }

    /// Creates a root scope and executes a function with it.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::Arena);
    /// Gc::with_scope(heap, |scope| {
    ///     let _scope = scope;
    /// });
    /// ```
    ///
    /// # Notes
    ///
    /// - Passes ownership of the `RootScope` into the closure.
    /// - The `RootScope` lives within the closure's execution scope.
    /// - The closure can safely use shared references.
    /// - Dropping the `RootScope` unregisters its roots.
    pub fn with_scope<T>(heap: GcHeap, f: impl FnOnce(RootScope) -> T) -> T {
        let scope = RootScope {
            heap,
            roots: Vec::new(),
        };
        f(scope)
    }

    /// Allocates a heap handle for the value and returns a reference.
    ///
    /// Records the value's size without retaining the value.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::Arena);
    /// Gc::with_scope(heap, |scope| {
    ///     let handle = Gc::alloc(&scope, 42u64).expect("alloc");
    ///     let _ = handle;
    /// });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the heap state lock cannot be acquired.
    ///
    /// # Notes
    ///
    /// - Consumes the value and records its allocation metadata.
    /// - The returned reference is usable while its heap entry is alive.
    /// - A `Mutex` synchronizes internal state.
    /// - The reference contains only the heap ID and handle ID.
    pub fn alloc<T>(scope: &RootScope, value: T) -> Result<GcRef<T>, GcError> {
        let handle = scope.heap.next_id.fetch_add(1, Ordering::Relaxed);
        let bytes = std::mem::size_of_val(&value);
        let mut state = scope
            .heap
            .state
            .lock()
            .map_err(|_| GcError::new(GcErrorKind::AllocationFailed, "gc state lock failed"))?;
        state.entries.insert(
            handle,
            GcEntry {
                root_count: 0,
                bytes,
            },
        );
        let mut payload = AuditPayload::new(AUDIT_DSL_GC_ALLOC);
        payload.insert("dsl.gc.heap_id", Value::from(scope.heap.heap_id));
        payload.insert(
            "dsl.gc.strategy",
            Value::String(format!("{:?}", scope.heap.strategy)),
        );
        payload.insert("dsl.gc.handle", Value::from(handle));
        payload.insert("dsl.gc.bytes", Value::from(bytes as u64));
        emit_audit(payload).map_err(|error| {
            GcError::new(
                GcErrorKind::AllocationFailed,
                format!("gc audit callback failed: {}", error.message),
            )
        })?;
        Ok(GcRef::new(scope.heap.heap_id, handle))
    }

    /// Registers a reference as a root.
    ///
    /// Ignores references from a different heap.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::Arena);
    /// Gc::with_scope(heap, |scope| {
    ///     let handle = Gc::alloc(&scope, 1u8).expect("alloc");
    ///     let _scope = Gc::pin(scope, &handle);
    /// });
    /// ```
    ///
    /// # Notes
    ///
    /// - Consumes the `RootScope` and returns the updated scope.
    /// - The registration lives as long as the `RootScope`.
    /// - A `Mutex` synchronizes state updates.
    /// - The same handle can be registered more than once.
    pub fn pin<T>(mut scope: RootScope, value: &GcRef<T>) -> RootScope {
        if scope.heap.heap_id == value.heap_id {
            scope.roots.push(value.handle);
            if let Ok(mut state) = scope.heap.state.lock() {
                if let Some(entry) = state.entries.get_mut(&value.handle) {
                    entry.root_count = entry.root_count.saturating_add(1);
                    state.roots.insert(value.handle);
                }
            }
            let mut payload = AuditPayload::new(AUDIT_DSL_GC_ROOT);
            payload.insert("dsl.gc.heap_id", Value::from(scope.heap.heap_id));
            payload.insert("dsl.gc.handle", Value::from(value.handle));
            payload.insert("dsl.gc.action", Value::String("register".into()));
            let _ = emit_audit(payload);
        }
        scope
    }

    /// Collects unrooted entries.
    ///
    /// Removes only entries with no registered roots.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::Arena);
    /// Gc::with_scope(heap.clone(), |scope| {
    ///     let _handle = Gc::alloc(&scope, "value").expect("alloc");
    /// });
    /// Gc::collect(&heap).expect("collect");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the heap state lock cannot be acquired.
    ///
    /// # Notes
    ///
    /// - Drops the removed entries internally.
    /// - The lifetime of each removed entry ends during this call.
    /// - Calls through shared references are thread-safe.
    /// - Collection is based solely on the root count.
    pub fn collect(heap: &GcHeap) -> Result<(), GcError> {
        let mut state = heap
            .state
            .lock()
            .map_err(|_| GcError::new(GcErrorKind::CollectFailed, "gc state lock failed"))?;
        let mut release_targets = Vec::new();
        for (handle, entry) in state.entries.iter() {
            if entry.root_count == 0 {
                release_targets.push(*handle);
            }
        }
        for handle in &release_targets {
            state.entries.remove(handle);
            state.roots.remove(handle);
        }
        let released = release_targets.len() as u64;
        let mut payload = AuditPayload::new(AUDIT_DSL_GC_RELEASE);
        payload.insert("dsl.gc.heap_id", Value::from(heap.heap_id));
        payload.insert(
            "dsl.gc.strategy",
            Value::String(format!("{:?}", heap.strategy)),
        );
        payload.insert("dsl.gc.released", Value::from(released));
        emit_audit(payload).map_err(|error| {
            GcError::new(
                GcErrorKind::CollectFailed,
                format!("gc audit callback failed: {}", error.message),
            )
        })?;
        Ok(())
    }

    /// Runs collection when needed.
    ///
    /// Currently always calls [`Gc::collect`].
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{Gc, GcStrategy};
    /// let heap = Gc::heap(GcStrategy::Arena);
    /// Gc::collect_if_needed(&heap).expect("collect");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` under the same conditions as [`Gc::collect`].
    ///
    /// # Notes
    ///
    /// - Borrows the caller's heap.
    /// - Affects heap entry lifetimes in the same way as `Gc::collect`.
    /// - Locks the heap state to allow concurrent calls through shared references.
    /// - Future implementations may vary by GC strategy.
    pub fn collect_if_needed(heap: &GcHeap) -> Result<(), GcError> {
        Gc::collect(heap)
    }
}

impl Drop for RootScope {
    /// Unregisters root references when the scope ends.
    fn drop(&mut self) {
        if self.roots.is_empty() {
            return;
        }
        let (mut state, recovered_poison) = match self.heap.state.lock() {
            Ok(state) => (state, false),
            Err(poisoned) => (poisoned.into_inner(), true),
        };
        for handle in self.roots.drain(..) {
            if let Some(entry) = state.entries.get_mut(&handle) {
                if entry.root_count > 0 {
                    entry.root_count -= 1;
                }
                if entry.root_count == 0 {
                    state.roots.remove(&handle);
                }
            }
        }
        let mut payload = AuditPayload::new(AUDIT_DSL_GC_ROOT);
        payload.insert("dsl.gc.heap_id", Value::from(self.heap.heap_id));
        payload.insert("dsl.gc.action", Value::String("release".into()));
        payload.insert("dsl.gc.poison_recovered", Value::Bool(recovered_poison));
        let _ = emit_audit(payload);
    }
}

impl IntoDiagnostic for GcError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let code = match self.kind {
            GcErrorKind::AllocationFailed => "dsl.gc.allocation_failed",
            GcErrorKind::CollectFailed => "dsl.gc.collect_failed",
        };
        GuardDiagnostic {
            code,
            domain: "dsl",
            severity: DiagnosticSeverity::Error,
            message: self.message,
            notes: Vec::new(),
            extensions: JsonMap::new(),
            audit_metadata: JsonMap::new(),
        }
    }
}

#[cfg(test)]
mod cycle4_gc_tests {
    use super::*;

    #[test]
    fn root_scope_drop_deregisters_even_when_the_lock_is_poisoned() {
        let heap = Gc::heap(GcStrategy::Arena);
        let scope = RootScope {
            heap: heap.clone(),
            roots: Vec::new(),
        };
        let value = Gc::alloc(&scope, 1_u8).expect("allocate fixture");
        let scope = Gc::pin(scope, &value);
        assert_eq!(
            heap.state.lock().unwrap().entries[&value.handle].root_count,
            1
        );

        let poisoned_heap = heap.clone();
        let result = std::thread::spawn(move || {
            let _state = poisoned_heap.state.lock().unwrap();
            panic!("poison fixture");
        })
        .join();
        assert!(result.is_err());

        drop(scope);
        let state = heap
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(state.entries[&value.handle].root_count, 0);
        assert!(!state.roots.contains(&value.handle));
    }
}
