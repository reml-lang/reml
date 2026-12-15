//! Capability input decoding, fallback behavior, and platform-specific constructor lookup.
use crate::{reml_get_type_tag, reml_unbox_string, REML_TAG_STRING};
use std::{
    ffi::{c_char, c_void, CString},
    str::FromStr,
};
#[cfg(not(windows))]
const RTLD_NOW: i32 = 2;
#[cfg(not(windows))]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, symbol_name: *const c_char) -> *mut c_void;
}
pub(super) fn capability_abi_capability_from_ptr(value: *mut c_void) -> &'static str {
    capability_abi_string_from_ptr(value)
        .map(capability_abi_leak_string)
        .unwrap_or("runtime.async")
}

pub(super) fn capability_abi_requirement_from_ptr(
    value: *mut c_void,
) -> crate::stage::StageRequirement {
    if value.is_null() {
        return crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta);
    }

    if let Some(text) = capability_abi_string_from_ptr(value) {
        if let Ok(requirement) = crate::stage::StageRequirement::from_str(&text) {
            return requirement;
        }
    }

    if let Some(requirement) = unsafe { capability_abi_requirement_from_ctor(value) } {
        return requirement;
    }

    crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta)
}

fn capability_abi_leak_string(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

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

#[cfg(not(windows))]
unsafe fn capability_abi_lookup_symbol(name: &str) -> Option<*mut c_void> {
    let handle = dlopen(std::ptr::null(), RTLD_NOW);
    if handle.is_null() {
        return None;
    }
    let name = CString::new(name).ok()?;
    let symbol = dlsym(handle, name.as_ptr());
    if symbol.is_null() {
        None
    } else {
        Some(symbol)
    }
}

#[cfg(windows)]
unsafe fn capability_abi_lookup_symbol(name: &str) -> Option<*mut c_void> {
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    if module.is_null() {
        return None;
    }
    let name = CString::new(name).ok()?;
    let symbol = unsafe { GetProcAddress(module, name.as_ptr()) };
    (!symbol.is_null()).then_some(symbol)
}

unsafe fn capability_abi_lookup_ctor_predicate(
    name: &str,
) -> Option<unsafe extern "C" fn(*mut c_void) -> bool> {
    capability_abi_lookup_symbol(name).map(|symbol| std::mem::transmute(symbol))
}

unsafe fn capability_abi_lookup_payload_accessor(
    name: &str,
) -> Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void> {
    capability_abi_lookup_symbol(name).map(|symbol| std::mem::transmute(symbol))
}

unsafe fn capability_abi_stage_from_ctor(value: *mut c_void) -> Option<crate::stage::StageId> {
    let candidates = [
        (
            "reml_is_ctor_Experimental",
            crate::stage::StageId::Experimental,
        ),
        ("reml_is_ctor_Alpha", crate::stage::StageId::Alpha),
        ("reml_is_ctor_Beta", crate::stage::StageId::Beta),
        ("reml_is_ctor_Stable", crate::stage::StageId::Stable),
    ];
    for (symbol, stage) in candidates {
        if let Some(predicate) = capability_abi_lookup_ctor_predicate(symbol) {
            if predicate(value) {
                return Some(stage);
            }
        }
    }
    None
}

unsafe fn capability_abi_requirement_from_ctor(
    value: *mut c_void,
) -> Option<crate::stage::StageRequirement> {
    let cases = [
        (
            "reml_is_ctor_AtLeast",
            "reml_ctor_payload_AtLeast",
            crate::stage::StageRequirement::AtLeast as fn(crate::stage::StageId) -> _,
        ),
        (
            "reml_is_ctor_Exact",
            "reml_ctor_payload_Exact",
            crate::stage::StageRequirement::Exact as fn(crate::stage::StageId) -> _,
        ),
    ];
    for (predicate_symbol, payload_symbol, constructor) in cases {
        let Some(predicate) = capability_abi_lookup_ctor_predicate(predicate_symbol) else {
            continue;
        };
        if !predicate(value) {
            continue;
        }
        let payload = capability_abi_lookup_payload_accessor(payload_symbol)?(value);
        if let Some(stage) = unsafe { decode_requirement_payload_stage(payload) } {
            return Some(constructor(stage));
        }
    }
    None
}

unsafe fn decode_requirement_payload_stage(payload: *mut c_void) -> Option<crate::stage::StageId> {
    if let Some(stage) = unsafe { capability_abi_stage_from_ctor(payload) } {
        return Some(stage);
    }
    if let Some(text) = capability_abi_string_from_ptr(payload) {
        if let Ok(stage) = crate::stage::StageId::from_str(&text) {
            return Some(stage);
        }
    }
    None
}

pub(super) unsafe fn gate_box_string(value: &str) -> *mut c_void {
    unsafe extern "C" {
        fn reml_box_string(value: crate::parse::ffi::reml_string_t) -> *mut c_void;
    }

    if value.is_empty() {
        return reml_box_string(crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        });
    }

    let bytes = value.as_bytes().to_vec().into_boxed_slice();
    let len = bytes.len();
    let data = Box::into_raw(bytes) as *mut u8;
    reml_box_string(crate::parse::ffi::reml_string_t {
        data: data as *const u8,
        length: len as i64,
    })
}

#[cfg(test)]
mod capability_decoder_boundary_tests {
    use super::*;
    use crate::{dec_ref, net_box_string, reml_box_bool};
    #[test]
    fn capability_decoder_preserves_null_type_fallback_and_borrowed_string() {
        assert_eq!(
            capability_abi_capability_from_ptr(std::ptr::null_mut()),
            "runtime.async"
        );
        assert_eq!(
            capability_abi_requirement_from_ptr(std::ptr::null_mut()),
            crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Beta)
        );
        let wrong = unsafe { reml_box_bool(1) };
        assert!(capability_abi_string_from_ptr(wrong).is_none());
        assert_eq!(capability_abi_capability_from_ptr(wrong), "runtime.async");
        let name = unsafe { net_box_string("cmr.borrowed.capability") };
        let stage = unsafe { net_box_string("exact:stable") };
        assert_eq!(
            capability_abi_capability_from_ptr(name),
            "cmr.borrowed.capability"
        );
        assert_eq!(
            capability_abi_requirement_from_ptr(stage),
            crate::stage::StageRequirement::Exact(crate::stage::StageId::Stable)
        );
        assert_eq!(
            capability_abi_string_from_ptr(name).as_deref(),
            Some("cmr.borrowed.capability")
        );
        assert_eq!(
            capability_abi_string_from_ptr(stage).as_deref(),
            Some("exact:stable")
        );
        unsafe {
            dec_ref(wrong);
            dec_ref(name);
            dec_ref(stage);
        }
    }
    #[test]
    fn capability_decoder_preserves_missing_and_nul_symbol_rejection() {
        unsafe {
            assert!(capability_abi_lookup_symbol("cmr_missing_symbol_20261002").is_none());
            assert!(capability_abi_lookup_symbol("cmr\0invalid").is_none());
        }
    }
}
