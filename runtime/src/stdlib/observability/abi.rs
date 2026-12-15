//! ABI for the public observability provider.

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.observability.")
}
