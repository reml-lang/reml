//! Builds owned native byte arrays and transfers each element reference.
use crate::{dec_ref, reml_array_from, reml_box_i64};
use std::ffi::c_void;
pub(super) unsafe fn runtime_box_bytes_array(bytes: &[u8]) -> *mut c_void {
    let mut items = bytes
        .iter()
        .map(|byte| unsafe { reml_box_i64(i64::from(*byte)) })
        .collect::<Vec<_>>();
    unsafe {
        let array = reml_array_from(items.len() as i64, items.as_mut_ptr());
        for item in items {
            dec_ref(item);
        }
        array
    }
}
