//! Tests lifecycle route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn all_type_lifecycles_preserve_carrier_and_scope_classification() {
    let mut actual = Vec::new();
    macro_rules! collect_types {
        ($family:ident) => {
            for ty in $family::TYPE_LIFECYCLES {
                let resolved = resolve_type_lifecycle(ty.canonical_name);
                actual.push(serde_json::json!({"family":stringify!($family), "type":ty.canonical_name,"resolved":format!("{resolved:?}"),"shared":resolved.map(TypeLifecycleAbi::is_declared_shared_pointer),"unique":resolved.map(TypeLifecycleAbi::is_declared_unique_pointer),"managed":resolved.map(TypeLifecycleAbi::is_declared_managed_pointer)}));
            }
        };
    }
    collect_types!(generated_v3_builtin);
    collect_types!(generated_v3_cli);
    collect_types!(generated_v3_os);
    collect_types!(generated_v3_collections);
    collect_types!(generated_v3_concurrency);
    collect_types!(generated_v3_encode);
    collect_types!(generated_v3_errors);
    collect_types!(generated_v3_gpu);
    collect_types!(generated_v3_gui);
    collect_types!(generated_v3_image);
    collect_types!(generated_v3_interop);
    collect_types!(generated_v3_interop_platform);
    collect_types!(generated_v3_intrinsics);
    collect_types!(generated_v3_io);
    collect_types!(generated_v3_math);
    collect_types!(generated_v3_net);
    collect_types!(generated_v3_log);
    collect_types!(generated_v3_parse);
    collect_types!(generated_v3_path);
    collect_types!(generated_v3_random_crypto_identity);
    collect_types!(generated_v3_testing_tooling);
    collect_types!(generated_v3_text);
    collect_types!(generated_v3_time);

    let tokens: Vec<String> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/type_lifecycle_cases.json"
    ))
    .unwrap();
    for token in tokens {
        let resolved = resolve_type_lifecycle(&token);
        actual.push(serde_json::json!({"token":token,"resolved":format!("{resolved:?}"),"managed":resolved.map(TypeLifecycleAbi::is_declared_managed_pointer)}));
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/type_lifecycle_classification.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn gpu_image_and_gui_resolve_direct_symbols_and_opaque_lifecycles() {
    for (path, symbol) in [
        ("std.gpu.affine_into", "reml_std_gpu_affine_into_v1"),
        ("std.gpu.close", "reml_std_gpu_close_v1"),
        ("std.gpu.devices", "reml_std_gpu_devices_v1"),
        ("std.gpu.download", "reml_std_gpu_download_v1"),
        ("std.gpu.open", "reml_std_gpu_open_v1"),
        ("std.gpu.submit", "reml_std_gpu_submit_v1"),
        ("std.gpu.upload", "reml_std_gpu_upload_v1"),
        ("std.gpu.wait", "reml_std_gpu_wait_v1"),
        ("std.gpu.with_device", "reml_std_gpu_with_device_v1"),
        ("std.gpu.zeros", "reml_std_gpu_zeros_v1"),
        ("std.image.decode", "reml_std_image_decode_v1"),
        (
            "std.gui.native.accessibility",
            "reml_std_gui_accessibility_v1",
        ),
        ("std.gui.native.activate", "reml_std_gui_activate_v1"),
        ("std.gui.native.controls", "reml_std_gui_controls_v1"),
        ("std.gui.native.tree", "reml_std_gui_tree_v1"),
        ("std.gui.native.compose", "reml_std_gui_compose_v1"),
        ("std.gui.native.layer", "reml_std_gui_layer_v1"),
        ("std.gui.native.application", "reml_std_gui_application_v1"),
        ("std.gui.native.clipboard", "reml_std_gui_clipboard_v1"),
        ("std.gui.native.close", "reml_std_gui_close_v1"),
        ("std.gui.native.dispatch", "reml_std_gui_dispatch_v1"),
        ("std.gui.native.events", "reml_std_gui_events_v1"),
        ("std.gui.native.notify", "reml_std_gui_notify_v1"),
        (
            "std.gui.native.configure_game",
            "reml_std_gui_configure_game_v1",
        ),
        ("std.gui.native.game_frame", "reml_std_gui_game_frame_v1"),
        ("std.gui.native.paint_image", "reml_std_gui_paint_image_v1"),
        ("std.gui.native.paint_scene", "reml_std_gui_paint_scene_v1"),
        ("std.gui.native.paint_text", "reml_std_gui_paint_text_v1"),
        ("std.gui.native.stop_game", "reml_std_gui_stop_game_v1"),
        ("std.gui.native.fill", "reml_std_gui_fill_v1"),
        ("std.gui.native.receive", "reml_std_gui_receive_v1"),
        ("std.gui.native.redraw", "reml_std_gui_redraw_v1"),
        (
            "std.gui.native.request_close",
            "reml_std_gui_request_close_v1",
        ),
        (
            "std.gui.native.resolve_close",
            "reml_std_gui_resolve_close_v1",
        ),
        (
            "std.gui.native.select_renderer",
            "reml_std_gui_select_renderer_v1",
        ),
        (
            "std.gui.native.set_revision",
            "reml_std_gui_set_revision_v1",
        ),
        ("std.gui.native.window_key", "reml_std_gui_window_key_v1"),
        ("std.gui.native.with_frame", "reml_std_gui_with_frame_v1"),
        ("std.gui.native.window", "reml_std_gui_window_v1"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for name in ["GpuDevice", "Submission", "GpuBuffer<f32>"] {
        let lifecycle = resolve_type_lifecycle(name).expect("GPU lifecycle");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_std_gpu_value_release_v1")
        );
    }
    for name in ["Application", "Window", "Clipboard", "EventStream<GuiEvent>", "Canvas"] {
        let lifecycle = resolve_type_lifecycle(name).expect("GUI lifecycle");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_std_gui_value_release_v1")
        );
    }
}

#[test]
fn official_time_resolves_versioned_symbols_and_two_owner_lifecycles() {
    for (path, symbol) in [
        (
            "official.time.civil.database_version",
            "reml_official_time_database_version_v1",
        ),
        (
            "official.time.civil.format_iso8601",
            "reml_official_time_format_iso8601_v1",
        ),
        (
            "official.time.civil.format_localized",
            "reml_official_time_format_localized_v1",
        ),
        (
            "official.time.civil.in_zone",
            "reml_official_time_in_zone_v1",
        ),
        (
            "official.time.civil.load_zone",
            "reml_official_time_load_zone_v1",
        ),
        (
            "official.time.civil.local_datetime",
            "reml_official_time_local_datetime_v1",
        ),
        (
            "official.time.civil.locale_data_version",
            "reml_official_time_locale_data_version_v1",
        ),
        (
            "official.time.civil.parse_rfc3339",
            "reml_official_time_parse_rfc3339_v1",
        ),
        (
            "official.time.civil.resolve_local",
            "reml_official_time_resolve_local_v1",
        ),
        (
            "official.time.civil.to_timestamp",
            "reml_official_time_to_timestamp_v1",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    for ty in ["TimeZone", "official.time.ZonedDateTime"] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_shared_pointer(), "{ty}");
        assert_eq!(
            lifecycle.retain_symbol,
            Some("reml_official_time_value_retain_v1")
        );
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_official_time_value_release_v1")
        );
    }
}

#[test]
fn profile_host_uses_managed_values_and_preserves_event_loop_carriers() {
    let manifest = resolve_type_lifecycle("CapabilityManifest").unwrap();
    assert!(manifest.is_declared_shared_pointer());
    assert_eq!(manifest.release_symbol, Some("dec_ref"));
    for (ty, release) in [
        ("profile.host.Host", "dec_ref"),
        ("CapabilityGrant", "dec_ref"),
        ("SuspendToken", "dec_ref"),
        ("EventLoop", "reml_profile_host_value_release_v1"),
        ("EventLoopOptions", "reml_profile_host_value_release_v1"),
    ] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_unique_pointer(), "{ty}");
        assert_eq!(lifecycle.release_symbol, Some(release), "{ty}");
    }
    for ty in [
        "CapabilityStatus",
        "Result<Host, HostError>",
        "Result<(), HostError>",
    ] {
        assert!(resolve_type_lifecycle(ty).is_none(), "{ty}");
    }
}

#[test]
fn parse_limits_lifecycle_abi_resolves_from_type_semantic_catalog() {
    let lifecycle = resolve_type_lifecycle("std.parse.ParseLimits")
        .expect("ParseLimits lifecycle ABI must be generated");
    assert_eq!(lifecycle.carrier, "typed-arc");
    assert_eq!(lifecycle.clone_strategy, "retain");
    assert_eq!(lifecycle.drop_strategy, "last-owner-release");
    assert_eq!(
        lifecycle.retain_symbol,
        Some("reml_std_parse_parse_limits_retain_v1")
    );
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_parse_parse_limits_release_v1")
    );
}

#[test]
fn precedence_builder_resolves_generated_shared_lifecycle_abi() {
    let lifecycle = resolve_type_lifecycle("PrecedenceBuilder<Int>")
        .expect("PrecedenceBuilder lifecycle ABI must be generated");
    assert!(lifecycle.is_declared_shared_pointer());
    assert_eq!(
        lifecycle.retain_symbol,
        Some("reml_std_parse_precedence_builder_retain_v1")
    );
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_parse_precedence_builder_release_v1")
    );
}

#[test]
fn interop_records_and_closures_resolve_generic_refcount_lifecycles() {
    for token in [
        "FfiWrapSpec",
        "FfiWrappedFn",
        "ForeignFunction",
        "LibraryHandle",
    ] {
        let lifecycle = resolve_type_lifecycle(token)
            .unwrap_or_else(|| panic!("{token} lifecycle ABI must be generated"));
        assert!(lifecycle.is_declared_shared_pointer());
        assert_eq!(lifecycle.retain_symbol, Some("inc_ref"));
        assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
    }
}

#[test]
fn signal_errors_resolve_a_generic_refcount_lifecycle() {
    let lifecycle = resolve_type_lifecycle("SignalError").expect("SignalError");
    assert!(lifecycle.is_declared_shared_pointer());
    assert_eq!(lifecycle.carrier, "refcounted-runtime-record");
    assert_eq!(lifecycle.retain_symbol, Some("inc_ref"));
    assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
}

#[test]
fn managed_cli_types_resolve_carrier_specific_lifecycles() {
    for token in [
        "CliError",
    ] {
        let lifecycle = resolve_type_lifecycle(token)
            .unwrap_or_else(|| panic!("{token} lifecycle ABI must be generated"));
        assert!(lifecycle.is_declared_shared_pointer());
        assert_eq!(lifecycle.carrier, "reml-generic-arc");
        assert_eq!(lifecycle.retain_symbol, Some("inc_ref"));
        assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
    }
    for (token, retain, release) in [
        (
            "ArgDecoder<Bool>",
            "reml_std_cli_arg_decoder_retain_v1",
            "reml_std_cli_arg_decoder_release_v1",
        ),
        (
            "CliCommand<Str>",
            "reml_std_cli_command_retain_v1",
            "reml_std_cli_command_release_v1",
        ),
    ] {
        let lifecycle = resolve_type_lifecycle(token).expect(token);
        assert!(lifecycle.is_declared_shared_pointer());
        assert_eq!(lifecycle.carrier, "typed-arc");
        assert_eq!(lifecycle.retain_symbol, Some(retain));
        assert_eq!(lifecycle.release_symbol, Some(release));
    }
    for token in ["CliEntry", "CliBuilder", "CliSpec", "CliValues"] {
        assert!(resolve_type_lifecycle(token).is_none(), "{token}");
    }
}

#[test]
fn opaque_owned_text_types_resolve_generic_refcount_lifecycles() {
    for token in ["Grapheme", "GraphemeSeq", "LocaleId", "Doc"] {
        let lifecycle = resolve_type_lifecycle(token)
            .unwrap_or_else(|| panic!("{token} lifecycle ABI must be generated"));
        assert!(lifecycle.is_declared_shared_pointer());
        assert_eq!(lifecycle.carrier, "typed-arc");
        assert_eq!(lifecycle.retain_symbol, Some("inc_ref"));
        assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
    }
}

#[test]
fn text_builder_resolves_a_unique_lifecycle() {
    let lifecycle =
        resolve_type_lifecycle("TextBuilder").expect("TextBuilder lifecycle ABI must be generated");
    assert!(lifecycle.is_declared_unique_pointer());
    assert_eq!(lifecycle.carrier, "unique-owned-handle");
    assert_eq!(lifecycle.clone_strategy, "forbidden");
    assert!(lifecycle.retain_symbol.is_none());
    assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
}

#[test]
fn retired_vec_has_no_generated_lifecycle() {
    assert!(resolve_type_lifecycle("Vec<int>").is_none());
    assert!(resolve_type_lifecycle("std.collections.vec.Vec<int>").is_none());
}

#[test]
fn box_resolves_its_generated_unique_lifecycle() {
    let lifecycle =
        resolve_type_lifecycle("Box<Int>").expect("Box lifecycle ABI must be generated");
    assert!(lifecycle.is_declared_unique_pointer());
    assert_eq!(lifecycle.carrier, "unique-owned-handle");
    assert_eq!(lifecycle.clone_strategy, "forbidden");
    assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
}

#[test]
fn lex_profile_resolves_its_generated_auxiliary_lifecycle_abi() {
    let lifecycle = resolve_type_lifecycle("LexProfile")
        .expect("LexProfile supplemental lifecycle ABI must be generated");
    assert_eq!(lifecycle.carrier, "typed-arc");
    assert_eq!(
        lifecycle.retain_symbol,
        Some("reml_std_parse_lex_profile_retain_v1")
    );
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_parse_lex_profile_release_v1")
    );
}

#[test]
fn op_builder_resolves_its_generated_persistent_shared_lifecycle_abi() {
    let lifecycle =
        resolve_type_lifecycle("OpBuilder").expect("OpBuilder lifecycle ABI must be generated");
    assert!(lifecycle.is_declared_shared_pointer());
    assert_eq!(
        lifecycle.retain_symbol,
        Some("reml_std_parse_opbuilder_retain")
    );
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_parse_opbuilder_release")
    );
}

#[test]
fn run_config_resolves_its_generated_auxiliary_lifecycle_abi() {
    let lifecycle = resolve_type_lifecycle("std.parse.RunConfig")
        .expect("RunConfig supplemental lifecycle ABI must be generated");
    assert_eq!(
        lifecycle.retain_symbol,
        Some("reml_std_parse_run_config_retain_v1")
    );
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_parse_run_config_release_v1")
    );
}

#[test]
fn run_config_builder_resolves_its_generated_record_lifecycle_abi() {
    let lifecycle = resolve_type_lifecycle("RunConfigBuilder")
        .expect("RunConfigBuilder lifecycle ABI must be generated");
    assert!(lifecycle.is_declared_shared_pointer());
    assert_eq!(lifecycle.carrier, "refcounted-runtime-record");
    assert_eq!(lifecycle.retain_symbol, Some("inc_ref"));
    assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
}

#[test]
fn stream_resolves_generated_shared_types_and_generic_unique_continuations() {
    let outcome = resolve_type_lifecycle("StreamOutcome<Int>")
        .expect("generic StreamOutcome lifecycle ABI must be generated");
    assert!(outcome.is_declared_shared_pointer());
    assert_eq!(
        outcome.release_symbol,
        Some("reml_std_parse_stream_outcome_drop_v1")
    );

    let continuation = resolve_type_lifecycle("Continuation<Int>")
        .expect("generic Continuation lifecycle ABI must be generated");
    assert!(continuation.is_declared_unique_pointer());
    assert_eq!(continuation.retain_symbol, None);
    assert_eq!(
        continuation.release_symbol,
        Some("reml_std_parse_stream_continuation_drop_v1")
    );
}

#[test]
fn http_client_resolves_its_generated_unique_lifecycle() {
    let client =
        resolve_type_lifecycle("Client").expect("HTTP Client lifecycle ABI must be generated");
    assert!(client.is_declared_unique_pointer());
    assert_eq!(client.retain_symbol, None);
    assert_eq!(
        client.release_symbol,
        Some("reml_std_net_http_client_drop_v1")
    );
}

#[test]
fn udp_socket_resolves_its_generated_shared_lifecycle() {
    let socket =
        resolve_type_lifecycle("UdpSocket").expect("UDP socket lifecycle ABI must be generated");
    assert!(socket.is_declared_shared_pointer());
    assert_eq!(socket.retain_symbol, Some("inc_ref"));
    assert_eq!(socket.release_symbol, Some("dec_ref"));
}

#[test]
fn file_resolves_its_generated_unique_lifecycle() {
    let file = resolve_type_lifecycle("std.io.File").expect("File lifecycle ABI must be generated");
    assert!(file.is_declared_unique_pointer());
    assert_eq!(file.retain_symbol, None);
    assert_eq!(file.release_symbol, Some("reml_std_io_file_drop_v1"));
}

#[test]
fn tcp_stream_resolves_its_generated_shared_lifecycle() {
    let stream =
        resolve_type_lifecycle("TcpStream").expect("TCP stream lifecycle ABI must be generated");
    assert!(stream.is_declared_shared_pointer());
    assert_eq!(stream.retain_symbol, Some("inc_ref"));
    assert_eq!(stream.release_symbol, Some("dec_ref"));
}

#[test]
fn tcp_listener_resolves_its_generated_shared_lifecycle() {
    let listener = resolve_type_lifecycle("TcpListener")
        .expect("TCP listener lifecycle ABI must be generated");
    assert!(listener.is_declared_shared_pointer());
    assert_eq!(listener.retain_symbol, Some("inc_ref"));
    assert_eq!(listener.release_symbol, Some("dec_ref"));
}

#[test]
fn random_crypto_and_identity_resolve_twenty_three_routes_and_lifecycles() {
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path("std.random.weighted_index")),
        Some("reml_std_random_weighted_index_v1")
    );
    for route in generated_v3_random_crypto_identity::ROUTES {
        assert_eq!(route.route, "direct_native");
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
    let lifecycle = resolve_type_lifecycle("Hasher").expect("Hasher lifecycle");
    assert_eq!(lifecycle.carrier, "unique-owned-handle");
    assert_eq!(lifecycle.clone_strategy, "forbidden");
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_crypto_digest_hasher_release_v1")
    );
    let lifecycle = resolve_type_lifecycle("Rng").expect("Rng lifecycle");
    assert_eq!(lifecycle.carrier, "unique-owned-handle");
    assert_eq!(lifecycle.clone_strategy, "forbidden");
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_random_rng_release_v1")
    );
    let lifecycle = resolve_type_lifecycle("SecretText").expect("SecretText lifecycle");
    assert_eq!(lifecycle.carrier, "typed-arc");
    assert_eq!(lifecycle.clone_strategy, "retain");
    assert_eq!(lifecycle.retain_symbol, Some("inc_ref"));
    assert_eq!(lifecycle.release_symbol, Some("dec_ref"));
}

#[test]
fn portable_testing_resolves_eighteen_routes_and_unique_lifecycles() {
    for route in generated_v3_testing_tooling::ROUTES {
        assert_eq!(route.route, "direct_native");
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
    let lifecycle =
        resolve_type_lifecycle("std.test.fixture.Fixture").expect("Fixture lifecycle");
    assert!(lifecycle.is_declared_unique_pointer());
    assert_eq!(
        lifecycle.release_symbol,
        Some("reml_std_testing_fixture_release_v1")
    );
    for (name, release) in [
        ("std.test.TestCase", "reml_std_testing_case_release_v1"),
        ("std.test.TestGroup", "reml_std_testing_group_release_v1"),
    ] {
        let lifecycle = resolve_type_lifecycle(name).expect("testing runner lifecycle");
        assert!(lifecycle.is_declared_unique_pointer());
        assert_eq!(lifecycle.release_symbol, Some(release));
    }
}
