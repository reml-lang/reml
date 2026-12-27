//! Prefers generated direct symbols and classifies canonical official package and profile symbols.
use super::{
    generated_v3_collections, generated_v3_concurrency, generated_v3_db, generated_v3_encode,
    generated_v3_errors, generated_v3_interop, generated_v3_interop_platform, generated_v3_io,
    generated_v3_math, generated_v3_net, generated_v3_observability, generated_v3_parse,
    generated_v3_path, generated_v3_platform, generated_v3_random_crypto_identity,
    generated_v3_system, generated_v3_testing_tooling, generated_v3_text, generated_v3_time,
    generated_v3_tools,
};
use reml_api_ids::StdApiId;

/// Resolves canonical I/O routes from the generated v3 contract.
fn resolve_io_direct_symbol(id: StdApiId) -> Option<&'static str> {
    generated_v3_io::resolve_direct_symbol(id.0)
}

/// Maps logical-only canonical Path names to their native lexical implementation.
fn resolve_path_direct_symbol(id: StdApiId) -> Option<&'static str> {
    for (path, symbol) in [
        ("std.path.is_absolute", "reml_std_path_is_absolute"),
        (
            "std.path.normalize_lexically",
            "reml_std_path_normalize_lexically",
        ),
        ("std.path.normalize", "reml_std_path_normalize"),
    ] {
        if id == StdApiId::from_canonical_path(path) {
            return Some(symbol);
        }
    }
    generated_v3_path::resolve_direct_symbol(id.0)
}

/// Connects canonical system APIs to their separate typed runtime ABI.
/// P50 migrated the CLI, environment, and process builder APIs to the v3 single-writer route.
fn resolve_system_direct_symbol(id: StdApiId) -> Option<&'static str> {
    generated_v3_system::resolve_direct_symbol(id.0)
}

/// Connects P30-025 logical-only canonical Text APIs and retained qualified compatibility APIs to the typed runtime ABI.
fn resolve_text_direct_symbol(id: StdApiId) -> Option<&'static str> {
    for (path, symbol) in [
        ("std.text.unicode.chars", "reml_std_text_unicode_chars_v1"),
        ("std.text.string.chars", "reml_std_text_string_chars"),
        ("std.text.string.is_empty", "std_u002Etext_u002Eis_empty"),
        ("std.text.split", "reml_std_text_split_v1"),
        ("std.text.string.split", "reml_std_text_string_split"),
        ("std.text.trim", "reml_std_text_trim_v1"),
        ("std.text.string.trim", "reml_std_text_trim"),
        (
            "std.text.string.to_lowercase",
            "reml_std_text_string_to_lowercase_v1",
        ),
        (
            "std.text.string.to_uppercase",
            "reml_std_text_string_to_uppercase_v1",
        ),
    ] {
        if id == StdApiId::from_canonical_path(path) {
            return Some(symbol);
        }
    }
    generated_v3_text::resolve_direct_symbol(id.0)
}

pub(super) fn resolve_generated_direct_symbol(id: StdApiId) -> Option<&'static str> {
    generated_v3_collections::resolve_direct_symbol(id.0)
        .or_else(|| generated_v3_concurrency::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_db::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_encode::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_errors::resolve_direct_symbol(id.0))
        .or_else(|| resolve_io_direct_symbol(id))
        .or_else(|| generated_v3_interop::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_interop_platform::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_math::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_net::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_observability::resolve_direct_symbol(id.0))
        .or_else(|| resolve_path_direct_symbol(id))
        .or_else(|| generated_v3_parse::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_platform::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_random_crypto_identity::resolve_direct_symbol(id.0))
        .or_else(|| resolve_system_direct_symbol(id))
        .or_else(|| generated_v3_testing_tooling::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_time::resolve_direct_symbol(id.0))
        .or_else(|| resolve_text_direct_symbol(id))
        .or_else(|| generated_v3_tools::resolve_direct_symbol(id.0))
        // Keep official package IDs separate from generated core routes. Use this catalog only for
        // `StdApiId` values that the frontend assigned from resolved package artifacts.
        .or_else(|| resolve_official_package_direct_symbol(id))
        // Keep runtime-profile APIs separate from generated core routes. Connect only IDs issued
        // from resolved provider artifacts to the versioned profile ABI.
        .or_else(|| resolve_runtime_profile_direct_symbol(id))
}

pub(super) fn resolve_official_package_direct_symbol(id: StdApiId) -> Option<&'static str> {
    for (logical_path, package_path) in [
        (
            "std.text.regex.options.default",
            "official.text.regex.options.default",
        ),
        (
            "std.text.regex.run_mode.default",
            "official.text.regex.run_mode.default",
        ),
        (
            "std.text.regex.to_diagnostic",
            "official.text.regex.to_diagnostic",
        ),
        (
            "std.text.template.to_diagnostic",
            "official.text.template.to_diagnostic",
        ),
    ] {
        if id == StdApiId::from_canonical_path(logical_path) {
            return reml_contracts::stdlib::v3::official_text_direct_symbol(package_path);
        }
    }

    OFFICIAL_PACKAGE_PATHS.iter().find_map(|path| {
        (id == StdApiId::from_canonical_path(path))
            .then(|| {
                reml_contracts::stdlib::v3::official_db_direct_symbol(path)
                    .or_else(|| reml_contracts::stdlib::v3::official_encoding_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_locale_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_time_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_math_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_net_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_observe_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_parse_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_testing_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_text_direct_symbol(path))
            })
            .flatten()
    })
}

pub(super) fn resolve_runtime_profile_direct_symbol(id: StdApiId) -> Option<&'static str> {
    RUNTIME_PROFILE_PATHS.iter().find_map(|path| {
        if id != StdApiId::from_canonical_path(path) {
            return None;
        }
        reml_contracts::stdlib::v3::profile_host_direct_symbol(path)
            .or_else(|| reml_contracts::stdlib::v3::profile_net_direct_symbol(path))
            .or_else(|| reml_contracts::stdlib::v3::profile_package_direct_symbol(path))
            .or_else(|| reml_contracts::stdlib::v3::profile_service_direct_symbol(path))
            .or_else(|| reml_contracts::stdlib::v3::profile_system_direct_symbol(path))
            .or_else(|| reml_contracts::stdlib::v3::profile_gpu_gui_direct_symbol(path))
            .or_else(|| reml_contracts::stdlib::v3::profile_platform_direct_symbol(path))
            .or_else(|| reml_contracts::stdlib::v3::profile_web_direct_symbol(path))
    })
}

const OFFICIAL_PACKAGE_PATHS: &[&str] = &[
    "official.archive.close",
    "official.archive.compress",
    "official.archive.create",
    "official.archive.decompress",
    "official.archive.entries",
    "official.archive.extract",
    "official.archive.open",
    "official.db.acquire",
    "official.db.close",
    "official.db.connect",
    "official.db.health",
    "official.db.migration.apply",
    "official.db.migration.backup_before_migration",
    "official.db.migration.diff_to_table",
    "official.db.migration.render_summary",
    "official.db.migration.rollback_migration",
    "official.db.migration.validate_migration",
    "official.db.migration.verify_migration",
    "official.db.pool",
    "official.db.query.bind",
    "official.db.query.close",
    "official.db.query.decode",
    "official.db.query.execute",
    "official.db.query.execute_with_args",
    "official.db.query.get",
    "official.db.query.get_bytes",
    "official.db.query.next",
    "official.db.query.parameter",
    "official.db.query.prepare",
    "official.db.query.query",
    "official.db.query.query_with_args",
    "official.db.register_driver",
    "official.db.release",
    "official.db.secret_text",
    "official.db.transaction.begin",
    "official.db.transaction.commit",
    "official.db.transaction.rollback",
    "official.db.transaction.rollback_to",
    "official.db.transaction.savepoint",
    "official.db.transaction.with_transaction",
    "official.encode.mime.finish",
    "official.encode.mime.format_media_type",
    "official.encode.mime.multipart",
    "official.encode.mime.next_part",
    "official.encode.mime.parse_media_type",
    "official.encode.mime.reader",
    "official.encode.mime.write_part",
    "official.encode.toml.decode",
    "official.encode.toml.encode",
    "official.locale.collator",
    "official.locale.compare",
    "official.locale.data_version",
    "official.locale.format_message",
    "official.locale.format_message_with_resolution",
    "official.locale.parse",
    "official.locale.plural_category",
    "official.locale.system",
    "official.time.civil.database_version",
    "official.time.civil.format_iso8601",
    "official.time.civil.format_localized",
    "official.time.civil.in_zone",
    "official.time.civil.load_zone",
    "official.time.civil.local_datetime",
    "official.time.civil.locale_data_version",
    "official.time.civil.parse_rfc3339",
    "official.time.civil.resolve_local",
    "official.time.civil.to_timestamp",
    "official.math.array.broadcast",
    "official.math.correlation",
    "official.math.map",
    "official.math.mean",
    "official.math.quantile",
    "official.math.reduce",
    "official.math.variance",
    "official.net.http.body",
    "official.net.http.body_stream",
    "official.net.http.client",
    "official.net.http.close",
    "official.net.http.get",
    "official.net.http.get_json",
    "official.net.http.header",
    "official.net.http.query",
    "official.net.http.read_body",
    "official.net.http.request",
    "official.net.http.send",
    "official.net.tls.client",
    "official.net.tls.close",
    "official.net.tls.connect",
    "official.net.tls.negotiated_protocol",
    "official.net.tls.peer_certificate",
    "official.net.websocket.close",
    "official.net.websocket.connect",
    "official.net.websocket.ping",
    "official.net.websocket.receive",
    "official.net.websocket.send",
    "official.net.websocket.upgrade",
    "official.observe.bridge.detach",
    "official.observe.bridge.diagnostic_to_log",
    "official.observe.bridge.flush",
    "official.observe.bridge.install",
    "official.observe.bridge.log_to_trace",
    "official.observe.bridge.security_to_audit",
    "official.observe.metric.add",
    "official.observe.metric.counter",
    "official.observe.metric.histogram",
    "official.observe.metric.record",
    "official.observe.shutdown",
    "official.observe.trace.context",
    "official.observe.trace.event",
    "official.observe.trace.extract",
    "official.observe.trace.in_span",
    "official.observe.trace.inject",
    "official.observe.trace.span",
    "official.parse.tooling.concrete_tree",
    "official.parse.tooling.diagnostics",
    "official.parse.tooling.encode_publish_diagnostics",
    "official.parse.tooling.parse_document",
    "official.parse.tooling.source_map",
    "official.parse.tooling.update",
    "official.testing.benchmark.benchmark",
    "official.testing.doctest.discover",
    "official.testing.doctest.run",
    "official.testing.doctest.run_cases",
    "official.testing.fuzz.target",
    "official.testing.property.property",
    "official.testing.property.property_with_shrink",
    "official.testing.property.run",
    "official.testing.property.run_cases",
    "official.testing.snapshot.assert_snapshot",
    "official.text.regex.captures",
    "official.text.regex.compile",
    "official.text.regex.find",
    "official.text.regex.is_match",
    "official.text.regex.options.default",
    "official.text.regex.replace",
    "official.text.regex.run_mode.default",
    "official.text.regex.to_diagnostic",
    "official.text.template.compile",
    "official.text.template.compile_with_capabilities",
    "official.text.template.compile_with_filters",
    "official.text.template.filters.empty",
    "official.text.template.filters.register_pure",
    "official.text.template.filters.register_secure",
    "official.text.template.render",
    "official.text.template.render_to_sink",
    "official.text.template.render_to_sink_with_capabilities",
    "official.text.template.render_with_capabilities",
    "official.text.template.to_diagnostic",
];

const RUNTIME_PROFILE_PATHS: &[&str] = &[
    "profile.host.capability.instantiate",
    "profile.host.capability.manifest",
    "profile.host.capability.query",
    "profile.host.capability.query_detail",
    "profile.host.capability.request",
    "profile.host.capability.require",
    "profile.host.capability.revoke",
    "profile.host.capability.shutdown",
    "profile.host.event.create_loop",
    "profile.host.event.post",
    "profile.host.event.receive",
    "profile.host.event.resume",
    "profile.host.event.suspend",
    "profile.host.event.terminate",
    "profile.net.local.bind",
    "profile.net.local.connect",
    "profile.net.tcp.accept",
    "profile.net.tcp.bind",
    "profile.net.tcp.close",
    "profile.net.tcp.connect",
    "profile.net.tcp.local_address",
    "profile.net.tcp.read",
    "profile.net.tcp.shutdown",
    "profile.net.tcp.write",
    "profile.net.udp.bind",
    "profile.net.udp.close",
    "profile.net.udp.local_address",
    "profile.net.udp.receive_from",
    "profile.net.udp.send_to",
    "profile.package.fetch.cleanup_partial",
    "profile.package.fetch.extract",
    "profile.package.fetch.fetch",
    "profile.package.fetch.find_offline",
    "profile.package.fetch.find_offline_with_evidence",
    "profile.package.fetch.store",
    "profile.package.fetch.store_with_evidence",
    "profile.package.fetch.verify",
    "profile.package.index_from_json",
    "profile.package.lock",
    "profile.package.lock_from_json",
    "profile.package.lock_json",
    "profile.package.read_manifest",
    "profile.package.resolve",
    "profile.package.resolve_with_lock",
    "profile.package.update",
    "profile.package.validate",
    "profile.package.verify_profile",
    "profile.package.write_lockfile",
    "profile.package.security.advisories",
    "profile.package.security.deprecate",
    "profile.package.security.minimum_safe_version",
    "profile.package.security.mutation_result",
    "profile.package.security.promote",
    "profile.package.security.restore",
    "profile.package.security.verify_provenance",
    "profile.package.security.yank",
    "profile.service.form.require_one",
    reml_contracts::stdlib::v3::RESPONSE_STATUS_FROM_INT,
    "profile.service.http.close",
    "profile.service.http.form",
    "profile.service.http.get",
    "profile.service.http.header",
    "profile.service.http.html",
    "profile.service.http.input_error",
    "profile.service.http.json",
    "profile.service.http.json_body",
    "profile.service.http.listen",
    "profile.service.http.post",
    "profile.service.http.query",
    "profile.service.http.read_body",
    "profile.service.http.redirect",
    "profile.service.http.route",
    "profile.service.http.routes",
    "profile.service.http.router",
    "profile.service.http.safe_options",
    "profile.service.http.serve",
    "profile.service.http.serve_at",
    "profile.service.http.text",
    "profile.service.lifecycle.await_stopped",
    "profile.service.lifecycle.begin_drain",
    "profile.service.lifecycle.controller",
    "profile.service.lifecycle.mark_ready",
    "profile.service.lifecycle.readiness",
    "profile.service.lifecycle.request_shutdown",
    "profile.service.supervisor.child",
    "profile.service.supervisor.events",
    "profile.service.supervisor.restart",
    "profile.service.supervisor.shutdown",
    "profile.service.supervisor.start_child",
    "profile.service.supervisor.status",
    "profile.service.supervisor.stop_child",
    "profile.service.supervisor.supervisor",
    "profile.system.signal.cancellation",
    "profile.system.signal.close",
    "profile.system.signal.receive",
    "profile.system.signal.restore",
    "profile.system.signal.subscribe",
    "profile.system.signal.termination",
    "profile.audio.apply_mix",
    "profile.audio.adjust",
    "profile.audio.control",
    "profile.audio.read_block",
    "profile.audio.block_clip",
    "profile.audio.check_graph",
    "profile.audio.synth",
    "profile.audio.bus_gain",
    "profile.audio.close",
    "profile.audio.connect_output",
    "profile.audio.decode",
    "profile.audio.disconnect_output",
    "profile.audio.duck",
    "profile.audio.start_input",
    "profile.audio.input_level",
    "profile.audio.finish_input",
    "profile.audio.save_take",
    "profile.audio.write_chunk",
    "profile.audio.queue_output",
    "profile.audio.waveform",
    "profile.audio.next_frame",
    "profile.audio.offline",
    "profile.audio.open_track",
    "profile.audio.pause_track",
    "profile.audio.remove_track",
    "profile.audio.seek_track",
    "profile.audio.track_position",
    "profile.audio.play",
    "profile.audio.poll",
    "profile.audio.pump",
    "profile.audio.release",
    "profile.audio.render_wav",
    "profile.audio.stop",
    "profile.audio.stop_all",
    "profile.audio.wait_output",
    "profile.audio.wake_at_remaining",
    "profile.gpu.affine_into",
    "profile.gpu.close",
    "profile.gpu.devices",
    "profile.gpu.download",
    "profile.gpu.open",
    "profile.gpu.submit",
    "profile.gpu.upload",
    "profile.gpu.wait",
    "profile.gpu.with_device",
    "profile.gpu.zeros",
    "profile.gui.accessibility",
    "profile.gui.activate",
    "profile.gui.application",
    "profile.gui.clipboard",
    "profile.gui.close",
    "profile.gui.controls",
    "profile.gui.tree",
    "profile.gui.compose",
    "profile.gui.layer",
    "profile.gui.dispatch",
    "profile.gui.events",
    "profile.gui.fill",
    "profile.gui.configure_game",
    "profile.gui.game_frame",
    "profile.gui.paint_image",
    "profile.gui.paint_scene",
    "profile.gui.paint_text",
    "profile.gui.stop_game",
    "profile.gui.notify",
    "profile.gui.receive",
    "profile.gui.redraw",
    "profile.gui.request_close",
    "profile.gui.resolve_close",
    "profile.gui.select_renderer",
    "profile.gui.set_revision",
    "profile.gui.window",
    "profile.gui.window_key",
    "profile.gui.with_frame",
    "profile.media.decode",
    "profile.media.decoder",
    "profile.media.decoders",
    "profile.media.finish",
    "profile.web.abort",
    "profile.web.body_stream",
    "profile.web.clone",
    "profile.web.fetch",
    "profile.web.load",
    "profile.web.parse_url",
    "profile.web.storage",
    "profile.web.store",
    "std.platform.adapter",
    "std.platform.capability",
    "std.platform.capability_detail",
    "std.platform.close",
    "std.platform.invoke",
    "std.platform.open",
    "std.platform.require",
];
