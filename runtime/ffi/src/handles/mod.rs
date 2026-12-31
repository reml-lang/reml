//! Public capability registration handles for the FFI.

/// Handle and registration API for `collections.ref`.
pub mod ref_handle;

/// Re-exports the Ref capability registration function and handle.
pub use ref_handle::{register_ref_capability, RefHandle};
