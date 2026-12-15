//! Helpers for protecting shared test state.
//!
//! Serializes tests with a shared lock when execution order or concurrency could cause conflicts.

use once_cell::sync::Lazy;
use std::sync::{Mutex, MutexGuard};

/// Global lock for mutual exclusion between tests.
static TEST_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

/// Acquires the global test lock.
///
/// # Examples
///
/// ```
/// # use reml_runtime::test_support::lock;
/// let _guard = lock();
/// ```
///
/// # Panics
///
/// Panics if the lock is poisoned.
///
/// # Notes
///
/// - The guard holds the lock until it is dropped.
/// - The mutex protects `()` and stores no shared data.
/// - The standard library mutex provides thread safety through shared references.
pub fn lock() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap()
}
