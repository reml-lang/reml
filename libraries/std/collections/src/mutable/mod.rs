//! Mutable collection types used by the runtime.
//!
//! APIs for temporary updates or incremental construction. Choose a
//! [`Cell`](crate::collections::mutable::Cell), [`Ref`](crate::collections::mutable::Ref),
//! [`Table`](crate::collections::mutable::Table), or [`RuntimeVec`](crate::collections::mutable::RuntimeVec).
//! The `Effectful*` variants track effect labels for auditing.

/// Mutable cells.
pub mod cell;
/// Mutable reference wrappers.
pub mod r#ref;
/// Table data structures.
pub mod table;
/// `Vec` wrappers.
pub mod vec;

/// Public entry point for the mutable cell API.
pub use cell::{Cell, EffectfulCell};
/// Public entry point for the mutable shared reference API.
pub use r#ref::{BorrowError, EffectfulRef, Ref, RefGuard, RefMutGuard};
/// Public entry point for the mutable table API.
pub use table::{EffectfulTable, Table, TableIter};
/// Public entry point for the mutable vector API.
pub use vec::{EffectfulVec, RuntimeVec};
