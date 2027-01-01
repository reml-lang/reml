use super::{
    configured_limit, lex_profile_arc_from_ptr, recovery_profile_arc_from_ptr, reml_adt_new,
    reml_adt_t, reml_get_type_tag, reml_parse_eof, reml_parse_identifier_profile_ascii_compat,
    reml_parse_identifier_profile_unicode, reml_parse_lex_profile_new,
    reml_parse_lex_profile_release, reml_parse_lex_profile_retain, reml_parse_parse_limits_new,
    reml_parse_parse_limits_release, reml_parse_parse_limits_retain, reml_parse_parser_release,
    reml_parse_recovery_mode_collect, reml_parse_recovery_mode_fail_fast,
    reml_parse_recovery_profile_new, reml_parse_recovery_profile_release,
    reml_parse_recovery_profile_retain, reml_parse_recovery_profile_with_sync_token,
    reml_parse_run_config_default, reml_parse_run_config_release, reml_parse_run_config_retain,
    reml_parse_run_config_with_lex, reml_parse_run_config_with_limits,
    reml_parse_run_config_with_recovery, reml_string_t, run_config_arc_from_ptr, REML_TAG_ADT,
};
use crate::run_config::RunConfig;

#[test]
fn typed_negative_limit_preserves_the_field_for_runner_validation() {
    let limits = reml_parse_parse_limits_new(-1, 2, 3, 4, 5);
    let config = reml_parse_run_config_with_limits(std::ptr::null(), limits);
    assert!(!config.is_null());
    let config_ref = unsafe { &*(config as *const RunConfig) };
    let failure = crate::parse::ffi::runtime_plan_execution::execution_limits(config_ref)
        .configuration_failure()
        .unwrap();
    let error = &failure.diagnostics[0];
    assert_eq!(error.code, "parse.plan.resource_limit_invalid");
    assert_eq!(error.extensions["limit"]["resource"], "max_input_bytes");
    assert_eq!(error.extensions["limit"]["supplied"], -1);
    assert!(unsafe { reml_parse_parse_limits_release(limits) });
    unsafe { reml_parse_run_config_release(config) };
}

#[test]
fn typed_parse_limits_snapshot_all_five_bounds_into_run_config() {
    let limits = reml_parse_parse_limits_new(1, 0, 2, 3, 4);
    assert!(!limits.is_null());
    let config = reml_parse_run_config_with_limits(std::ptr::null(), limits);
    assert!(!config.is_null());
    let config_ref = unsafe { &*(config as *const RunConfig) };

    assert_eq!(configured_limit(config_ref, "max_input_bytes"), Some(1));
    assert_eq!(configured_limit(config_ref, "max_depth"), Some(0));
    assert_eq!(configured_limit(config_ref, "max_backtracks"), Some(2));
    assert_eq!(configured_limit(config_ref, "max_memo_entries"), Some(3));
    assert_eq!(configured_limit(config_ref, "max_ast_nodes"), Some(4));

    assert!(unsafe { reml_parse_parse_limits_release(limits) });
    assert!(!unsafe { reml_parse_parse_limits_release(limits) });
    assert!(unsafe { reml_parse_parse_limits_retain(limits) }.is_null());
    unsafe { reml_parse_run_config_release(config) };
}

#[test]
fn typed_parse_limits_preserve_shared_ownership_until_last_release() {
    let limits = reml_parse_parse_limits_new(1, 2, 3, 4, 5);
    assert!(!limits.is_null());
    let retained = unsafe { reml_parse_parse_limits_retain(limits) };
    assert_eq!(retained, limits);
    assert!(unsafe { reml_parse_parse_limits_release(retained) });

    let config = reml_parse_run_config_with_limits(std::ptr::null(), limits);
    assert!(
        !config.is_null(),
        "release後も元ownerが有効でなければならない"
    );
    assert!(unsafe { reml_parse_parse_limits_release(limits) });
    unsafe { reml_parse_run_config_release(config) };

    assert!(unsafe { reml_parse_parse_limits_retain(std::ptr::null()) }.is_null());
    assert!(!unsafe { reml_parse_parse_limits_release(std::ptr::null_mut()) });
}

#[test]
fn recovery_mode_uses_closed_sum_tags_and_rejects_unknown_constructors() {
    let fail_fast = reml_parse_recovery_mode_fail_fast();
    let collect = reml_parse_recovery_mode_collect();
    let unknown = unsafe { reml_adt_new(99, std::ptr::null_mut()) };

    for value in [fail_fast, collect, unknown] {
        assert_eq!(unsafe { reml_get_type_tag(value) }, REML_TAG_ADT);
    }
    assert_eq!(unsafe { (*(fail_fast as *const reml_adt_t)).tag }, 0);
    assert_eq!(unsafe { (*(collect as *const reml_adt_t)).tag }, 1);
    assert!(reml_parse_recovery_profile_new(unknown, 4).is_null());
    assert!(reml_parse_recovery_profile_new(collect, -1).is_null());

    unsafe {
        super::dec_ref(fail_fast);
        super::dec_ref(collect);
        super::dec_ref(unknown);
    }
}

#[test]
fn recovery_profile_retains_shared_owners_across_persistent_updates() {
    let mode = reml_parse_recovery_mode_collect();
    let profile = reml_parse_recovery_profile_new(mode, 3);
    assert!(!profile.is_null());

    let borrowed = unsafe { recovery_profile_arc_from_ptr(profile) }.expect("profile owner");
    assert_eq!(std::sync::Arc::strong_count(&borrowed), 2);
    drop(borrowed);
    unsafe { reml_parse_recovery_profile_retain(profile) };
    let borrowed = unsafe { recovery_profile_arc_from_ptr(profile) }.expect("retained owner");
    assert_eq!(std::sync::Arc::strong_count(&borrowed), 3);
    drop(borrowed);
    unsafe { reml_parse_recovery_profile_release(profile) };

    let token_text = ";";
    let token = reml_string_t {
        data: token_text.as_ptr(),
        length: token_text.len() as i64,
    };
    let next = reml_parse_recovery_profile_with_sync_token(profile, token);
    assert!(!next.is_null());
    let duplicate = reml_parse_recovery_profile_with_sync_token(next, token);
    assert!(!duplicate.is_null());
    let original = unsafe { recovery_profile_arc_from_ptr(profile) }.expect("original profile");
    let updated = unsafe { recovery_profile_arc_from_ptr(next) }.expect("updated profile");
    let deduplicated =
        unsafe { recovery_profile_arc_from_ptr(duplicate) }.expect("deduplicated profile");
    assert!(original.sync_tokens().is_empty());
    assert_eq!(updated.sync_tokens(), [";"]);
    assert_eq!(deduplicated.sync_tokens(), [";"]);
    drop(original);
    drop(updated);
    drop(deduplicated);

    let config = reml_parse_run_config_with_recovery(std::ptr::null(), profile);
    assert!(!config.is_null());
    let config_ref = unsafe { &*(config as *const RunConfig) };
    assert_eq!(
        config_ref.extensions["recover"]["mode"].as_str(),
        Some("collect")
    );
    assert_eq!(
        config_ref.extensions["recover"]["max_diagnostics"].as_u64(),
        Some(3)
    );
    assert!(unsafe { recovery_profile_arc_from_ptr(mode) }.is_none());
    assert!(reml_parse_recovery_profile_with_sync_token(mode, token).is_null());
    assert!(reml_parse_run_config_with_recovery(std::ptr::null(), mode).is_null());

    unsafe {
        reml_parse_recovery_profile_release(duplicate);
        reml_parse_recovery_profile_release(next);
        reml_parse_recovery_profile_release(profile);
        super::dec_ref(mode);
        reml_parse_run_config_release(config);
    }
    assert!(unsafe { recovery_profile_arc_from_ptr(profile) }.is_none());
    assert!(reml_parse_recovery_profile_with_sync_token(profile, token).is_null());
    assert!(reml_parse_run_config_with_recovery(std::ptr::null(), profile).is_null());
    unsafe {
        reml_parse_recovery_profile_retain(profile);
        reml_parse_recovery_profile_release(profile);
        reml_parse_recovery_profile_retain(std::ptr::null());
        reml_parse_recovery_profile_release(std::ptr::null_mut());
    }
}

#[test]
fn identifier_profile_is_a_boxed_value_and_lex_profile_shares_parser_ownership() {
    let unicode = reml_parse_identifier_profile_unicode();
    let unicode_again = reml_parse_identifier_profile_unicode();
    let ascii = reml_parse_identifier_profile_ascii_compat();
    let value = |profile| unsafe { crate::reml_unbox_i64(profile) };
    assert_eq!(value(unicode), value(unicode_again));
    assert_ne!(value(unicode), value(ascii));

    let whitespace = reml_parse_eof();
    let profile = reml_parse_lex_profile_new(whitespace, unicode);
    assert!(!profile.is_null());
    assert!(reml_parse_lex_profile_new(whitespace, std::ptr::null_mut()).is_null());
    let bogus = unsafe { crate::reml_box_i64(7) };
    assert!(reml_parse_lex_profile_new(whitespace, bogus).is_null());
    for identifier in [unicode, unicode_again, ascii, bogus] {
        unsafe { super::dec_ref(identifier) };
    }

    let borrowed = unsafe { lex_profile_arc_from_ptr(profile) }.expect("profile owner");
    assert_eq!(borrowed.owner_count(), 1);
    unsafe { reml_parse_lex_profile_retain(profile) };
    let borrowed = unsafe { lex_profile_arc_from_ptr(profile) }.expect("retained owner");
    assert_eq!(borrowed.owner_count(), 2);
    unsafe { reml_parse_lex_profile_release(profile) };

    reml_parse_parser_release(whitespace);
    let config = reml_parse_run_config_with_lex(std::ptr::null(), profile);
    assert!(!config.is_null(), "profileがnested parserを生存させる");
    let config_ref = unsafe { &*(config as *const RunConfig) };
    assert_eq!(
        config_ref.extensions["lex"]["identifier_profile"].as_str(),
        Some("unicode")
    );

    unsafe {
        reml_parse_lex_profile_release(profile);
        reml_parse_lex_profile_retain(std::ptr::null_mut());
        reml_parse_lex_profile_release(std::ptr::null_mut());
        reml_parse_run_config_release(config);
    }
}

#[test]
fn run_config_handles_static_default_and_owned_modifiers_in_one_lifecycle() {
    let default = reml_parse_run_config_default().cast_mut();
    unsafe {
        reml_parse_run_config_retain(default);
        reml_parse_run_config_release(default);
    }

    let mode = reml_parse_recovery_mode_fail_fast();
    let recovery = reml_parse_recovery_profile_new(mode, 1);
    let config = reml_parse_run_config_with_recovery(default, recovery);
    assert!(!config.is_null());
    let borrowed = unsafe { run_config_arc_from_ptr(config) }.expect("owned config");
    assert_eq!(std::sync::Arc::strong_count(&borrowed), 1);
    unsafe { reml_parse_run_config_retain(config) };
    let borrowed = unsafe { run_config_arc_from_ptr(config) }.expect("retained config");
    assert_eq!(std::sync::Arc::strong_count(&borrowed), 2);
    unsafe {
        reml_parse_run_config_release(config);
        reml_parse_run_config_release(config);
        reml_parse_run_config_retain(std::ptr::null_mut());
        reml_parse_run_config_release(std::ptr::null_mut());
        reml_parse_recovery_profile_release(recovery);
        super::dec_ref(mode);
    }
}
