//! Decodes borrowed string inputs.
use crate::{reml_get_type_tag, reml_unbox_string, REML_TAG_STRING};
use std::ffi::c_void;
pub(super) fn capability_abi_string_from_ptr(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    unsafe {
        if reml_get_type_tag(value) != REML_TAG_STRING {
            return None;
        }
        let raw = reml_unbox_string(value);
        if raw.data.is_null() || raw.length < 0 {
            return None;
        }
        let bytes = std::slice::from_raw_parts(raw.data, raw.length as usize);
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }
}

#[cfg(test)]
mod capability_decoder_boundary_tests {
    use super::*;
    use crate::{dec_ref, net_box_string, reml_box_bool};
    #[test]
    fn capability_decoder_borrows_strings_and_rejects_other_values() {
        assert!(capability_abi_string_from_ptr(std::ptr::null_mut()).is_none());
        let wrong = unsafe { reml_box_bool(1) };
        assert!(capability_abi_string_from_ptr(wrong).is_none());
        let name = unsafe { net_box_string("cmr.borrowed.capability") };
        assert_eq!(
            capability_abi_string_from_ptr(name).as_deref(),
            Some("cmr.borrowed.capability")
        );
        unsafe {
            dec_ref(wrong);
            dec_ref(name);
        }
    }
}
