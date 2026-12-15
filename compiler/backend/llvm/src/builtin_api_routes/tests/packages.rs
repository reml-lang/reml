//! Tests package route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn profile_host_resolves_to_versioned_symbols_outside_generated_core_routes() {
    for (path, symbol) in [
        (
            "profile.host.capability.instantiate",
            "reml_profile_host_capability_instantiate_v2",
        ),
        (
            "profile.host.capability.manifest",
            "reml_profile_host_capability_manifest_v2",
        ),
        (
            "profile.host.capability.query",
            "reml_profile_host_capability_query_v3",
        ),
        (
            "profile.host.capability.query_detail",
            "reml_profile_host_capability_query_detail_v2",
        ),
        (
            "profile.host.capability.request",
            "reml_profile_host_capability_request_v2",
        ),
        (
            "profile.host.capability.require",
            "reml_profile_host_capability_require_v2",
        ),
        (
            "profile.host.capability.revoke",
            "reml_profile_host_capability_revoke_v2",
        ),
        (
            "profile.host.capability.shutdown",
            "reml_profile_host_capability_shutdown_v2",
        ),
        (
            "profile.host.event.create_loop",
            "reml_profile_host_event_loop_v1",
        ),
        ("profile.host.event.post", "reml_profile_host_event_post_v2"),
        (
            "profile.host.event.receive",
            "reml_profile_host_event_receive_v2",
        ),
        (
            "profile.host.event.resume",
            "reml_profile_host_event_resume_v2",
        ),
        (
            "profile.host.event.suspend",
            "reml_profile_host_event_suspend_v2",
        ),
        (
            "profile.host.event.terminate",
            "reml_profile_host_event_terminate_v2",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
    assert!(generated_v3_system::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("profile.host.")));
}

#[test]
fn profile_net_resolves_to_separate_versioned_symbols_and_release_functions() {
    for (path, symbol) in [
        ("profile.net.local.bind", "reml_profile_net_local_bind_v1"),
        (
            "profile.net.local.connect",
            "reml_profile_net_local_connect_v1",
        ),
        ("profile.net.tcp.accept", "reml_profile_net_tcp_accept_v1"),
        ("profile.net.tcp.bind", "reml_profile_net_tcp_bind_v1"),
        ("profile.net.tcp.close", "reml_profile_net_tcp_close_v2"),
        ("profile.net.tcp.connect", "reml_profile_net_tcp_connect_v2"),
        (
            "profile.net.tcp.local_address",
            "reml_profile_net_tcp_local_address_v1",
        ),
        ("profile.net.tcp.read", "reml_profile_net_tcp_read_v1"),
        (
            "profile.net.tcp.shutdown",
            "reml_profile_net_tcp_shutdown_v1",
        ),
        ("profile.net.tcp.write", "reml_profile_net_tcp_write_v1"),
        ("profile.net.udp.bind", "reml_profile_net_udp_bind_v1"),
        (
            "profile.net.udp.receive_from",
            "reml_profile_net_udp_receive_from_v2",
        ),
        ("profile.net.udp.close", "reml_profile_net_udp_close_v1"),
        (
            "profile.net.udp.local_address",
            "reml_profile_net_udp_local_address_v1",
        ),
        ("profile.net.udp.send_to", "reml_profile_net_udp_send_to_v2"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for ty in [
        "LocalListener",
        "profile.net.LocalStream",
        "Result<TcpStream, NetError>",
        "Result<(), NetError>",
    ] {
        assert_eq!(
            resolve_type_lifecycle(ty).and_then(|lifecycle| lifecycle.release_symbol),
            Some("reml_profile_net_value_release_v1"),
            "{ty}"
        );
    }
    assert!(generated_v3_net::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("profile.net.")));
}

#[test]
fn profile_package_resolves_to_versioned_symbols_and_release_functions() {
    for (path, symbol) in [
        (
            "profile.package.fetch.cleanup_partial",
            "reml_profile_package_fetch_cleanup_partial_v1",
        ),
        (
            "profile.package.fetch.extract",
            "reml_profile_package_fetch_extract_v1",
        ),
        (
            "profile.package.fetch.fetch",
            "reml_profile_package_fetch_fetch_v1",
        ),
        (
            "profile.package.fetch.find_offline",
            "reml_profile_package_fetch_find_offline_v1",
        ),
        (
            "profile.package.fetch.store",
            "reml_profile_package_fetch_store_v1",
        ),
        (
            "profile.package.fetch.verify",
            "reml_profile_package_fetch_verify_v1",
        ),
        ("profile.package.lock", "reml_profile_package_lock_v1"),
        (
            "profile.package.read_manifest",
            "reml_profile_package_read_manifest_v1",
        ),
        (
            "profile.package.index_from_json",
            "reml_profile_package_index_from_json_v1",
        ),
        (
            "profile.package.fetch.find_offline_with_evidence",
            "reml_profile_package_fetch_find_offline_with_evidence_v1",
        ),
        (
            "profile.package.fetch.store_with_evidence",
            "reml_profile_package_fetch_store_with_evidence_v1",
        ),
        (
            "profile.package.lock_from_json",
            "reml_profile_package_lock_from_json_v1",
        ),
        (
            "profile.package.lock_json",
            "reml_profile_package_lock_json_v1",
        ),
        ("profile.package.resolve", "reml_profile_package_resolve_v1"),
        (
            "profile.package.resolve_with_lock",
            "reml_profile_package_resolve_with_lock_v1",
        ),
        ("profile.package.update", "reml_profile_package_update_v1"),
        (
            "profile.package.validate",
            "reml_profile_package_validate_v1",
        ),
        (
            "profile.package.verify_profile",
            "reml_profile_package_verify_profile_v1",
        ),
        (
            "profile.package.write_lockfile",
            "reml_profile_package_write_lockfile_v1",
        ),
        (
            "profile.package.security.advisories",
            "reml_profile_package_security_advisories_v1",
        ),
        (
            "profile.package.security.deprecate",
            "reml_profile_package_security_deprecate_v1",
        ),
        (
            "profile.package.security.minimum_safe_version",
            "reml_profile_package_security_minimum_safe_version_v1",
        ),
        (
            "profile.package.security.mutation_result",
            "reml_profile_package_security_mutation_result_v1",
        ),
        (
            "profile.package.security.promote",
            "reml_profile_package_security_promote_v1",
        ),
        (
            "profile.package.security.restore",
            "reml_profile_package_security_restore_v1",
        ),
        (
            "profile.package.security.verify_provenance",
            "reml_profile_package_security_verify_provenance_v1",
        ),
        (
            "profile.package.security.yank",
            "reml_profile_package_security_yank_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for ty in [
        "DownloadedArtifact",
        "profile.package.VerifiedArtifact",
        "Result<CachedArtifact, PackageError>",
        "Result<OfflineCacheHit, PackageError>",
        "Option<CachedArtifact>",
        "PackageIndex",
        "PackageProfileId",
        "PackageRequirement",
        "LockfileStore",
        "LockfileWriteOptions",
        "ManifestValidationPolicy",
        "UpdateRequest",
        "profile.package.AdvisoryDatabase",
        "Result<Provenance, PackageError>",
        "Result<List<Advisory>, PackageError>",
    ] {
        assert_eq!(
            resolve_type_lifecycle(ty).and_then(|lifecycle| lifecycle.release_symbol),
            Some("reml_profile_package_value_release_v1"),
            "{ty}"
        );
    }
    assert!(generated_v3_system::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("profile.package.")));
}

#[test]
fn profile_service_resolves_to_versioned_symbols_and_resource_releases() {
    for (path, symbol) in [
        (
            "profile.service.form.require_one",
            "reml_profile_service_http_form_require_one_v1",
        ),
        (
            reml_contracts::stdlib::v3::RESPONSE_STATUS_FROM_INT,
            "reml_profile_service_http_response_status_from_int_v1",
        ),
        (
            "profile.service.http.close",
            "reml_profile_service_http_close_v1",
        ),
        (
            "profile.service.http.form",
            "reml_profile_service_http_form_v1",
        ),
        (
            "profile.service.http.get",
            "reml_profile_service_http_get_v1",
        ),
        (
            "profile.service.http.header",
            "reml_profile_service_http_header_v1",
        ),
        (
            "profile.service.http.html",
            "reml_profile_service_http_html_v1",
        ),
        (
            "profile.service.http.input_error",
            "reml_profile_service_http_input_error_v1",
        ),
        (
            "profile.service.http.json",
            "reml_profile_service_http_json_v2",
        ),
        (
            "profile.service.http.json_body",
            "reml_profile_service_http_json_body_v1",
        ),
        (
            "profile.service.http.listen",
            "reml_profile_service_http_listen_v1",
        ),
        (
            "profile.service.http.post",
            "reml_profile_service_http_post_v1",
        ),
        (
            "profile.service.http.query",
            "reml_profile_service_http_query_v1",
        ),
        (
            "profile.service.http.read_body",
            "reml_profile_service_http_read_body_v1",
        ),
        (
            "profile.service.http.redirect",
            "reml_profile_service_http_redirect_v1",
        ),
        (
            "profile.service.http.route",
            "reml_profile_service_http_route_v1",
        ),
        (
            "profile.service.http.routes",
            "reml_profile_service_http_routes_v1",
        ),
        (
            "profile.service.http.router",
            "reml_profile_service_http_router_v1",
        ),
        (
            "profile.service.http.safe_options",
            "reml_profile_service_http_safe_options_v1",
        ),
        (
            "profile.service.http.serve",
            "reml_profile_service_http_serve_v2",
        ),
        (
            "profile.service.http.serve_at",
            "reml_profile_service_http_serve_at_v1",
        ),
        (
            "profile.service.http.text",
            "reml_profile_service_http_text_v2",
        ),
        (
            "profile.service.lifecycle.await_stopped",
            "reml_profile_service_lifecycle_await_stopped_v1",
        ),
        (
            "profile.service.lifecycle.begin_drain",
            "reml_profile_service_lifecycle_begin_drain_v1",
        ),
        (
            "profile.service.lifecycle.controller",
            "reml_profile_service_lifecycle_controller_v1",
        ),
        (
            "profile.service.lifecycle.mark_ready",
            "reml_profile_service_lifecycle_mark_ready_v1",
        ),
        (
            "profile.service.lifecycle.readiness",
            "reml_profile_service_lifecycle_readiness_v1",
        ),
        (
            "profile.service.lifecycle.request_shutdown",
            "reml_profile_service_lifecycle_request_shutdown_v1",
        ),
        (
            "profile.service.supervisor.child",
            "reml_profile_service_supervisor_child_v1",
        ),
        (
            "profile.service.supervisor.events",
            "reml_profile_service_supervisor_events_v1",
        ),
        (
            "profile.service.supervisor.restart",
            "reml_profile_service_supervisor_restart_v1",
        ),
        (
            "profile.service.supervisor.shutdown",
            "reml_profile_service_supervisor_shutdown_v1",
        ),
        (
            "profile.service.supervisor.start_child",
            "reml_profile_service_supervisor_start_child_v1",
        ),
        (
            "profile.service.supervisor.status",
            "reml_profile_service_supervisor_status_v1",
        ),
        (
            "profile.service.supervisor.stop_child",
            "reml_profile_service_supervisor_stop_child_v1",
        ),
        (
            "profile.service.supervisor.supervisor",
            "reml_profile_service_supervisor_supervisor_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for name in [
        "profile.service.Server",
        "profile.service.Router",
        "profile.service.ShutdownController",
        "profile.service.ChildSpec",
        "profile.service.Worker",
        "profile.service.Supervisor",
    ] {
        let lifecycle = resolve_type_lifecycle(name).expect("service resource lifecycle");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_profile_service_value_release_v1")
        );
        assert_eq!(lifecycle.clone_strategy, "forbidden");
    }
}

#[test]
fn profile_web_resolves_to_separate_versioned_symbols_and_release_functions() {
    for (path, symbol) in [
        ("profile.web.abort", "reml_profile_web_abort_v1"),
        ("profile.web.body_stream", "reml_profile_web_body_stream_v1"),
        ("profile.web.clone", "reml_profile_web_clone_v1"),
        ("profile.web.fetch", "reml_profile_web_fetch_v2"),
        ("profile.web.load", "reml_profile_web_load_v1"),
        ("profile.web.parse_url", "reml_profile_web_parse_url_v1"),
        ("profile.web.storage", "reml_profile_web_storage_v1"),
        ("profile.web.store", "reml_profile_web_store_v1"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
    let controller = resolve_type_lifecycle("AbortController").expect("AbortController");
    assert!(controller.is_declared_unique_pointer());
    assert_eq!(
        controller.release_symbol,
        Some("reml_profile_web_value_release_v1")
    );
    for ty in ["profile.web.WebResponse", "WebStorage"] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_shared_pointer(), "{ty}");
        assert_eq!(lifecycle.release_symbol, Some("dec_ref"), "{ty}");
    }
    assert!(resolve_type_lifecycle("Result<Int, WebError>").is_none());
}

#[test]
fn profile_platform_resolves_to_separate_versioned_symbols_and_release_functions() {
    for (path, symbol) in [
        ("std.platform.adapter", "reml_profile_platform_adapter_v1"),
        (
            "std.platform.capability",
            "reml_profile_platform_capability_v2",
        ),
        (
            "std.platform.capability_detail",
            "reml_profile_platform_capability_detail_v1",
        ),
        ("std.platform.close", "reml_profile_platform_close_v1"),
        ("std.platform.invoke", "reml_profile_platform_invoke_v1"),
        ("std.platform.open", "reml_profile_platform_open_v1"),
        ("std.platform.require", "reml_profile_platform_require_v2"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for ty in [
        "PlatformOperation<Int>",
        "PlatformRequest<Int>",
        "Result<Int, PlatformError>",
    ] {
        assert_eq!(
            resolve_type_lifecycle(ty).and_then(|lifecycle| lifecycle.release_symbol),
            Some("reml_profile_platform_value_release_v1"),
            "{ty}"
        );
    }
}

#[test]
fn platform_routes_classify_thirty_three_direct_six_custom_and_four_unsupported() {
    assert_eq!(generated_v3_platform::ROUTES.len(), 43);
    assert_eq!(
        generated_v3_platform::ROUTES
            .iter()
            .filter(|r| r.route == "direct_native")
            .count(),
        33
    );
    assert_eq!(
        generated_v3_platform::ROUTES
            .iter()
            .filter(|r| r.route == "custom_llvm")
            .count(),
        6
    );
    assert_eq!(
        generated_v3_platform::ROUTES
            .iter()
            .filter(|r| r.route == "unsupported")
            .count(),
        4
    );
    for route in generated_v3_platform::ROUTES
        .iter()
        .filter(|r| r.route == "custom_llvm")
    {
        assert!(
            resolve(StdApiId(route.id)).is_some(),
            "{}",
            route.canonical_path
        );
    }
    for direct in generated_v3_platform::ROUTES
        .iter()
        .filter(|r| r.route == "direct_native")
    {
        assert_eq!(resolve_direct_symbol(StdApiId(direct.id)), direct.symbol);
    }
    for path in ["std.platform.system.env.get_env"] {
        let route = generated_v3_platform::ROUTES
            .iter()
            .find(|route| route.canonical_path == path)
            .unwrap_or_else(|| panic!("missing canonical process route: {path}"));
        assert_eq!(route.route, "unsupported", "{path}");
        assert!(resolve(StdApiId(route.id)).is_none(), "{path}");
        assert!(
            resolve_direct_symbol(StdApiId(route.id)).is_none(),
            "{path}"
        );
        assert_eq!(unsupported_platform_api(StdApiId(route.id)), Some(path));
    }
    let daemonize = generated_v3_platform::ROUTES
        .iter()
        .find(|route| route.canonical_path == "std.platform.system.daemon.daemonize")
        .expect("canonical daemonize route");
    assert_eq!(daemonize.route, "custom_llvm");
    assert!(resolve(StdApiId(daemonize.id)).is_some());
    assert!(resolve_direct_symbol(StdApiId(daemonize.id)).is_none());
    for path in [
        "std.platform.system.process.collected_output",
        "std.platform.system.process.from_child",
        "std.platform.system.process.into_child",
        "std.platform.system.process.spawn",
        "std.platform.system.process.spawn_piped",
        "std.platform.system.process.wait",
        "std.platform.system.process.wait_with_options",
        "std.platform.system.daemon.write_pid_file",
        "std.platform.system.env.has_capability",
        "std.platform.system.env.platform_info",
        "std.platform.system.env.remove_env",
    ] {
        let route = generated_v3_platform::ROUTES
            .iter()
            .find(|route| route.canonical_path == path)
            .unwrap_or_else(|| panic!("missing direct platform route: {path}"));
        assert_eq!(route.route, "direct_native", "{path}");
        assert_eq!(resolve_direct_symbol(StdApiId(route.id)), route.symbol);
    }
}
