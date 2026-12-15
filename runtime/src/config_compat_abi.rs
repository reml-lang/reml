//! Public configuration compatibility ABI, record conversions, and policy selection.
use super::{
    collections_set_into_ptr, config_bool_from_value, config_string_from_value,
    p50_errors_record_fields, reml_adt_new, reml_box_bool, reml_is_ctor_tag,
    reml_result_err_payload, reml_result_ok_payload, runtime_box_string,
    runtime_build_guard_diagnostic_payload, runtime_collect_ptr_list, runtime_owned_list,
    runtime_owned_record, runtime_set_values, runtime_string_from_abi,
};
use std::{collections::BTreeSet, ffi::c_void, sync::Arc};

fn runtime_config_format_from_public(value: *mut c_void) -> Option<crate::config::ConfigFormat> {
    if value.is_null() {
        return None;
    }
    if unsafe { reml_is_ctor_tag(value, 0) } {
        Some(crate::config::ConfigFormat::Json)
    } else if unsafe { reml_is_ctor_tag(value, 1) } {
        Some(crate::config::ConfigFormat::Toml)
    } else {
        None
    }
}

fn runtime_stage_from_public(value: *mut c_void) -> Option<crate::stage::StageId> {
    if value.is_null() {
        return None;
    }
    (0..=2)
        .find(|tag| unsafe { reml_is_ctor_tag(value, *tag as i32) })
        .and_then(|tag| crate::stage::StageId::from_public_tag(tag).ok())
}

unsafe fn runtime_config_string_list(values: &[String]) -> *mut c_void {
    let values = values
        .iter()
        .map(|value| unsafe { runtime_box_string(value) })
        .collect::<Vec<_>>();
    unsafe { runtime_owned_list(values) }
}

unsafe fn runtime_config_comment_pairs(values: &[crate::config::CommentPair]) -> *mut c_void {
    let values = values
        .iter()
        .map(|pair| unsafe {
            runtime_owned_record(vec![
                runtime_box_string(&pair.start),
                runtime_box_string(&pair.end),
                reml_box_bool(if pair.nested { 1 } else { 0 }),
            ])
        })
        .collect::<Vec<_>>();
    unsafe { runtime_owned_list(values) }
}

unsafe fn runtime_config_trivia_profile(
    profile: &crate::config::ConfigTriviaProfile,
) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            runtime_config_string_list(&profile.line),
            runtime_config_comment_pairs(&profile.block),
            reml_box_bool(if profile.shebang { 1 } else { 0 }),
            reml_box_bool(if profile.hash_inline { 1 } else { 0 }),
            profile
                .doc_comment
                .as_deref()
                .map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
        ])
    }
}

unsafe fn runtime_config_compatibility_value(
    compatibility: &crate::config::ConfigCompatibility,
) -> *mut c_void {
    let trailing_comma = compatibility.trailing_comma as i32;
    let unquoted_key = compatibility.unquoted_key as i32;
    let duplicate_key = compatibility.duplicate_key as i32;
    let number = compatibility.number as i32;
    let guards = compatibility
        .feature_guard
        .iter()
        .map(|guard| unsafe { runtime_box_string(guard) })
        .collect::<Vec<_>>();
    unsafe {
        runtime_owned_record(vec![
            runtime_config_trivia_profile(&compatibility.trivia),
            reml_adt_new(trailing_comma, std::ptr::null_mut()),
            reml_adt_new(unquoted_key, std::ptr::null_mut()),
            reml_adt_new(duplicate_key, std::ptr::null_mut()),
            reml_adt_new(number, std::ptr::null_mut()),
            collections_set_into_ptr(guards, false),
        ])
    }
}

unsafe fn runtime_config_enum_tag(value: *mut c_void, maximum: i32) -> Option<i32> {
    if value.is_null() {
        return None;
    }
    (0..=maximum).find(|tag| unsafe { reml_is_ctor_tag(value, *tag) })
}

unsafe fn runtime_config_trivia_from_value(
    value: *mut c_void,
) -> Option<crate::config::ConfigTriviaProfile> {
    let fields = unsafe { p50_errors_record_fields(value, 5) }?;
    let line = unsafe { config_line_comments_from_value(fields[0]) }?;
    let block = unsafe { config_block_comments_from_value(fields[1]) }?;
    Some(crate::config::ConfigTriviaProfile {
        line,
        block,
        shebang: unsafe { config_bool_from_value(fields[2]) }.ok()?,
        hash_inline: unsafe { config_bool_from_value(fields[3]) }.ok()?,
        doc_comment: unsafe { config_string_from_value(fields[4]) }.ok()?,
    })
}

unsafe fn runtime_config_compatibility_from_value(
    value: *mut c_void,
) -> Option<crate::config::ConfigCompatibility> {
    let fields = unsafe { p50_errors_record_fields(value, 6) }?;
    let trailing_comma = unsafe { config_trailing_comma_from_value(fields[1]) }?;
    let unquoted_key = unsafe { config_unquoted_key_from_value(fields[2]) }?;
    let duplicate_key = unsafe { config_duplicate_key_from_value(fields[3]) }?;
    let number = unsafe { config_number_from_value(fields[4]) }?;
    let feature_guard = unsafe { config_feature_guards_from_value(fields[5]) }?;
    Some(crate::config::ConfigCompatibility {
        trivia: unsafe { runtime_config_trivia_from_value(fields[0]) }?,
        trailing_comma,
        unquoted_key,
        duplicate_key,
        number,
        feature_guard,
    })
}

unsafe fn runtime_config_layer_from_value(
    value: *mut c_void,
    format: crate::config::ConfigFormat,
    stage: crate::stage::StageId,
) -> Option<crate::config::CompatibilityLayer> {
    let fields = unsafe { p50_errors_record_fields(value, 2) }?;
    let values = unsafe { p50_errors_record_fields(fields[0], 6) }?;
    macro_rules! optional {
        ($index:expr, $decode:ident) => {
            if values[$index].is_null() {
                None
            } else {
                Some(unsafe { $decode(values[$index]) }?)
            }
        };
    }
    Some(crate::config::CompatibilityLayer::from_overrides(
        crate::config::compatibility_profile_for_stage(format, stage),
        unsafe { config_string_from_value(fields[1]) }.ok()?,
        crate::config::ConfigCompatibilityOverrides {
            trivia: optional!(0, runtime_config_trivia_from_value),
            trailing_comma: optional!(1, config_trailing_comma_from_value),
            unquoted_key: optional!(2, config_unquoted_key_from_value),
            duplicate_key: optional!(3, config_duplicate_key_from_value),
            number: optional!(4, config_number_from_value),
            feature_guard: optional!(5, config_feature_guards_from_value),
        },
    ))
}

unsafe fn runtime_resolve_compat_options_from_value(
    value: *mut c_void,
) -> Option<crate::config::ResolveCompatOptions> {
    let fields = unsafe { p50_errors_record_fields(value, 5) }?;
    let format = runtime_config_format_from_public(fields[0])?;
    let stage = runtime_stage_from_public(fields[1])?;
    Some(crate::config::ResolveCompatOptions {
        format,
        stage,
        cli: unsafe { config_optional_layer_from_value(fields[2], format, stage) }?,
        env: unsafe { config_optional_layer_from_value(fields[3], format, stage) }?,
        manifest: unsafe { config_optional_layer_from_value(fields[4], format, stage) }?,
    })
}

unsafe fn runtime_resolved_compatibility_value(
    resolved: &crate::config::ResolvedConfigCompatibility,
) -> *mut c_void {
    let format = config_format_public_tag(resolved.format);
    let source = config_source_public_tag(resolved.public_source());
    unsafe {
        runtime_owned_record(vec![
            reml_adt_new(format, std::ptr::null_mut()),
            reml_adt_new(source, std::ptr::null_mut()),
            resolved
                .profile_label
                .as_deref()
                .map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
            runtime_config_compatibility_value(&resolved.compatibility),
            runtime_owned_record(
                [
                    resolved.sources.trivia,
                    resolved.sources.trailing_comma,
                    resolved.sources.unquoted_key,
                    resolved.sources.duplicate_key,
                    resolved.sources.number,
                    resolved.sources.feature_guard,
                    resolved.sources.profile_label,
                ]
                .into_iter()
                .map(|source| {
                    reml_adt_new(
                        config_source_public_tag(source.into()),
                        std::ptr::null_mut(),
                    )
                })
                .collect(),
            ),
        ])
    }
}

#[export_name = "reml_std_system_config_config_compatibility_default"]
pub extern "C" fn reml_runtime_config_compatibility_default() -> *mut c_void {
    unsafe { runtime_config_compatibility_value(&crate::config::ConfigCompatibility::default()) }
}

#[export_name = "reml_std_system_config_config_compatibility_stable"]
pub extern "C" fn reml_runtime_config_compatibility_stable(format: *mut c_void) -> *mut c_void {
    let Some(format) = runtime_config_format_from_public(format) else {
        return std::ptr::null_mut();
    };
    let compatibility =
        crate::config::compatibility_profile_for_stage(format, crate::stage::StageId::Stable);
    unsafe { runtime_config_compatibility_value(&compatibility) }
}

#[export_name = "reml_std_system_config_resolve_compat"]
pub extern "C" fn reml_runtime_config_resolve_compat(options: *mut c_void) -> *mut c_void {
    let Some(options) = (unsafe { runtime_resolve_compat_options_from_value(options) }) else {
        return std::ptr::null_mut();
    };
    let resolved = crate::config::resolve_compat(options);
    unsafe { runtime_resolved_compatibility_value(&resolved) }
}

#[export_name = "reml_std_system_config_with_compat"]
pub extern "C" fn reml_runtime_config_with_compat(
    config: *mut c_void,
    compatibility: *mut c_void,
) -> *mut c_void {
    if config.is_null() {
        return std::ptr::null_mut();
    }
    let Some(compatibility) = (unsafe { runtime_config_compatibility_from_value(compatibility) })
    else {
        return std::ptr::null_mut();
    };
    let config = unsafe { &*(config as *const crate::run_config::RunConfig) };
    Arc::into_raw(Arc::new(crate::run_config::with_compat(
        config,
        compatibility,
    )))
    .cast_mut()
    .cast()
}

#[export_name = "reml_std_system_config_compatibility_profile_for_stage"]
pub extern "C" fn reml_runtime_config_compatibility_profile_for_stage(
    format: *mut c_void,
    stage: *mut c_void,
) -> *mut c_void {
    let Some(format) = runtime_config_format_from_public(format) else {
        return std::ptr::null_mut();
    };
    let Some(stage) = runtime_stage_from_public(stage) else {
        return std::ptr::null_mut();
    };
    let compatibility = crate::config::compatibility_profile_for_stage(format, stage);
    unsafe { runtime_config_compatibility_value(&compatibility) }
}

#[export_name = "reml_std_system_config_compatibility_profile"]
pub extern "C" fn reml_runtime_config_compatibility_profile(
    name: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let name = unsafe { runtime_string_from_abi(name) };
    match crate::config::compatibility_profile(&name) {
        Ok(compatibility) => unsafe {
            reml_result_ok_payload(runtime_config_compatibility_value(&compatibility))
        },
        Err(error) => {
            let diagnostic = config_profile_diagnostic(error.requested());
            unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
        }
    }
}
unsafe fn config_trailing_comma_from_value(
    value: *mut c_void,
) -> Option<crate::config::TrailingCommaMode> {
    Some(match unsafe { runtime_config_enum_tag(value, 3) }? {
        0 => crate::config::TrailingCommaMode::Forbid,
        1 => crate::config::TrailingCommaMode::Arrays,
        2 => crate::config::TrailingCommaMode::Objects,
        3 => crate::config::TrailingCommaMode::ArraysAndObjects,
        _ => unreachable!(),
    })
}

unsafe fn config_unquoted_key_from_value(value: *mut c_void) -> Option<crate::config::KeyPolicy> {
    Some(match unsafe { runtime_config_enum_tag(value, 2) }? {
        0 => crate::config::KeyPolicy::Forbid,
        1 => crate::config::KeyPolicy::AllowAlpha,
        2 => crate::config::KeyPolicy::AllowAlphaNumeric,
        _ => unreachable!(),
    })
}

unsafe fn config_duplicate_key_from_value(
    value: *mut c_void,
) -> Option<crate::config::DuplicateKeyPolicy> {
    Some(match unsafe { runtime_config_enum_tag(value, 2) }? {
        0 => crate::config::DuplicateKeyPolicy::Error,
        1 => crate::config::DuplicateKeyPolicy::LastWriteWins,
        2 => crate::config::DuplicateKeyPolicy::CollectAll,
        _ => unreachable!(),
    })
}

unsafe fn config_number_from_value(
    value: *mut c_void,
) -> Option<crate::config::NumberCompatibility> {
    Some(match unsafe { runtime_config_enum_tag(value, 2) }? {
        0 => crate::config::NumberCompatibility::Strict,
        1 => crate::config::NumberCompatibility::AllowLeadingPlus,
        2 => crate::config::NumberCompatibility::AllowHexFloat,
        _ => unreachable!(),
    })
}

unsafe fn config_feature_guards_from_value(value: *mut c_void) -> Option<BTreeSet<String>> {
    unsafe { runtime_set_values(value) }?
        .iter()
        .map(|value| unsafe { config_string_from_value(*value) }.ok().flatten())
        .collect::<Option<BTreeSet<_>>>()
}

unsafe fn config_line_comments_from_value(value: *mut c_void) -> Option<Vec<String>> {
    unsafe { runtime_collect_ptr_list(value) }
        .into_iter()
        .map(|value| unsafe { config_string_from_value(value) }.ok().flatten())
        .collect::<Option<Vec<_>>>()
}

unsafe fn config_block_comments_from_value(
    value: *mut c_void,
) -> Option<Vec<crate::config::CommentPair>> {
    unsafe { runtime_collect_ptr_list(value) }
        .into_iter()
        .map(|value| {
            let pair = unsafe { p50_errors_record_fields(value, 3) }?;
            Some(crate::config::CommentPair::new(
                unsafe { config_string_from_value(pair[0]) }
                    .ok()
                    .flatten()?,
                unsafe { config_string_from_value(pair[1]) }
                    .ok()
                    .flatten()?,
                unsafe { config_bool_from_value(pair[2]) }.ok()?,
            ))
        })
        .collect::<Option<Vec<_>>>()
}

unsafe fn config_optional_layer_from_value(
    value: *mut c_void,
    format: crate::config::ConfigFormat,
    stage: crate::stage::StageId,
) -> Option<Option<crate::config::CompatibilityLayer>> {
    if value.is_null() {
        Some(None)
    } else {
        unsafe { runtime_config_layer_from_value(value, format, stage) }.map(Some)
    }
}

fn config_format_public_tag(value: crate::config::ConfigFormat) -> i32 {
    match value {
        crate::config::ConfigFormat::Json => 0,
        crate::config::ConfigFormat::Toml => 1,
    }
}

fn config_source_public_tag(value: crate::config::ConfigSource) -> i32 {
    match value {
        crate::config::ConfigSource::Cli => 0,
        crate::config::ConfigSource::Env => 1,
        crate::config::ConfigSource::Manifest => 2,
        crate::config::ConfigSource::Default => 3,
    }
}

fn config_profile_diagnostic(requested: &str) -> crate::prelude::ensure::GuardDiagnostic {
    crate::prelude::ensure::GuardDiagnostic {
        code: "config.compatibility_profile.unknown",
        domain: "config",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message: format!("unknown compatibility profile: {}", requested),
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    }
}

#[cfg(test)]
mod config_compat_boundary_tests {
    use super::*;
    use crate::config::{
        CommentPair, ConfigCompatibility, DuplicateKeyPolicy, KeyPolicy, NumberCompatibility,
        TrailingCommaMode,
    };
    use crate::dec_ref;

    #[test]
    fn config_compat_record_borrows_trivia_and_policy_and_builds_independent_owners() {
        let mut compatibility = ConfigCompatibility::default();
        compatibility.trivia.line = vec!["//".into(), "#".into()];
        compatibility.trivia.block = vec![CommentPair::new("/*", "*/", true)];
        compatibility.trivia.shebang = true;
        compatibility.trivia.hash_inline = true;
        compatibility.trivia.doc_comment = Some("///".into());
        compatibility.feature_guard = BTreeSet::from(["z".into(), "a".into()]);
        compatibility.trailing_comma = TrailingCommaMode::ArraysAndObjects;
        compatibility.unquoted_key = KeyPolicy::AllowAlphaNumeric;
        compatibility.duplicate_key = DuplicateKeyPolicy::CollectAll;
        compatibility.number = NumberCompatibility::AllowHexFloat;
        let first = unsafe { runtime_config_compatibility_value(&compatibility) };
        let decoded = unsafe { runtime_config_compatibility_from_value(first) }.unwrap();
        assert_eq!(decoded, compatibility);
        let second = unsafe { runtime_config_compatibility_value(&decoded) };
        assert_ne!(first, second);
        unsafe { dec_ref(first) };
        assert_eq!(
            unsafe { runtime_config_compatibility_from_value(second) }.unwrap(),
            compatibility
        );
        unsafe { dec_ref(second) };
    }

    #[test]
    fn config_compat_tag_rejects_null_and_unknown_values_and_keeps_boundary_values() {
        for maximum in [2, 3] {
            assert_eq!(
                unsafe { runtime_config_enum_tag(std::ptr::null_mut(), maximum) },
                None
            );
            for tag in [-1, 0, maximum, maximum + 1] {
                let value = unsafe { reml_adt_new(tag, std::ptr::null_mut()) };
                let expected = if (0..=maximum).contains(&tag) {
                    Some(tag)
                } else {
                    None
                };
                assert_eq!(unsafe { runtime_config_enum_tag(value, maximum) }, expected);
                unsafe { dec_ref(value) };
            }
        }
        assert!(unsafe { runtime_config_compatibility_from_value(std::ptr::null_mut()) }.is_none());
        assert!(
            unsafe { runtime_resolve_compat_options_from_value(std::ptr::null_mut()) }.is_none()
        );
    }
}
