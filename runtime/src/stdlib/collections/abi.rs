//! ABI for the collections pilot.

use std::ffi::c_void;

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.collections.")
        || export.canonical_path.starts_with("base.builtin.")
}

/// The existing iterator provider implements `collect_list`.
/// This module exposes its C ABI.
#[export_name = "reml_std_collections_iter_collect_list"]
pub extern "C" fn collect_list(iter_ptr: *mut c_void) -> *mut c_void {
    crate::Iter_u002Ecollect_list(iter_ptr)
}
