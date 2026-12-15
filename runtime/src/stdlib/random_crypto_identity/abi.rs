//! random / crypto / identity generated ABI ownership boundary.

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.crypto.digest.")
        || export.canonical_path.starts_with("std.identity.uuid.")
        || export.canonical_path.starts_with("std.random.")
}
