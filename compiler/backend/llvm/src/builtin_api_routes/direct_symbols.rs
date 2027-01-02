//! Prefers generated direct symbols and classifies canonical official package and profile symbols.
use super::{
    generated_v3_audio, generated_v3_builtin, generated_v3_cli, generated_v3_collections,
    generated_v3_concurrency, generated_v3_encode, generated_v3_errors, generated_v3_gpu,
    generated_v3_gui, generated_v3_image, generated_v3_interop, generated_v3_interop_platform,
    generated_v3_io, generated_v3_log, generated_v3_math, generated_v3_net, generated_v3_os,
    generated_v3_parse, generated_v3_path, generated_v3_random_crypto_identity,
    generated_v3_testing_tooling, generated_v3_text, generated_v3_time,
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
/// P50 migrated the CLI and `std.os` APIs to the v3 single-writer route.
fn resolve_system_direct_symbol(id: StdApiId) -> Option<&'static str> {
    generated_v3_cli::resolve_direct_symbol(id.0)
        .or_else(|| generated_v3_os::resolve_direct_symbol(id.0))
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
    generated_v3_builtin::resolve_direct_symbol(id.0)
        .or_else(|| generated_v3_collections::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_concurrency::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_encode::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_errors::resolve_direct_symbol(id.0))
        .or_else(|| resolve_io_direct_symbol(id))
        .or_else(|| generated_v3_gpu::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_audio::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_gui::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_image::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_interop::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_interop_platform::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_math::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_net::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_log::resolve_direct_symbol(id.0))
        .or_else(|| resolve_path_direct_symbol(id))
        .or_else(|| generated_v3_parse::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_random_crypto_identity::resolve_direct_symbol(id.0))
        .or_else(|| resolve_system_direct_symbol(id))
        .or_else(|| generated_v3_testing_tooling::resolve_direct_symbol(id.0))
        .or_else(|| generated_v3_time::resolve_direct_symbol(id.0))
        .or_else(|| resolve_text_direct_symbol(id))
        // Keep official package IDs separate from generated core routes. Use this catalog only for
        // `StdApiId` values that the frontend assigned from resolved package artifacts.
        .or_else(|| resolve_official_package_direct_symbol(id))
        // Keep runtime-profile APIs separate from generated core routes. Connect only IDs issued
        // from resolved provider artifacts to the versioned profile ABI.
        .or_else(|| resolve_runtime_profile_direct_symbol(id))
}

pub(super) fn resolve_official_package_direct_symbol(id: StdApiId) -> Option<&'static str> {
    for (logical_path, package_path) in [(
        "std.text.template.to_diagnostic",
        "official.text.template.to_diagnostic",
    )] {
        if id == StdApiId::from_canonical_path(logical_path) {
            return reml_contracts::stdlib::v3::official_text_direct_symbol(package_path);
        }
    }

    OFFICIAL_PACKAGE_PATHS.iter().find_map(|path| {
        (id == StdApiId::from_canonical_path(path))
            .then(|| {
                reml_contracts::stdlib::v3::official_encoding_direct_symbol(path)
                    .or_else(|| reml_contracts::stdlib::v3::official_locale_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_time_direct_symbol(path))
                    .or_else(|| reml_contracts::stdlib::v3::official_math_direct_symbol(path))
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
        reml_contracts::stdlib::v3::profile_service_direct_symbol(path)
    })
}

const OFFICIAL_PACKAGE_PATHS: &[&str] = &[
    "official.archive.close",
    "official.archive.entries",
    "official.archive.extract",
    "official.archive.open",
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
    "official.testing.property.property",
    "official.testing.property.property_with_shrink",
    "official.testing.property.run",
    "official.testing.property.run_cases",
    "official.testing.snapshot.assert_snapshot",
    "official.text.template.compile",
    "official.text.template.compile_with_filters",
    "official.text.template.filters.empty",
    "official.text.template.filters.register_pure",
    "official.text.template.render",
    "official.text.template.render_to_sink",
    "official.text.template.to_diagnostic",
];

const RUNTIME_PROFILE_PATHS: &[&str] = &[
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
];
