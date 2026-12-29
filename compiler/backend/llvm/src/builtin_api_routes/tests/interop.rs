//! Tests interop route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn official_observe_resolves_to_seventeen_direct_symbols() {
    for (path, symbol) in [
        (
            "official.observe.bridge.detach",
            "reml_official_observe_bridge_detach_v1",
        ),
        (
            "official.observe.bridge.diagnostic_to_log",
            "reml_official_observe_bridge_diagnostic_to_log_v1",
        ),
        (
            "official.observe.bridge.flush",
            "reml_official_observe_bridge_flush_v1",
        ),
        (
            "official.observe.bridge.install",
            "reml_official_observe_bridge_install_v1",
        ),
        (
            "official.observe.bridge.log_to_trace",
            "reml_official_observe_bridge_log_to_trace_v1",
        ),
        (
            "official.observe.bridge.security_to_audit",
            "reml_official_observe_bridge_security_to_audit_v1",
        ),
        (
            "official.observe.metric.add",
            "reml_official_observe_metric_add_v1",
        ),
        (
            "official.observe.metric.counter",
            "reml_official_observe_metric_counter_v1",
        ),
        (
            "official.observe.metric.histogram",
            "reml_official_observe_metric_histogram_v1",
        ),
        (
            "official.observe.metric.record",
            "reml_official_observe_metric_record_v1",
        ),
        (
            "official.observe.shutdown",
            "reml_official_observe_shutdown_v1",
        ),
        (
            "official.observe.trace.context",
            "reml_official_observe_trace_context_v1",
        ),
        (
            "official.observe.trace.event",
            "reml_official_observe_trace_event_v1",
        ),
        (
            "official.observe.trace.extract",
            "reml_official_observe_trace_extract_v1",
        ),
        (
            "official.observe.trace.in_span",
            "reml_official_observe_trace_in_span_v1",
        ),
        (
            "official.observe.trace.inject",
            "reml_official_observe_trace_inject_v1",
        ),
        (
            "official.observe.trace.span",
            "reml_official_observe_trace_span_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
}

#[test]
fn official_db_resolves_to_versioned_package_symbols_outside_generated_core_routes() {
    for (path, symbol) in [
        ("official.db.acquire", "reml_official_db_acquire_v2"),
        ("official.db.close", "reml_official_db_close_v2"),
        ("official.db.connect", "reml_official_db_connect_v2"),
        ("official.db.health", "reml_official_db_health_v2"),
        (
            "official.db.migration.apply",
            "reml_official_db_migration_apply_v1",
        ),
        (
            "official.db.migration.backup_before_migration",
            "reml_official_db_migration_backup_before_migration_v1",
        ),
        (
            "official.db.migration.diff_to_table",
            "reml_official_db_migration_diff_to_table_v2",
        ),
        (
            "official.db.migration.render_summary",
            "reml_official_db_migration_render_summary_v1",
        ),
        (
            "official.db.migration.rollback_migration",
            "reml_official_db_migration_rollback_migration_v1",
        ),
        (
            "official.db.migration.validate_migration",
            "reml_official_db_migration_validate_migration_v1",
        ),
        (
            "official.db.migration.verify_migration",
            "reml_official_db_migration_verify_migration_v1",
        ),
        ("official.db.pool", "reml_official_db_pool_v2"),
        ("official.db.query.bind", "reml_official_db_query_bind_v2"),
        ("official.db.query.close", "reml_official_db_query_close_v2"),
        (
            "official.db.query.decode",
            "reml_official_db_query_decode_v1",
        ),
        (
            "official.db.query.execute",
            "reml_official_db_query_execute_v2",
        ),
        ("official.db.query.get", "reml_official_db_query_get_v1"),
        (
            "official.db.query.execute_with_args",
            "reml_official_db_query_execute_with_args_v1",
        ),
        (
            "official.db.query.get_bytes",
            "reml_official_db_query_get_bytes_v1",
        ),
        (
            "official.db.query.parameter",
            "reml_official_db_query_parameter_v1",
        ),
        (
            "official.db.query.query_with_args",
            "reml_official_db_query_query_with_args_v1",
        ),
        ("official.db.secret_text", "reml_official_db_secret_text_v1"),
        ("official.db.query.next", "reml_official_db_query_next_v2"),
        (
            "official.db.query.prepare",
            "reml_official_db_query_prepare_v2",
        ),
        ("official.db.query.query", "reml_official_db_query_query_v2"),
        (
            "official.db.register_driver",
            "reml_official_db_register_driver_v1",
        ),
        ("official.db.release", "reml_official_db_release_v2"),
        (
            "official.db.transaction.begin",
            "reml_official_db_transaction_begin_v2",
        ),
        (
            "official.db.transaction.commit",
            "reml_official_db_transaction_commit_v2",
        ),
        (
            "official.db.transaction.rollback",
            "reml_official_db_transaction_rollback_v2",
        ),
        (
            "official.db.transaction.rollback_to",
            "reml_official_db_transaction_rollback_to_v1",
        ),
        (
            "official.db.transaction.savepoint",
            "reml_official_db_transaction_savepoint_v1",
        ),
        (
            "official.db.transaction.with_transaction",
            "reml_official_db_transaction_with_transaction_v1",
        ),
    ] {
        let identity = match path {
            "official.text.regex.options.default" => "std.text.regex.options.default",
            "official.text.regex.run_mode.default" => "std.text.regex.run_mode.default",
            "official.text.regex.to_diagnostic" => "std.text.regex.to_diagnostic",
            "official.text.template.to_diagnostic" => "std.text.template.to_diagnostic",
            _ => path,
        };
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(identity)),
            Some(symbol)
        );
    }
    assert!(generated_v3_db::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("official.db.")));
}

#[test]
fn official_encoding_resolves_to_separate_versioned_package_symbols() {
    for (path, symbol) in [
        ("official.archive.close", "reml_official_archive_close_v2"),
        (
            "official.archive.compress",
            "reml_official_archive_compress_v1",
        ),
        ("official.archive.create", "reml_official_archive_create_v2"),
        (
            "official.archive.decompress",
            "reml_official_archive_decompress_v1",
        ),
        (
            "official.archive.entries",
            "reml_official_archive_entries_v2",
        ),
        (
            "official.archive.extract",
            "reml_official_archive_extract_v2",
        ),
        ("official.archive.open", "reml_official_archive_open_v2"),
        (
            "official.encode.mime.finish",
            "reml_official_encode_mime_finish_v1",
        ),
        (
            "official.encode.mime.format_media_type",
            "reml_official_encode_mime_format_media_type_v1",
        ),
        (
            "official.encode.mime.multipart",
            "reml_official_encode_mime_multipart_v1",
        ),
        (
            "official.encode.mime.next_part",
            "reml_official_encode_mime_next_part_v1",
        ),
        (
            "official.encode.mime.parse_media_type",
            "reml_official_encode_mime_parse_media_type_v1",
        ),
        (
            "official.encode.mime.reader",
            "reml_official_encode_mime_reader_v1",
        ),
        (
            "official.encode.mime.write_part",
            "reml_official_encode_mime_write_part_v1",
        ),
        (
            "official.encode.toml.decode",
            "reml_official_encode_toml_decode_v1",
        ),
        (
            "official.encode.toml.encode",
            "reml_official_encode_toml_encode_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
    assert!(generated_v3_encode::ROUTES.iter().all(|route| !route
        .canonical_path
        .starts_with("official.archive.")
        && !route.canonical_path.starts_with("official.encode.")));
    assert!(generated_v3_db::ROUTES.iter().all(|route| !route
        .canonical_path
        .starts_with("official.archive.")
        && !route.canonical_path.starts_with("official.encode.")));
    assert!(generated_v3_io::ROUTES.iter().all(|route| !route
        .canonical_path
        .starts_with("official.archive.")
        && !route.canonical_path.starts_with("official.encode.")));
}

#[test]
fn official_locale_resolves_to_versioned_symbols_outside_generated_core_routes() {
    for (path, symbol) in [
        (
            "official.locale.collator",
            "reml_official_locale_collator_v1",
        ),
        ("official.locale.compare", "reml_official_locale_compare_v1"),
        (
            "official.locale.data_version",
            "reml_official_locale_data_version_v1",
        ),
        (
            "official.locale.format_message",
            "reml_official_locale_format_message_v1",
        ),
        (
            "official.locale.format_message_with_resolution",
            "reml_official_locale_format_message_with_resolution_v1",
        ),
        ("official.locale.parse", "reml_official_locale_parse_v1"),
        (
            "official.locale.plural_category",
            "reml_official_locale_plural_category_v1",
        ),
        ("official.locale.system", "reml_official_locale_system_v1"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}

#[test]
fn official_math_resolves_to_versioned_symbols_outside_generated_core_routes() {
    for (path, symbol) in [
        (
            "official.math.array.broadcast",
            "reml_official_math_array_broadcast_v1",
        ),
        (
            "official.math.correlation",
            "reml_official_math_correlation_v1",
        ),
        ("official.math.map", "reml_official_math_map_v1"),
        ("official.math.mean", "reml_official_math_mean_v1"),
        ("official.math.quantile", "reml_official_math_quantile_v1"),
        ("official.math.reduce", "reml_official_math_reduce_v1"),
        ("official.math.variance", "reml_official_math_variance_v1"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}

#[test]
fn official_testing_resolves_to_seven_versioned_symbols() {
    for (path, symbol) in [
        (
            "official.testing.benchmark.benchmark",
            "reml_official_testing_benchmark_v1",
        ),
        (
            "official.testing.doctest.discover",
            "reml_official_testing_doctest_discover_v1",
        ),
        (
            "official.testing.doctest.run",
            "reml_official_testing_doctest_run_v1",
        ),
        (
            "official.testing.fuzz.target",
            "reml_official_testing_fuzz_target_v1",
        ),
        (
            "official.testing.property.property",
            "reml_official_testing_property_v1",
        ),
        (
            "official.testing.property.run",
            "reml_official_testing_property_run_v1",
        ),
        (
            "official.testing.snapshot.assert_snapshot",
            "reml_official_testing_assert_snapshot_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
    for ty in ["FuzzTarget", "PropertyTest"] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_unique_pointer(), "{ty}");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_official_testing_value_release_v1")
        );
    }
    for ty in [
        "TestReport",
        "std.testing.TestReport",
        "official.testing.TestReport",
        "Result<Unit, std.testing.TestFailure>",
        "Result<Unit, official.testing.TestFailure>",
    ] {
        assert_ne!(
            resolve_type_lifecycle(ty).and_then(|lifecycle| lifecycle.release_symbol),
            Some("reml_official_testing_value_release_v1"),
            "{ty}"
        );
    }
}

#[test]
fn official_text_resolves_to_nineteen_versioned_symbols() {
    for (path, symbol) in [
        (
            "official.text.regex.captures",
            "reml_official_text_regex_captures_v1",
        ),
        (
            "official.text.regex.compile",
            "reml_official_text_regex_compile_v1",
        ),
        (
            "official.text.regex.find",
            "reml_official_text_regex_find_v1",
        ),
        (
            "official.text.regex.is_match",
            "reml_official_text_regex_is_match_v1",
        ),
        (
            "official.text.regex.options.default",
            "reml_official_text_regex_options_default_v1",
        ),
        (
            "official.text.regex.replace",
            "reml_official_text_regex_replace_v1",
        ),
        (
            "official.text.regex.run_mode.default",
            "reml_official_text_regex_run_mode_default_v1",
        ),
        (
            "official.text.regex.to_diagnostic",
            "reml_official_text_regex_to_diagnostic_v1",
        ),
        (
            "official.text.template.compile",
            "reml_official_text_template_compile_v1",
        ),
        (
            "official.text.template.compile_with_capabilities",
            "reml_official_text_template_compile_with_capabilities_v1",
        ),
        (
            "official.text.template.compile_with_filters",
            "reml_official_text_template_compile_with_filters_v1",
        ),
        (
            "official.text.template.filters.empty",
            "reml_official_text_template_filters_empty_v1",
        ),
        (
            "official.text.template.filters.register_pure",
            "reml_official_text_template_filters_register_pure_v1",
        ),
        (
            "official.text.template.filters.register_secure",
            "reml_official_text_template_filters_register_secure_v1",
        ),
        (
            "official.text.template.render",
            "reml_official_text_template_render_v1",
        ),
        (
            "official.text.template.render_with_capabilities",
            "reml_official_text_template_render_with_capabilities_v1",
        ),
        (
            "official.text.template.render_to_sink",
            "reml_official_text_template_render_to_sink_v1",
        ),
        (
            "official.text.template.render_to_sink_with_capabilities",
            "reml_official_text_template_render_to_sink_with_capabilities_v1",
        ),
        (
            "official.text.template.to_diagnostic",
            "reml_official_text_template_to_diagnostic_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
    for ty in ["Regex", "Template", "SecureTemplate", "TemplateFilters"] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_shared_pointer(), "{ty}");
        assert_eq!(
            lifecycle.retain_symbol,
            Some("reml_official_text_value_retain_v1")
        );
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_official_text_value_release_v1")
        );
    }
    for ty in [
        "Captures",
        "Match",
        "Result<Regex, RegexError>",
        "Result<Str, TemplateError>",
    ] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_unique_pointer(), "{ty}");
    }
}

#[test]
fn official_net_resolves_to_versioned_symbols_outside_generated_core_routes() {
    for (path, symbol) in [
        ("official.net.http.body", "reml_official_net_http_body_v1"),
        (
            "official.net.http.body_stream",
            "reml_official_net_http_body_stream_v1",
        ),
        (
            "official.net.http.client",
            "reml_official_net_http_client_v2",
        ),
        ("official.net.http.close", "reml_official_net_http_close_v1"),
        ("official.net.http.get", "reml_official_net_http_get_v1"),
        (
            "official.net.http.get_json",
            "reml_official_net_http_get_json_v1",
        ),
        (
            "official.net.http.header",
            "reml_official_net_http_header_v1",
        ),
        ("official.net.http.query", "reml_official_net_http_query_v1"),
        (
            "official.net.http.read_body",
            "reml_official_net_http_read_body_v1",
        ),
        (
            "official.net.http.request",
            "reml_official_net_http_request_v1",
        ),
        ("official.net.http.send", "reml_official_net_http_send_v2"),
        ("official.net.tls.client", "reml_official_net_tls_client_v1"),
        ("official.net.tls.close", "reml_official_net_tls_close_v1"),
        (
            "official.net.tls.connect",
            "reml_official_net_tls_connect_v1",
        ),
        (
            "official.net.tls.negotiated_protocol",
            "reml_official_net_tls_negotiated_protocol_v1",
        ),
        (
            "official.net.tls.peer_certificate",
            "reml_official_net_tls_peer_certificate_v1",
        ),
        (
            "official.net.websocket.close",
            "reml_official_net_websocket_close_v1",
        ),
        (
            "official.net.websocket.connect",
            "reml_official_net_websocket_connect_v1",
        ),
        (
            "official.net.websocket.ping",
            "reml_official_net_websocket_ping_v1",
        ),
        (
            "official.net.websocket.receive",
            "reml_official_net_websocket_receive_v1",
        ),
        (
            "official.net.websocket.send",
            "reml_official_net_websocket_send_v1",
        ),
        (
            "official.net.websocket.upgrade",
            "reml_official_net_websocket_upgrade_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}

#[test]
fn interop_routes_classify_direct_custom_and_unsupported() {
    assert_eq!(
        generated_v3_interop::ROUTES
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        23
    );
    assert_eq!(
        generated_v3_interop::ROUTES
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        38
    );
    assert_eq!(
        generated_v3_interop::ROUTES
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        2
    );
    assert_eq!(
        unsupported_interop_api(StdApiId::from_canonical_path("std.interop.c.raw.addr_of")),
        None
    );
    for path in [
        "std.interop.c.raw.debug_repr",
        "std.interop.c.raw.check_alignment",
        "std.interop.c.raw.bounds_check",
        "std.interop.c.raw.read",
        "std.interop.c.raw.copy_to",
        "std.interop.c.raw.copy_nonoverlapping",
        "std.interop.c.raw.fill",
        "std.interop.c.raw.read_unaligned",
        "std.interop.c.raw.require_non_null",
        "std.interop.c.raw.write",
        "std.interop.c.raw.write_unaligned",
        "std.interop.c.pointer.load_field_unchecked",
        "std.interop.c.pointer.store_field_unchecked",
        "std.interop.c.pointer.offset",
        "std.interop.c.pointer.offset_mut",
        "std.interop.c.pointer.cast",
        "std.interop.c.pointer.cast_mut",
        "std.interop.c.pointer.hold",
        "std.interop.c.pointer.read_held",
        "std.interop.c.pointer.take_held",
        "std.interop.c.pointer.atomic_load",
        "std.interop.c.pointer.atomic_store",
        "std.interop.c.pointer.atomic_exchange",
        "std.interop.c.pointer.atomic_compare_exchange",
        "std.interop.c.pointer.atomic_fetch_add",
        "std.interop.c.pointer.atomic_fetch_sub",
        "std.interop.c.pointer.atomic_fetch_and",
        "std.interop.c.pointer.atomic_fetch_or",
        "std.interop.c.pointer.atomic_fetch_xor",
    ] {
        assert_eq!(
            unsupported_interop_api(StdApiId::from_canonical_path(path)),
            None,
            "{path}"
        );
        assert!(
            resolve(StdApiId::from_canonical_path(path)).is_some(),
            "{path}"
        );
    }
    for route in generated_v3_interop::ROUTES
        .iter()
        .filter(|route| route.route == "direct_native")
    {
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
    for route in generated_v3_interop::ROUTES
        .iter()
        .filter(|route| route.route == "custom_llvm")
    {
        assert!(
            resolve(StdApiId(route.id)).is_some(),
            "{}",
            route.canonical_path
        );
    }
}

#[test]
fn interop_platform_routes_are_direct() {
    for route in generated_v3_interop_platform::ROUTES {
        let expected_symbol = match route.canonical_path {
            "std.interop.ffi.arena" => Some("reml_std_interop_ffi_arena_v1"),
            "std.interop.ffi.bind_verified" => Some("reml_std_interop_ffi_bind_verified_v1"),
            "std.interop.ffi.call_verified" => Some("reml_std_interop_ffi_call_verified_v1"),
            "std.interop.ffi.call" => Some("reml_std_interop_ffi_call_v2"),
            "std.interop.ffi.load" => Some("reml_std_interop_ffi_load_v2"),
            "std.interop.ffi.close" => Some("reml_std_interop_ffi_close_v2"),
            "std.interop.ffi.symbol" => Some("reml_std_interop_ffi_symbol_v2"),
            "std.interop.ffi.marshal" => Some("reml_std_interop_ffi_marshal_v1"),
            "std.interop.ffi.unmarshal" => Some("reml_std_interop_ffi_unmarshal_v1"),
            "std.interop.resource.borrow" => Some("reml_std_interop_resource_borrow_v1"),
            "std.interop.resource.close" => Some("reml_std_interop_resource_close_v1"),
            "std.interop.resource.is_closed" => Some("reml_std_interop_resource_is_closed_v1"),
            "std.interop.resource.limit" => Some("reml_std_interop_resource_limit_v1"),
            "std.interop.resource.owned" => Some("reml_std_interop_resource_owned_v1"),
            "std.interop.resource.transfer" => Some("reml_std_interop_resource_transfer_v1"),
            _ => None,
        };
        if let Some(expected_symbol) = expected_symbol {
            assert_eq!(route.route, "direct_native");
            assert_eq!(unsupported_interop_api(StdApiId(route.id)), None);
            assert_eq!(
                resolve_direct_symbol(StdApiId(route.id)),
                Some(expected_symbol)
            );
            assert_eq!(resolve(StdApiId(route.id)), None);
        } else {
            assert_eq!(route.route, "unsupported", "{}", route.canonical_path);
            assert_eq!(
                unsupported_interop_api(StdApiId(route.id)),
                Some(route.canonical_path)
            );
            assert_eq!(resolve_direct_symbol(StdApiId(route.id)), None);
            assert_eq!(resolve(StdApiId(route.id)), None);
        }
    }
}
