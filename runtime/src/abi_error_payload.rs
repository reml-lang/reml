//! Native plugin and text error payloads with fixed codes, messages, and ownership transfer.
use super::{net_box_string, reml_result_err_payload, runtime_owned_record};
use std::ffi::c_void;
pub(super) fn plugin_invoke_error_result(code: &str, message: &str) -> *mut c_void {
    unsafe {
        let code = net_box_string(code);
        let message = net_box_string(message);
        reml_result_err_payload(runtime_owned_record(vec![code, message]))
    }
}
