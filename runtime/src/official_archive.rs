//! USTAR reading and extraction for `reml-official-archive`.

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod staging;
#[cfg(not(target_family = "wasm"))]
mod tar;
