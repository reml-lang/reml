//! Tests configuration results, rejection, and ownership.
use super::*;

pub(super) fn run_config_builder_stores_limit_extension_in_shared_plan_budget() {
    let mut config = RunConfig::default();
    let value = unsafe { super::super::reml_box_i64(42) };
    super::super::apply_run_config_extension(&mut config, "limits.max_steps", value);
    assert_eq!(
        super::super::configured_limit(&config, "max_steps"),
        Some(42)
    );
    unsafe { dec_ref(value) };
}

pub(super) fn run_config_builder_borrows_input_and_returns_independent_snapshot() {
    let base = reml_parse_run_config_builder();
    assert!(!base.is_null());
    let with_extension = field_ptr(base, 1);
    let key = box_string_from_str("limits.max_steps").ptr();
    let value = unsafe { super::super::reml_box_i64(42) };
    let mut args = [key, value];
    let configured = unsafe { reml_call(with_extension, 2, args.as_mut_ptr()) };
    assert!(!configured.is_null());

    let finish = field_ptr(configured, 0);
    let config =
        unsafe { reml_call(finish, 0, std::ptr::null_mut()) } as *mut reml_parse_run_config_t;
    let config_ref = unsafe { &*(config as *const RunConfig) };
    assert_eq!(configured_limit(config_ref, "max_steps"), Some(42));

    let base_finish = field_ptr(base, 0);
    let base_config =
        unsafe { reml_call(base_finish, 0, std::ptr::null_mut()) } as *mut reml_parse_run_config_t;
    assert!(run_config_is_default(base_config));

    unsafe {
        reml_parse_run_config_release(config);
        dec_ref(configured);
        dec_ref(base);
        dec_ref(key);
        dec_ref(value);
    }
}
