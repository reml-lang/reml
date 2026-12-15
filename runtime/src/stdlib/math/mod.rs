//! `std.math.*` ABI facade.

pub(crate) mod abi;
#[cfg(not(target_family = "wasm"))]
mod complex;
