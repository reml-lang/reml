//! Native ABI for `std.c`.

#[cfg(test)]
pub(crate) mod abi;

#[cfg(not(target_family = "wasm"))]
pub(crate) mod c_string;

#[cfg(not(target_family = "wasm"))]
mod c_output;

#[cfg(not(target_family = "wasm"))]
mod native_ffi;
