//! Default RunConfig, Arc ownership, extension application, and native builder.
use super::config_profiles::{parse_limits_arc_from_ptr, recovery_profile_arc_from_ptr};
use super::native_values::i64_from_value;
#[cfg(test)]
use super::usize_from_value;
use super::{
    bool_from_value, combinator, dec_ref, field_ptr, lex_profile_arc_from_ptr, reml_closure_new,
    reml_parse_run_config_t, reml_record_from, string_from_value,
};
use crate::run_config::{LeftRecursionStrategy, RunConfig};
use reml_parse_plan::public_limits::public_limit_key;
use serde_json::{Map, Value};
use std::{ffi::c_void, sync::OnceLock};

static RUN_CONFIG_DEFAULT: OnceLock<RunConfig> = OnceLock::new();

pub(super) fn clone_run_config(config: *const reml_parse_run_config_t) -> RunConfig {
    if config.is_null() {
        default_run_config().clone()
    } else {
        unsafe { (*(config as *const RunConfig)).clone() }
    }
}

pub(super) fn run_config_is_default(config: *const reml_parse_run_config_t) -> bool {
    std::ptr::eq(
        config,
        default_run_config() as *const RunConfig as *const reml_parse_run_config_t,
    )
}

#[cfg(test)]
pub(super) unsafe fn run_config_arc_from_ptr(
    config: *const reml_parse_run_config_t,
) -> Option<std::mem::ManuallyDrop<std::sync::Arc<RunConfig>>> {
    if config.is_null() || run_config_is_default(config) {
        return None;
    }
    Some(std::mem::ManuallyDrop::new(unsafe {
        std::sync::Arc::from_raw(config as *const RunConfig)
    }))
}

/// Borrows the default execution configuration.
pub(super) fn default_run_config() -> &'static RunConfig {
    RUN_CONFIG_DEFAULT.get_or_init(RunConfig::default)
}

/// Builds the JSON for the `lex` configuration extension from a payload.
fn build_lex_extension(payload: *mut c_void) -> Option<Map<String, Value>> {
    if payload.is_null() {
        return None;
    }
    let identifier_profile = string_from_value(field_ptr(payload, 0)).unwrap_or_default();
    if identifier_profile.is_empty() {
        return None;
    }
    let mut lex = Map::new();
    lex.insert(
        "identifier_profile".into(),
        Value::String(identifier_profile),
    );
    Some(lex)
}

/// Applies the RunConfig extension for the given key.
pub(super) fn apply_run_config_extension(config: &mut RunConfig, key: &str, payload: *mut c_void) {
    if let Some(limit_key) = key.strip_prefix("limits.") {
        apply_limit_extension(config, limit_key, payload);
        return;
    }
    match key {
        "lex" => {
            if let Some(lex) = build_lex_extension(payload) {
                config.extensions.insert("lex".into(), lex);
            }
        }
        "packrat" => {
            if let Some(enabled) = bool_from_value(payload) {
                config.packrat = enabled;
            }
        }
        "left_recursion" => {
            apply_left_recursion(config, payload);
        }
        "profile" => {
            if let Some(enabled) = bool_from_value(payload) {
                config.profile = enabled;
            }
        }
        _ => {}
    }
}

/// Creates a RunConfig builder record.
fn make_run_config_builder(finish_env: *mut c_void) -> *mut c_void {
    unsafe {
        let with_extension = reml_closure_new(
            finish_env,
            reml_parse_run_config_builder_with_extension as *mut c_void,
        );
        let finish = reml_closure_new(
            finish_env,
            reml_parse_run_config_builder_finish as *mut c_void,
        );
        // Record layout: ["finish", "with_extension"] (sorted by field name).
        let mut values = [finish, with_extension];
        let record = reml_record_from(values.len() as i64, values.as_mut_ptr());
        // The record retained both closures, so give up the local ownership acquired at creation.
        dec_ref(finish);
        dec_ref(with_extension);
        record
    }
}

/// Returns a reference to the default `RunConfig`.
///
/// # Notes
///
/// - The result is borrowed and does not require release.
#[export_name = "reml_std_parse_run_config_default"]
pub extern "C" fn reml_parse_run_config_default() -> *const reml_parse_run_config_t {
    default_run_config() as *const RunConfig as *const reml_parse_run_config_t
}

/// Retains one shared ownership reference to an owned `RunConfig`. The default singleton is immutable and needs no action.
///
/// # Safety
///
/// `config` must be a valid value returned by the default accessor, a modifier, the builder's finish operation, or retain.
#[export_name = "reml_std_parse_run_config_retain_v1"]
pub unsafe extern "C" fn reml_parse_run_config_retain(config: *mut reml_parse_run_config_t) {
    if !config.is_null() && !run_config_is_default(config) {
        unsafe { std::sync::Arc::increment_strong_count(config as *const RunConfig) };
    }
}

/// Releases one shared ownership reference to an owned `RunConfig`. Null and the default singleton are no-ops.
///
/// # Safety
///
/// For an owned value, `config` must represent an unreleased ownership reference.
#[export_name = "reml_std_parse_run_config_release_v1"]
pub unsafe extern "C" fn reml_parse_run_config_release(config: *mut reml_parse_run_config_t) {
    if !config.is_null() && !run_config_is_default(config) {
        unsafe { std::sync::Arc::decrement_strong_count(config as *const RunConfig) };
    }
}

#[export_name = "reml_std_parse_run_config_with_lex"]
pub extern "C" fn reml_parse_run_config_with_lex(
    config: *const reml_parse_run_config_t,
    profile: *const c_void,
) -> *mut reml_parse_run_config_t {
    let Some(profile) = (unsafe { lex_profile_arc_from_ptr(profile) }) else {
        return std::ptr::null_mut();
    };
    let space = profile.whitespace().map(|_| ());
    let parser_id = combinator::register_typed_lex_space(space);
    let mut config = clone_run_config(config);
    let mut lex = Map::new();
    lex.insert(
        "identifier_profile".into(),
        Value::String(profile.identifier_name().into()),
    );
    lex.insert("space_id".into(), Value::from(parser_id.as_u32()));
    config.extensions.insert("lex".into(), lex);
    std::sync::Arc::into_raw(std::sync::Arc::new(config)) as *mut reml_parse_run_config_t
}

#[export_name = "reml_std_parse_run_config_with_recovery"]
pub extern "C" fn reml_parse_run_config_with_recovery(
    config: *const reml_parse_run_config_t,
    profile: *const c_void,
) -> *mut reml_parse_run_config_t {
    let Some(profile) = (unsafe { recovery_profile_arc_from_ptr(profile) }) else {
        return std::ptr::null_mut();
    };
    let mut config = clone_run_config(config);
    let recover = profile.extension();
    config.extensions.insert("recover".into(), recover);
    std::sync::Arc::into_raw(std::sync::Arc::new(config)) as *mut reml_parse_run_config_t
}

#[export_name = "reml_std_parse_run_config_with_limits"]
pub extern "C" fn reml_parse_run_config_with_limits(
    config: *const reml_parse_run_config_t,
    limits: *const c_void,
) -> *mut reml_parse_run_config_t {
    let Some(limits) = (unsafe { parse_limits_arc_from_ptr(limits) }) else {
        return std::ptr::null_mut();
    };
    let mut config = clone_run_config(config);
    let payload = limits.extension();
    config.extensions.insert("typed_limits".into(), payload);
    std::sync::Arc::into_raw(std::sync::Arc::new(config)) as *mut reml_parse_run_config_t
}

/// Creates the initial RunConfig builder record.
///
/// # Notes
///
/// - The caller owns the result.
#[export_name = "reml_std_parse_run_config_builder"]
pub extern "C" fn reml_parse_run_config_builder() -> *mut c_void {
    make_run_config_builder(std::ptr::null_mut())
}

/// Adds an extension to the RunConfig builder.
///
/// # Notes
///
/// - `argv[0]` is the extension key, and `argv[1]` is the payload.
/// - Returns an empty builder if `argc < 2` or `argv` is null.
///
/// # Safety
///
/// - `argv` must point to a valid array with at least two elements.
/// - `argv[0]` and `argv[1]` must be valid inputs to `reml_call` and `reml_record_from`.
#[export_name = "reml_std_parse_run_config_builder_with_extension"]
pub unsafe extern "C" fn reml_parse_run_config_builder_with_extension(
    env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    if argc < 2 || argv.is_null() {
        return make_run_config_builder(std::ptr::null_mut());
    }
    let key = unsafe { *argv };
    let payload = unsafe { *argv.add(1) };
    let mut values = [key, payload, env];
    let env_record = unsafe { reml_record_from(values.len() as i64, values.as_mut_ptr()) };
    let builder = make_run_config_builder(env_record);
    // Both closures retained env_record, so release the local ownership acquired by the builder constructor.
    unsafe { dec_ref(env_record) };
    builder
}

/// Finalizes the RunConfig builder into a `RunConfig`.
///
/// # Notes
///
/// - Returns the default configuration if `env` is null.
/// - The result is a pointer to `RunConfig`.
#[export_name = "reml_std_parse_run_config_builder_finish"]
pub extern "C" fn reml_parse_run_config_builder_finish(
    env: *mut c_void,
    _argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    if env.is_null() {
        return reml_parse_run_config_default() as *mut c_void;
    }
    let mut config = RunConfig::default();
    let stack = collect_builder_extensions(env);
    for (key, payload) in stack.into_iter().rev() {
        apply_run_config_extension(&mut config, &key, payload);
    }
    std::sync::Arc::into_raw(std::sync::Arc::new(config)) as *mut c_void
}
fn apply_limit_extension(config: &mut RunConfig, limit_key: &str, payload: *mut c_void) {
    if let Some(key) = public_limit_key(limit_key) {
        let valid_int = !payload.is_null()
            && unsafe {
                super::reml_get_type_tag(payload) == super::REML_TAG_INT
                    && !crate::reml_boxed_int_is_unsigned(payload)
            };
        let value = valid_int.then(|| i64_from_value(payload)).flatten();
        config
            .extensions
            .entry("limits".into())
            .or_default()
            .insert(key.into(), value.map_or(Value::Null, Value::from));
    }
}

fn apply_left_recursion(config: &mut RunConfig, payload: *mut c_void) {
    if let Some(mode) = string_from_value(payload) {
        config.left_recursion = match mode.as_str() {
            "off" => LeftRecursionStrategy::Off,
            "on" => LeftRecursionStrategy::On,
            "auto" => LeftRecursionStrategy::Auto,
            _ => config.left_recursion,
        };
    }
}

fn collect_builder_extensions(env: *mut c_void) -> Vec<(String, *mut c_void)> {
    let mut stack = Vec::new();
    let mut current = env;
    loop {
        let key = string_from_value(field_ptr(current, 0)).unwrap_or_default();
        let payload = field_ptr(current, 1);
        stack.push((key, payload));
        let prev = field_ptr(current, 2);
        if prev.is_null() {
            break;
        }
        current = prev;
    }
    stack
}

pub(super) fn configured_limit(config: &RunConfig, key: &str) -> Option<usize> {
    config
        .extensions
        .get("typed_limits")
        .and_then(|limits| limits.get(key))
        .or_else(|| config.extensions.get("limits")?.get(key))
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

pub(super) fn recovery_enabled(config: &RunConfig) -> bool {
    config
        .extensions
        .get("recover")
        .and_then(|value| value.get("mode"))
        .and_then(Value::as_str)
        .is_some_and(|mode| mode.eq_ignore_ascii_case("collect"))
}

pub(super) fn ascii_whitespace_only(config: &RunConfig) -> bool {
    config
        .extensions
        .get("lex")
        .and_then(|lex| lex.get("profile").or_else(|| lex.get("identifier_profile")))
        .and_then(Value::as_str)
        .is_some_and(|profile| profile == "ascii-compat")
}

#[cfg(test)]
mod tests {
    use super::super::{box_string_from_str, reml_box_bool, reml_box_i64};
    use super::*;

    fn assert_config(a: &RunConfig, b: &RunConfig) {
        assert_eq!(a.extensions, b.extensions);
        assert_eq!(a.packrat, b.packrat);
        assert_eq!(a.profile, b.profile);
        assert_eq!(a.left_recursion, b.left_recursion);
    }

    #[test]
    fn extensions_preserve_invalid_limits_and_apply_the_last_builder_value() {
        let mut before = RunConfig::default();
        let mut current = RunConfig::default();
        for key in [
            "limits.max_input_bytes",
            "limits.max_steps",
            "limits.max_depth",
            "limits.max_backtracks",
            "limits.max_memo_entries",
            "limits.max_ast_nodes",
            "limits.max_diagnostics",
            "limits.max_expected_items",
            "limits.max_context_depth",
            "limits.max_recovery_scan",
            "limits.unknown",
            "unknown",
        ] {
            for value in [0, 42, -1] {
                let payload = unsafe { reml_box_i64(value) };
                before_apply_run_config_extension(&mut before, key, payload);
                apply_run_config_extension(&mut current, key, payload);
                if value < 0 {
                    if let Some(name) = key.strip_prefix("limits.").and_then(public_limit_key) {
                        assert_eq!(current.extensions["limits"][name], value);
                        current.extensions = before.extensions.clone();
                    }
                }
                assert_config(&before, &current);
                unsafe { dec_ref(payload) };
            }
            before_apply_run_config_extension(&mut before, key, std::ptr::null_mut());
            apply_run_config_extension(&mut current, key, std::ptr::null_mut());
            if let Some(name) = key.strip_prefix("limits.").and_then(public_limit_key) {
                assert!(current.extensions["limits"][name].is_null());
                current.extensions = before.extensions.clone();
            }
            assert_config(&before, &current);
        }
        for key in ["packrat", "profile"] {
            for enabled in [false, true] {
                let payload = unsafe { reml_box_bool(u8::from(enabled)) };
                before_apply_run_config_extension(&mut before, key, payload);
                apply_run_config_extension(&mut current, key, payload);
                assert_config(&before, &current);
                unsafe { dec_ref(payload) };
            }
            let payload = unsafe { reml_box_i64(1) };
            before_apply_run_config_extension(&mut before, key, payload);
            apply_run_config_extension(&mut current, key, payload);
            assert_config(&before, &current);
            unsafe { dec_ref(payload) };
        }
        for mode in ["off", "on", "auto", "unknown", ""] {
            let payload = box_string_from_str(mode).ptr();
            before_apply_run_config_extension(&mut before, "left_recursion", payload);
            apply_run_config_extension(&mut current, "left_recursion", payload);
            assert_config(&before, &current);
            unsafe { dec_ref(payload) };
        }
        let mut env = std::ptr::null_mut();
        for value in [7, 42, -1] {
            let key = box_string_from_str("limits.max_steps").ptr();
            let payload = unsafe { reml_box_i64(value) };
            let mut values = [key, payload, env];
            let next = unsafe { reml_record_from(3, values.as_mut_ptr()) };
            unsafe {
                dec_ref(key);
                dec_ref(payload);
                dec_ref(env);
            }
            env = next;
        }
        let before = before_reml_parse_run_config_builder_finish(env, 0, std::ptr::null_mut());
        let current = reml_parse_run_config_builder_finish(env, 0, std::ptr::null_mut());
        let a = unsafe { &*before.cast::<RunConfig>() };
        let b = unsafe { &*current.cast::<RunConfig>() };
        assert_eq!(a.extensions["limits"]["max_steps"], 42);
        assert_eq!(b.extensions["limits"]["max_steps"], -1);
        unsafe {
            reml_parse_run_config_release(before.cast());
            reml_parse_run_config_release(current.cast());
            dec_ref(env);
        }
    }
    /// Applies the RunConfig extension for the given key.
    fn before_apply_run_config_extension(config: &mut RunConfig, key: &str, payload: *mut c_void) {
        if let Some(limit_key) = key.strip_prefix("limits.") {
            if matches!(
                limit_key,
                "max_input_bytes"
                    | "max_steps"
                    | "max_depth"
                    | "max_backtracks"
                    | "max_memo_entries"
                    | "max_ast_nodes"
                    | "max_diagnostics"
                    | "max_expected_items"
                    | "max_context_depth"
                    | "max_recovery_scan"
            ) {
                if let Some(value) = usize_from_value(payload) {
                    config
                        .extensions
                        .entry("limits".into())
                        .or_default()
                        .insert(limit_key.into(), Value::from(value as u64));
                }
            }
            return;
        }
        match key {
            "lex" => {
                if let Some(lex) = build_lex_extension(payload) {
                    config.extensions.insert("lex".into(), lex);
                }
            }
            "packrat" => {
                if let Some(enabled) = bool_from_value(payload) {
                    config.packrat = enabled;
                }
            }
            "left_recursion" => {
                if let Some(mode) = string_from_value(payload) {
                    config.left_recursion = match mode.as_str() {
                        "off" => LeftRecursionStrategy::Off,
                        "on" => LeftRecursionStrategy::On,
                        "auto" => LeftRecursionStrategy::Auto,
                        _ => config.left_recursion,
                    };
                }
            }
            "profile" => {
                if let Some(enabled) = bool_from_value(payload) {
                    config.profile = enabled;
                }
            }
            _ => {}
        }
    }

    /// Finalizes the RunConfig builder into a `RunConfig`.
    ///
    /// # Notes
    ///
    /// - Returns the default configuration if `env` is null.
    /// - The result is a pointer to `RunConfig`.
    fn before_reml_parse_run_config_builder_finish(
        env: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        if env.is_null() {
            return reml_parse_run_config_default() as *mut c_void;
        }
        let mut config = RunConfig::default();
        let mut stack = Vec::new();
        let mut current = env;
        loop {
            let key = string_from_value(field_ptr(current, 0)).unwrap_or_default();
            let payload = field_ptr(current, 1);
            stack.push((key, payload));
            let prev = field_ptr(current, 2);
            if prev.is_null() {
                break;
            }
            current = prev;
        }
        for (key, payload) in stack.into_iter().rev() {
            before_apply_run_config_extension(&mut config, &key, payload);
        }
        std::sync::Arc::into_raw(std::sync::Arc::new(config)) as *mut c_void
    }
}
