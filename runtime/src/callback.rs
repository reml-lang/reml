//! Calls Reml functions from library code and carries their panics to the generated caller.
//!
//! Generated code checks for a panic after calling an operation that uses [`propagating`].
//! Inside that operation, [`call`] returns null once a function has panicked, and further
//! functions are not run. Outside it, a panic ends the program because nobody would check.
use super::{dec_ref, reml_call, reml_call_propagating, reml_panic_generation};
use std::{cell::Cell, ffi::c_void};

thread_local! {
    /// The panic generation at the start of the operation whose caller checks for a panic.
    static CHECKED_SINCE: Cell<Option<u64>> = const { Cell::new(None) };
}

struct Scope(Option<u64>);

impl Scope {
    fn enter(checked_since: Option<u64>) -> Self {
        Self(CHECKED_SINCE.replace(checked_since))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        CHECKED_SINCE.set(self.0);
    }
}

/// An operation's result, which the generated caller ignores after a panic.
pub(crate) trait OperationResult {
    fn discard(self) -> Self;
}

impl OperationResult for *mut c_void {
    fn discard(self) -> Self {
        unsafe { dec_ref(self) };
        std::ptr::null_mut()
    }
}

impl OperationResult for *mut crate::parse::ffi::reml_parse_parser_t {
    fn discard(self) -> Self {
        crate::parse::ffi::reml_parse_parser_release(self);
        std::ptr::null_mut()
    }
}

macro_rules! plain_result {
    ($($ty:ty),*) => {
        $(impl OperationResult for $ty {
            fn discard(self) -> Self {
                Self::default()
            }
        })*
    };
}
plain_result!(bool, i64, ());

/// Runs an operation after which generated code checks for a panic, and releases its result if
/// one occurred. List the exported symbol in `LIBRARY_CALLBACKS` of the LLVM backend.
pub(crate) fn propagating<T: OperationResult>(operation: impl FnOnce() -> T) -> T {
    let before = unsafe { reml_panic_generation() };
    let result = {
        let _scope = Scope::enter(Some(before));
        operation()
    };
    if unsafe { reml_panic_generation() } == before {
        result
    } else {
        result.discard()
    }
}

/// Runs part of an operation, which returns `None` if a function panicked. With `checked`, the
/// caller looks for the panic itself, even outside [`propagating`].
#[cfg(feature = "iter_ffi_exports")]
pub(crate) fn attempt<T>(checked: bool, operation: impl FnOnce() -> T) -> Option<T> {
    let _scope = checked.then(|| Scope::enter(Some(unsafe { reml_panic_generation() })));
    let value = operation();
    (!panicked()).then_some(value)
}

/// Runs a native call that invokes Reml functions itself. Passes whether to propagate a panic.
#[cfg(feature = "iter_ffi_exports")]
pub(crate) fn native<T>(call: impl FnOnce(bool) -> T) -> Option<T> {
    if panicked() {
        return None;
    }
    let scope = Scope::enter(None);
    Some(call(scope.0.is_some()))
}

/// Whether a function has panicked in the current operation. Loops stop when this holds.
pub(crate) fn panicked() -> bool {
    CHECKED_SINCE
        .get()
        .is_some_and(|before| unsafe { reml_panic_generation() } != before)
}

/// Calls a Reml function and returns its owned result, or null after a panic.
pub(crate) unsafe fn call(closure: *mut c_void, arguments: &mut [*mut c_void]) -> *mut c_void {
    let count = arguments.len() as i64;
    if CHECKED_SINCE.get().is_none() {
        return unsafe { reml_call(closure, count, arguments.as_mut_ptr()) };
    }
    if panicked() {
        return std::ptr::null_mut();
    }
    let result = {
        // The function's own library calls start operations of their own.
        let _scope = Scope::enter(None);
        unsafe { reml_call_propagating(closure, count, arguments.as_mut_ptr()) }
    };
    if panicked() {
        result.discard()
    } else {
        result
    }
}
