//! Persistent data structures for the runtime.
//!
//! These structures share references so snapshots stay stable across generations.
//! Choose an [`arena`](crate::collections::persistent::arena), a [`btree`](crate::collections::persistent::btree),
//! or a [`list`](crate::collections::persistent::list) for the workload.

/// Arena for nodes shared by persistent data structures.
pub mod arena;
/// B-tree implementations of persistent maps and sets.
pub mod btree;
/// Persistent list implementation.
pub mod list;
