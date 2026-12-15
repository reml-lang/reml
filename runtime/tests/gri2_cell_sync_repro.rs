//! Regression fixture for the auto-trait contract after GRI-C0009.
//!
//! `Cell<T>` can move with its owner but cannot be accessed concurrently through shared references.

use reml_runtime::collections::mutable::Cell;
use static_assertions::{assert_impl_all, assert_not_impl_any};

assert_impl_all!(Cell<u64>: Send);
assert_not_impl_any!(Cell<u64>: Sync);

#[test]
fn unsynchronized_cell_remains_usable_on_one_thread() {
    let cell = Cell::new(1_u64);
    cell.set(2);
    assert_eq!(cell.get(), 2);
    assert_eq!(cell.replace(3), 2);
    assert_eq!(cell.into_inner(), 3);
}
