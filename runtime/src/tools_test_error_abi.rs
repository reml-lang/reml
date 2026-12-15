//! `std.tools.test` diagnostic recording, debug environment behavior, and native error ownership transfer.
use crate::{reml_result_err_payload, runtime_build_guard_diagnostic_payload};
use std::ffi::c_void;
pub(super) fn std_tools_test_error_result(error: crate::test::TestError) -> *mut c_void {
    if std::env::var_os("REML_TEST_DSL_DEBUG").is_some() {
        eprintln!("std.tools.test debug: {error:?}");
    }
    crate::test::record_test_diagnostic(&error);
    let diagnostic = error.to_diagnostic();
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}
