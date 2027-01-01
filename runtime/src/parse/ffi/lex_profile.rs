//! Identifier profiles and parser ownership and borrowed views of LexProfile.
use super::registered_handles::{
    registered_arc_into_ptr, registered_arc_release, registered_arc_retain,
};
use super::{parser_from_ptr, reml_parse_parser_t, FfiParser};
use crate::{reml_box_i64_shared, reml_get_type_tag, reml_unbox_i64, REML_TAG_INT};
use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IdentifierProfileHandle {
    Unicode,
    AsciiCompat,
}

struct LexProfileHandle {
    whitespace: FfiParser,
    identifier: IdentifierProfileHandle,
}

static LEX_PROFILE_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

// A profile is a boxed integer, so Reml code can hold, share, and release it like any other value.
unsafe fn identifier_profile_from_ptr(ptr: *mut c_void) -> Option<IdentifierProfileHandle> {
    if ptr.is_null() || unsafe { reml_get_type_tag(ptr) } != REML_TAG_INT {
        return None;
    }
    match unsafe { reml_unbox_i64(ptr) } {
        value if value == IdentifierProfileHandle::Unicode as i64 => {
            Some(IdentifierProfileHandle::Unicode)
        }
        value if value == IdentifierProfileHandle::AsciiCompat as i64 => {
            Some(IdentifierProfileHandle::AsciiCompat)
        }
        _ => None,
    }
}

pub(super) unsafe fn lex_profile_arc_from_ptr(ptr: *const c_void) -> Option<BorrowedLexProfile> {
    if ptr.is_null() {
        return None;
    }
    let handles = LEX_PROFILE_HANDLES
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !handles.contains(&(ptr as usize)) {
        return None;
    }
    Some(BorrowedLexProfile {
        owner: std::mem::ManuallyDrop::new(unsafe {
            std::sync::Arc::from_raw(ptr as *const LexProfileHandle)
        }),
    })
}

#[export_name = "reml_std_parse_identifier_profile_unicode"]
pub extern "C" fn reml_parse_identifier_profile_unicode() -> *mut c_void {
    unsafe { reml_box_i64_shared(IdentifierProfileHandle::Unicode as i64) }
}

#[export_name = "reml_std_parse_identifier_profile_ascii_compat"]
pub extern "C" fn reml_parse_identifier_profile_ascii_compat() -> *mut c_void {
    unsafe { reml_box_i64_shared(IdentifierProfileHandle::AsciiCompat as i64) }
}

#[export_name = "reml_std_parse_lex_profile_new"]
pub extern "C" fn reml_parse_lex_profile_new(
    whitespace: *mut reml_parse_parser_t,
    identifier: *mut c_void,
) -> *mut c_void {
    let Some(whitespace) = parser_from_ptr(whitespace) else {
        return std::ptr::null_mut();
    };
    let Some(identifier) = (unsafe { identifier_profile_from_ptr(identifier) }) else {
        return std::ptr::null_mut();
    };
    registered_arc_into_ptr(
        LexProfileHandle {
            whitespace,
            identifier,
        },
        &LEX_PROFILE_HANDLES,
    )
}

/// Retains one shared ownership reference to the `LexProfile`.
///
/// # Safety
///
/// `profile` must represent an unreleased owner returned by `new` or `retain_v1`.
#[export_name = "reml_std_parse_lex_profile_retain_v1"]
pub unsafe extern "C" fn reml_parse_lex_profile_retain(profile: *mut c_void) {
    let _ = unsafe { registered_arc_retain::<LexProfileHandle>(profile, &LEX_PROFILE_HANDLES) };
}

/// Releases one shared ownership reference to the `LexProfile`. A null pointer is a no-op.
///
/// # Safety
///
/// A non-null `profile` must represent an unreleased owner.
#[export_name = "reml_std_parse_lex_profile_release_v1"]
pub unsafe extern "C" fn reml_parse_lex_profile_release(profile: *mut c_void) {
    let _ = unsafe { registered_arc_release::<LexProfileHandle>(profile, &LEX_PROFILE_HANDLES) };
}
// Borrows the Arc without adding a native owner. The state fields remain private.
pub(super) struct BorrowedLexProfile {
    owner: std::mem::ManuallyDrop<std::sync::Arc<LexProfileHandle>>,
}

impl BorrowedLexProfile {
    pub(super) fn whitespace(&self) -> FfiParser {
        self.owner.whitespace.clone()
    }

    pub(super) fn identifier_name(&self) -> &'static str {
        match self.owner.identifier {
            IdentifierProfileHandle::Unicode => "unicode",
            IdentifierProfileHandle::AsciiCompat => "ascii-compat",
        }
    }

    #[cfg(test)]
    pub(super) fn owner_count(&self) -> usize {
        std::sync::Arc::strong_count(&self.owner)
    }
}
