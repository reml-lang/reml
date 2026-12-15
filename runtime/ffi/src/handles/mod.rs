//! Public capability registration handles for the FFI.

/// Handle and registration API for `collections.ref`.
pub mod ref_handle;
/// Registration API for the `collections.table.csv_load` capability.
pub mod table_csv;

/// Re-exports the Ref capability registration function and handle.
pub use ref_handle::{register_ref_capability, RefHandle};
/// Re-exports the Table CSV capability registration function.
pub use table_csv::register_table_csv_capability;
