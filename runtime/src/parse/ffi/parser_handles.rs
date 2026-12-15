//! Borrows parser handles through Arc, registers handles, and cleans up plans on the last release.
use super::runtime_plans::release_runtime_plan;
use super::{reml_parse_parser_t, FfiParser};
use std::sync::Arc;
fn temporary_parser_owner(ptr: *mut reml_parse_parser_t) -> Option<Arc<FfiParser>> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        Arc::increment_strong_count(ptr as *const FfiParser);
        let handle = Arc::from_raw(ptr as *const FfiParser);
        Some(handle)
    }
}
/// Restores a `Parser` from an FFI handle and increments its reference count.
pub(crate) fn parser_from_ptr(ptr: *mut reml_parse_parser_t) -> Option<FfiParser> {
    temporary_parser_owner(ptr).map(|handle| handle.as_ref().clone())
}

/// Converts a `Parser` to an FFI handle.
pub(super) fn parser_into_ptr(parser: FfiParser) -> *mut reml_parse_parser_t {
    Arc::into_raw(Arc::new(parser)) as *mut reml_parse_parser_t
}

/// Increments the parser handle's reference count.
///
/// # Notes
///
/// - A null pointer is a no-op.
#[export_name = "reml_std_parse_parser_retain"]
pub extern "C" fn reml_parse_parser_retain(_parser: *mut reml_parse_parser_t) {
    if _parser.is_null() {
        return;
    }
    unsafe {
        Arc::increment_strong_count(_parser as *const FfiParser);
    }
}

fn release_owned_parser(_parser: *mut reml_parse_parser_t, handle: Arc<FfiParser>) {
    if Arc::strong_count(&handle) == 1 {
        release_runtime_plan(_parser);
    }
    drop(handle);
}
/// Decrements the parser handle's reference count.
///
/// # Notes
///
/// - A null pointer is a no-op.
#[export_name = "reml_std_parse_parser_release"]
pub extern "C" fn reml_parse_parser_release(_parser: *mut reml_parse_parser_t) {
    if _parser.is_null() {
        return;
    }
    unsafe {
        let handle = Arc::from_raw(_parser as *const FfiParser);
        release_owned_parser(_parser, handle);
    }
}

#[cfg(test)]
#[path = "parser_handles_tests.rs"]
mod tests;
