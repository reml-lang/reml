//! RecoveryProfile and ParseLimits registrations, persistent updates, and read-only projections.
use super::registered_handles::{
    registered_arc_clone, registered_arc_into_ptr, registered_arc_release, registered_arc_retain,
};
use super::{
    reml_adt_new, reml_adt_t, reml_get_type_tag, reml_string_t, string_from_ptr, REML_TAG_ADT,
};
use serde_json::{Map, Value};
use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

static PARSE_LIMITS_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

static RECOVERY_PROFILE_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

#[derive(Clone)]
pub(super) struct RecoveryProfileHandle {
    mode: String,
    sync_tokens: Vec<String>,
    max_diagnostics: Option<usize>,
}

#[derive(Default)]
pub(super) struct ParseLimitsHandle {
    values: Option<[i64; 5]>,
}

pub(super) unsafe fn parse_limits_arc_from_ptr(
    limits: *const c_void,
) -> Option<std::sync::Arc<ParseLimitsHandle>> {
    unsafe { registered_arc_clone(limits, &PARSE_LIMITS_HANDLES) }
}

pub(super) unsafe fn recovery_profile_arc_from_ptr(
    profile: *const c_void,
) -> Option<std::sync::Arc<RecoveryProfileHandle>> {
    unsafe { registered_arc_clone(profile, &RECOVERY_PROFILE_HANDLES) }
}

fn recovery_mode_name(mode: *const c_void) -> Option<&'static str> {
    if mode.is_null() || unsafe { reml_get_type_tag(mode as *mut c_void) } != REML_TAG_ADT {
        return None;
    }
    match unsafe { (*(mode as *const reml_adt_t)).tag } {
        0 => Some("off"),
        1 => Some("collect"),
        _ => None,
    }
}

#[export_name = "reml_std_parse_recovery_mode_fail_fast"]
pub extern "C" fn reml_parse_recovery_mode_fail_fast() -> *mut c_void {
    unsafe { reml_adt_new(0, std::ptr::null_mut()) }
}

#[export_name = "reml_std_parse_recovery_mode_collect"]
pub extern "C" fn reml_parse_recovery_mode_collect() -> *mut c_void {
    unsafe { reml_adt_new(1, std::ptr::null_mut()) }
}

#[export_name = "reml_std_parse_recovery_profile_new"]
pub extern "C" fn reml_parse_recovery_profile_new(
    mode: *const c_void,
    max_diagnostics: i64,
) -> *mut c_void {
    let Some(mode) = recovery_mode_name(mode) else {
        return std::ptr::null_mut();
    };
    let Ok(max_diagnostics) = usize::try_from(max_diagnostics) else {
        return std::ptr::null_mut();
    };
    registered_arc_into_ptr(
        RecoveryProfileHandle {
            mode: mode.into(),
            sync_tokens: Vec::new(),
            max_diagnostics: Some(max_diagnostics),
        },
        &RECOVERY_PROFILE_HANDLES,
    )
}

#[export_name = "reml_std_parse_recovery_profile_with_sync_token"]
pub extern "C" fn reml_parse_recovery_profile_with_sync_token(
    profile: *const c_void,
    token: reml_string_t,
) -> *mut c_void {
    let Some(profile) = (unsafe { recovery_profile_arc_from_ptr(profile) }) else {
        return std::ptr::null_mut();
    };
    let mut next = (*profile).clone();
    let token = string_from_ptr(&token);
    if !next.sync_tokens.contains(&token) {
        next.sync_tokens.push(token);
    }
    registered_arc_into_ptr(next, &RECOVERY_PROFILE_HANDLES)
}

/// Retains one shared ownership reference to the `RecoveryProfile`.
///
/// # Safety
///
/// `profile` must represent an unreleased owner returned by the RecoveryProfile constructor or retain.
#[export_name = "reml_std_parse_recovery_profile_retain_v1"]
pub unsafe extern "C" fn reml_parse_recovery_profile_retain(profile: *const c_void) {
    let _ = unsafe {
        registered_arc_retain::<RecoveryProfileHandle>(
            profile.cast_mut(),
            &RECOVERY_PROFILE_HANDLES,
        )
    };
}

/// Releases one shared ownership reference to the `RecoveryProfile`.
///
/// # Safety
///
/// `profile` must represent an unreleased owner returned by the RecoveryProfile constructor or retain.
#[export_name = "reml_std_parse_recovery_profile_release_v1"]
pub unsafe extern "C" fn reml_parse_recovery_profile_release(profile: *mut c_void) {
    let _ = unsafe {
        registered_arc_release::<RecoveryProfileHandle>(profile, &RECOVERY_PROFILE_HANDLES)
    };
}

/// Supplies a live limits handle with all five per-run overrides omitted.
#[export_name = "reml_std_parse_parse_limits_default"]
pub extern "C" fn reml_parse_parse_limits_default() -> *mut c_void {
    registered_arc_into_ptr(ParseLimitsHandle::default(), &PARSE_LIMITS_HANDLES)
}

#[export_name = "reml_std_parse_parse_limits_new"]
pub extern "C" fn reml_parse_parse_limits_new(
    max_input_bytes: i64,
    max_depth: i64,
    max_backtracks: i64,
    max_memo_entries: i64,
    max_ast_nodes: i64,
) -> *mut c_void {
    registered_arc_into_ptr(
        ParseLimitsHandle {
            values: Some([
                max_input_bytes,
                max_depth,
                max_backtracks,
                max_memo_entries,
                max_ast_nodes,
            ]),
        },
        &PARSE_LIMITS_HANDLES,
    )
}

/// Retains one shared ownership reference to the `ParseLimits`.
///
/// # Safety
///
/// `limits` must be a live owner returned by `new`, `default`, or `retain_v1`.
#[export_name = "reml_std_parse_parse_limits_retain_v1"]
pub unsafe extern "C" fn reml_parse_parse_limits_retain(limits: *const c_void) -> *mut c_void {
    if unsafe {
        registered_arc_retain::<ParseLimitsHandle>(limits.cast_mut(), &PARSE_LIMITS_HANDLES)
    } {
        limits as *mut c_void
    } else {
        std::ptr::null_mut()
    }
}

/// Releases one shared ownership reference to the `ParseLimits`.
///
/// # Safety
///
/// `limits` must represent an unreleased owner returned by `new`, `default`, or `retain_v1`.
#[export_name = "reml_std_parse_parse_limits_release_v1"]
pub unsafe extern "C" fn reml_parse_parse_limits_release(limits: *mut c_void) -> bool {
    unsafe { registered_arc_release::<ParseLimitsHandle>(limits, &PARSE_LIMITS_HANDLES) }
}
impl RecoveryProfileHandle {
    pub(super) fn extension(&self) -> Map<String, Value> {
        let mut recover = Map::new();
        recover.insert("mode".into(), Value::String(self.mode.clone()));
        recover.insert(
            "sync_tokens".into(),
            Value::Array(
                self.sync_tokens
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
        if let Some(limit) = self.max_diagnostics {
            recover.insert("max_diagnostics".into(), Value::from(limit as u64));
        }
        recover
    }

    #[cfg(test)]
    pub(super) fn sync_tokens(&self) -> &[String] {
        &self.sync_tokens
    }
}

impl ParseLimitsHandle {
    pub(super) fn extension(&self) -> Map<String, Value> {
        self.values.map_or_else(Map::new, |values| {
            reml_parse_plan::public_limits::TYPED_LIMIT_KEYS
                .into_iter()
                .zip(values)
                .map(|(key, value)| (key.into(), Value::from(value)))
                .collect()
        })
    }
}
