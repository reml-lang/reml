//! `std.io.*` ABI facade.

pub(crate) mod abi;
#[cfg(not(target_family = "wasm"))]
mod file_changes;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod read_chunk;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod rooted;
#[cfg(not(target_family = "wasm"))]
mod text_files;
#[cfg(not(target_family = "wasm"))]
mod watcher;
