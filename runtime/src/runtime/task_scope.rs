//! Creates and manages async task scopes.
//!
//! Provides Rust wrappers around the low-level FFI for counting and
//! cleaning up runtime tasks by scope.
//! Use [`begin`](crate::runtime::task_scope::begin), [`enter`](crate::runtime::task_scope::enter),
//! [`leave`](crate::runtime::task_scope::leave), and [`end`](crate::runtime::task_scope::end) to manage a scope. See [`snapshot`](crate::runtime::task_scope::snapshot) and [`cleanup_stats`](crate::runtime::task_scope::cleanup_stats) for counts.

use std::ffi::{c_char, c_void, CString};
use std::ptr;

/// Task scope progress snapshot.
///
/// Holds counts of tasks in the scope at the time of the call.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("snapshot"));
/// let snapshot = task_scope::snapshot(scope_id);
/// task_scope::end(scope_id);
/// if let Some(value) = snapshot {
///     let _ = (value.total, value.completed, value.pending);
/// }
/// ```
///
/// # Notes
///
/// - The caller owns the returned numeric counts.
/// - Later updates do not affect the snapshot.
/// - Callers must coordinate concurrent use because aggregation reads shared runtime state.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TaskScopeSnapshot {
    /// Total tasks.
    pub total: i64,
    /// Completed tasks.
    pub completed: i64,
    /// Pending tasks.
    pub pending: i64,
}

/// Task scope cleanup statistics.
///
/// Holds the numbers of joined, cancelled, and leaked tasks at scope exit.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("cleanup"));
/// let stats = task_scope::cleanup_stats(scope_id);
/// task_scope::end(scope_id);
/// if let Some(value) = stats {
///     let _ = (value.joined, value.cancelled, value.leaked);
/// }
/// ```
///
/// # Notes
///
/// - The caller owns the returned numeric counts.
/// - Later updates do not affect the statistics.
/// - Callers must coordinate concurrent use because aggregation reads shared runtime state.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TaskScopeCleanupStats {
    /// Joined tasks.
    pub joined: i64,
    /// Cancelled tasks.
    pub cancelled: i64,
    /// Leaked tasks.
    pub leaked: i64,
}

// Task scope FFI declarations.
extern "C" {
    // Starts a task scope and returns its ID.
    fn reml_std_concurrency_task_scope_begin(origin: *const c_char) -> u64;
    // Starts a task scope with options and returns its ID.
    fn reml_std_concurrency_task_scope_begin_with_options(
        options_value: *mut c_void,
        default_origin: *const c_char,
    ) -> u64;
    // Gets the current task scope ID.
    fn reml_std_concurrency_task_scope_current() -> u64;
    // Makes the specified scope current.
    fn reml_std_concurrency_task_scope_enter(scope_id: u64);
    // Leaves the specified scope and clears the current scope when needed.
    fn reml_std_concurrency_task_scope_leave(scope_id: u64);
    // Ends the scope and runs cleanup.
    fn reml_std_concurrency_task_scope_end(scope_id: u64);
    // Gets a progress snapshot for the scope.
    fn reml_std_concurrency_task_scope_snapshot(
        scope_id: u64,
        out_total: *mut i64,
        out_completed: *mut i64,
        out_pending: *mut i64,
    ) -> i32;
    // Gets cleanup statistics for the scope.
    fn reml_std_concurrency_task_scope_cleanup_stats(
        scope_id: u64,
        out_joined: *mut i64,
        out_cancelled: *mut i64,
        out_leaked: *mut i64,
    ) -> i32;
    // Associates a task with a cancellation token.
    fn reml_std_concurrency_task_bind_cancel_token(
        task_value: *mut c_void,
        token_value: *mut c_void,
    ) -> i32;
}

/// Starts a new task scope and returns its ID.
///
/// The new scope becomes the current scope.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("example"));
/// task_scope::end(scope_id);
/// ```
///
/// # Notes
///
/// - The runtime manages the scope. Rust keeps its numeric `scope_id`.
/// - `scope_id` remains valid until [`end`] is called.
/// - Callers must coordinate concurrent use because the operation updates global state.
///
/// An `origin` containing `\0` is treated as absent.
pub fn begin(origin: Option<&str>) -> u64 {
    let origin = match origin {
        Some(value) => CString::new(value).ok(),
        None => None,
    };
    let ptr = origin
        .as_ref()
        .map(|value| value.as_ptr())
        .unwrap_or(std::ptr::null());
    unsafe { reml_std_concurrency_task_scope_begin(ptr) }
}

/// Starts a task scope with options and returns its ID.
///
/// Use this when passing a low-level options value.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin_with_options(None, Some("with_options"));
/// task_scope::end(scope_id);
/// ```
///
/// # Notes
///
/// - The caller retains ownership of `options_value`.
/// - Borrows `options_value` for the duration of the call.
/// - Callers must coordinate concurrent use because the operation updates global state.
///
/// A `default_origin` containing `\0` is treated as absent.
pub fn begin_with_options(options_value: Option<*mut c_void>, default_origin: Option<&str>) -> u64 {
    let origin = match default_origin {
        Some(value) => CString::new(value).ok(),
        None => None,
    };
    let origin_ptr = origin
        .as_ref()
        .map(|value| value.as_ptr())
        .unwrap_or(ptr::null());
    let options_ptr = options_value.unwrap_or(ptr::null_mut());
    unsafe { reml_std_concurrency_task_scope_begin_with_options(options_ptr, origin_ptr) }
}

/// Gets the current task scope ID.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("current"));
/// let current_id = task_scope::current();
/// task_scope::end(scope_id);
/// let _ = current_id;
/// ```
///
/// # Notes
///
/// - Returns the value at the time of the call.
/// - Depends on runtime state. Callers coordinate concurrent use.
///
/// Returns `0` when no scope is set.
pub fn current() -> u64 {
    unsafe { reml_std_concurrency_task_scope_current() }
}

/// Makes the specified task scope current.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("enter"));
/// task_scope::enter(scope_id);
/// task_scope::leave(scope_id);
/// task_scope::end(scope_id);
/// ```
///
/// # Notes
///
/// - Passes the numeric `scope_id` by value.
/// - `scope_id` remains valid until [`end`] is called.
/// - Callers must coordinate concurrent use because the operation updates global state.
pub fn enter(scope_id: u64) {
    unsafe { reml_std_concurrency_task_scope_enter(scope_id) }
}

/// Leaves the specified task scope.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("leave"));
/// task_scope::enter(scope_id);
/// task_scope::leave(scope_id);
/// task_scope::end(scope_id);
/// ```
///
/// # Notes
///
/// - Passes the numeric `scope_id` by value.
/// - `scope_id` remains valid until [`end`] is called.
/// - Callers must coordinate concurrent use because the operation updates global state.
///
/// A `scope_id` of 0 clears the current scope.
pub fn leave(scope_id: u64) {
    unsafe { reml_std_concurrency_task_scope_leave(scope_id) }
}

/// Ends the specified scope and runs cleanup.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("end"));
/// task_scope::end(scope_id);
/// ```
///
/// # Notes
///
/// - Passes the numeric `scope_id` by value.
/// - Updates cleanup counts at the time of the call.
/// - Callers must coordinate concurrent use because the operation updates global state.
///
/// Does nothing when `scope_id` is 0.
pub fn end(scope_id: u64) {
    unsafe { reml_std_concurrency_task_scope_end(scope_id) }
}

/// Gets a progress snapshot for the scope.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("snapshot"));
/// let snapshot = task_scope::snapshot(scope_id);
/// task_scope::end(scope_id);
/// let _ = snapshot;
/// ```
///
/// # Notes
///
/// - The caller owns the returned [`TaskScopeSnapshot`].
/// - Later updates do not affect the snapshot.
/// - Callers must coordinate concurrent use because aggregation reads shared runtime state.
///
/// Returns `None` when `scope_id` is 0.
pub fn snapshot(scope_id: u64) -> Option<TaskScopeSnapshot> {
    let mut total = 0;
    let mut completed = 0;
    let mut pending = 0;
    let ok = unsafe {
        reml_std_concurrency_task_scope_snapshot(scope_id, &mut total, &mut completed, &mut pending)
    };
    if ok == 0 {
        return None;
    }
    Some(TaskScopeSnapshot {
        total,
        completed,
        pending,
    })
}

/// Gets cleanup statistics for the scope.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::task_scope;
///
/// let scope_id = task_scope::begin(Some("cleanup"));
/// let stats = task_scope::cleanup_stats(scope_id);
/// task_scope::end(scope_id);
/// let _ = stats;
/// ```
///
/// # Notes
///
/// - The caller owns the returned [`TaskScopeCleanupStats`].
/// - Later updates do not affect the statistics.
/// - Callers must coordinate concurrent use because aggregation reads shared runtime state.
///
/// Returns `None` when `scope_id` is 0 or the scope does not exist.
pub fn cleanup_stats(scope_id: u64) -> Option<TaskScopeCleanupStats> {
    let mut joined = 0;
    let mut cancelled = 0;
    let mut leaked = 0;
    let ok = unsafe {
        reml_std_concurrency_task_scope_cleanup_stats(
            scope_id,
            &mut joined,
            &mut cancelled,
            &mut leaked,
        )
    };
    if ok == 0 {
        return None;
    }
    Some(TaskScopeCleanupStats {
        joined,
        cancelled,
        leaked,
    })
}

/// Associates a task value with a cancellation token.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::task_scope;
/// use std::ptr;
///
/// let ok = unsafe { task_scope::bind_cancel_token(ptr::null_mut(), ptr::null_mut()) };
/// assert!(!ok);
/// ```
///
/// # Notes
///
/// - The caller retains ownership of `task_value` and `token_value`.
/// - `token_value` must stay valid for the task's lifetime.
/// - Updates shared state. Callers coordinate concurrent use.
///
/// Returns `false` for an invalid pointer or an unregistered task.
///
/// # Safety
///
/// - `task_value` and `token_value` must be null or valid handles recognized by the runtime.
pub unsafe fn bind_cancel_token(task_value: *mut c_void, token_value: *mut c_void) -> bool {
    unsafe { reml_std_concurrency_task_bind_cancel_token(task_value, token_value) != 0 }
}
