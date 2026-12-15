//! Connects the shared iterator model to runtime-specific C ABI exports.

pub use reml_runtime_core::prelude::iter::*;

#[cfg(feature = "iter_ffi_exports")]
#[path = "iter_ffi.rs"]
pub(crate) mod ffi;
