//! ABI contract checks for `std.parse`.

#[cfg(test)]
pub(crate) mod abi;

#[cfg(test)]
use super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.parse.")
}
