//! Tests parsing route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn official_parse_resolves_to_versioned_symbols_outside_generated_core_routes() {
    for (path, symbol) in [
        (
            "official.parse.tooling.concrete_tree",
            "reml_official_parse_tooling_concrete_tree_v1",
        ),
        (
            "official.parse.tooling.diagnostics",
            "reml_official_parse_tooling_diagnostics_v1",
        ),
        (
            "official.parse.tooling.encode_publish_diagnostics",
            "reml_official_parse_tooling_encode_publish_diagnostics_v1",
        ),
        (
            "official.parse.tooling.parse_document",
            "reml_official_parse_tooling_parse_document_v1",
        ),
        (
            "official.parse.tooling.source_map",
            "reml_official_parse_tooling_source_map_v1",
        ),
        (
            "official.parse.tooling.update",
            "reml_official_parse_tooling_update_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}

#[test]
fn recursive_parser_constructor_resolves_to_a_direct_native_symbol() {
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.parse.recursive")),
        Some("reml_std_parse_recursive")
    );
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path(
            "std.parse.identifier_profile.unicode"
        )),
        Some("reml_std_parse_identifier_profile_unicode")
    );
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.parse.located")),
        Some("reml_std_parse_located")
    );
}

#[test]
fn parse_routes_classify_84_direct_and_131_custom() {
    assert_eq!(generated_v3_parse::ROUTES.len(), 215);
    assert_eq!(
        generated_v3_parse::ROUTES
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        84
    );
    assert_eq!(
        generated_v3_parse::ROUTES
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        131
    );
    assert_eq!(
        generated_v3_parse::ROUTES
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        0
    );
    assert_eq!(PARSE_CUSTOM_HANDLERS.len(), 119);
    assert_eq!(PARSE_CUSTOM_EXPLICIT_HANDLERS.len(), 12);
    assert_eq!(PARSE_CUSTOM_EXPLICIT_PATHS.len(), 12);
    for (path, symbol) in [
        (
            "std.parse.stream.config_v2",
            "reml_std_parse_stream_config_v2",
        ),
        (
            "std.parse.stream.with_lex",
            "reml_std_parse_stream_with_lex",
        ),
        (
            "std.parse.stream.run_stream_v2",
            "reml_std_parse_stream_run_v2_session",
        ),
        ("std.parse.stream.rest_v2", "reml_std_parse_stream_rest_v2"),
        (
            "std.parse.stream.received_bytes_v2",
            "reml_std_parse_stream_received_bytes_checked_v2",
        ),
        (
            "std.parse.stream.reclaimed_bytes_v2",
            "reml_std_parse_stream_reclaimed_bytes_checked_v2",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for route in generated_v3_parse::ROUTES {
        let id = StdApiId(route.id);
        match route.route {
            "direct_native" => assert_eq!(resolve_direct_symbol(id), route.symbol),
            "custom_llvm" => assert!(resolve(id).is_some(), "{}", route.canonical_path),
            "unsupported" => {
                assert!(resolve(id).is_none(), "{}", route.canonical_path);
                assert!(
                    resolve_direct_symbol(id).is_none(),
                    "{}",
                    route.canonical_path
                );
            }
            other => panic!("unexpected parse route: {other}"),
        }
    }
    assert_eq!(
        resolve(StdApiId::from_canonical_path("std.parse.satisfy")),
        Some(BuiltinCallKind::LexSatisfy)
    );
}

#[test]
fn path_direct_routes_resolve_from_generated_projection_and_canonical_lexical_owner() {
    for (path, expected) in [
        ("std.path.path", Some("reml_std_path_path")),
        ("std.path.NATIVE", Some("reml_std_path_native")),
        ("std.path.POSIX", Some("reml_std_path_posix")),
        ("std.path.WINDOWS", Some("reml_std_path_windows")),
        ("std.path.from_string", Some("reml_std_path_from_string")),
        ("std.path.to_string", Some("reml_std_path_to_string")),
        (
            "std.path.normalize_path_str",
            Some("reml_std_path_normalize_path_str"),
        ),
        (
            "std.path.join_paths_str",
            Some("reml_std_path_join_paths_str"),
        ),
        (
            "std.path.is_absolute_str",
            Some("reml_std_path_is_absolute_str"),
        ),
        ("std.path.sandbox_path", Some("reml_std_path_sandbox_path")),
        ("std.path.components", Some("reml_std_path_components")),
        ("std.path.extension", Some("reml_std_path_extension")),
        ("std.path.filename", Some("reml_std_path_filename")),
        ("std.path.is_absolute", Some("reml_std_path_is_absolute")),
        ("std.path.join", Some("reml_std_path_join")),
        (
            "std.path.normalize_lexically",
            Some("reml_std_path_normalize_lexically"),
        ),
        ("std.path.parent", Some("reml_std_path_parent")),
        ("std.path.parse", Some("reml_std_path_parse")),
        (
            "std.path.resolve_under",
            Some("reml_std_path_resolve_under"),
        ),
        ("std.path.normalize", Some("reml_std_path_normalize")),
        ("std.path.exists", Some("reml_std_path_exists_v2")),
        (
            "std.path.validate_path",
            Some("reml_std_path_validate_path"),
        ),
        (
            "std.path.is_safe_symlink",
            Some("reml_std_path_is_safe_symlink"),
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            expected,
            "{path}"
        );
    }
}

#[test]
fn time_direct_routes_resolve_twenty_two_clock_arithmetic_format_parse_and_zone_operations() {
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.time.now")),
        Some("reml_std_time_now")
    );
    for retired in ["std.time.monotonic_now", "std.time.timestamp_now"] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(retired)),
            None
        );
    }
    for (path, symbol) in [
        ("std.time.add", "reml_std_time_add_v1"),
        ("std.time.add_timestamp", "reml_std_time_add_timestamp_v1"),
        ("std.time.compare", "reml_std_time_compare_v1"),
        ("std.time.deadline.after", "reml_std_time_deadline_after_v1"),
        (
            "std.time.deadline.has_expired",
            "reml_std_time_deadline_has_expired_v1",
        ),
        (
            "std.time.deadline.remaining",
            "reml_std_time_deadline_remaining_v1",
        ),
        ("std.time.duration", "reml_std_time_duration_v1"),
        ("std.time.elapsed", "reml_std_time_elapsed_v1"),
        ("std.time.instant_now", "reml_std_time_instant_now_v1"),
        ("std.time.sleep", "reml_std_time_sleep_v1"),
        ("std.time.sleep_until", "reml_std_time_sleep_until_v1"),
        (
            "std.time.testing.advance",
            "reml_std_time_testing_advance_v1",
        ),
        (
            "std.time.testing.fake_clock",
            "reml_std_time_testing_fake_clock_v1",
        ),
        ("std.time.timer", "reml_std_time_timer_v1"),
        ("std.time.timezone", "reml_std_time_timezone"),
        ("std.time.local", "reml_std_time_local"),
        (
            "std.time.duration.seconds",
            "reml_std_time_duration_seconds",
        ),
        (
            "std.time.duration.from_millis",
            "reml_std_time_duration_from_millis",
        ),
        ("std.time.format", "reml_std_time_format_v1"),
        ("std.time.parse", "reml_std_time_parse_v1"),
        (
            "std.time.convert_timezone",
            "reml_std_time_convert_timezone_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}
