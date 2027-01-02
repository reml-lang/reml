//! Tests interop route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn official_encoding_resolves_to_separate_versioned_package_symbols() {
    for (path, symbol) in [
        ("official.archive.close", "reml_official_archive_close_v2"),
        (
            "official.archive.entries",
            "reml_official_archive_entries_v2",
        ),
        (
            "official.archive.extract",
            "reml_official_archive_extract_v2",
        ),
        ("official.archive.open", "reml_official_archive_open_v2"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
    assert!(generated_v3_encode::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("official.archive.")));
    assert!(generated_v3_io::ROUTES
        .iter()
        .all(|route| !route.canonical_path.starts_with("official.archive.")));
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
    for ty in ["PropertyTest"] {
        let lifecycle = resolve_type_lifecycle(ty).expect(ty);
        assert!(lifecycle.is_declared_unique_pointer(), "{ty}");
        assert_eq!(
            lifecycle.release_symbol,
            Some("reml_official_testing_value_release_v1")
        );
    }
    for ty in [
        "TestReport",
        "std.test.TestReport",
        "official.testing.TestReport",
        "Result<Unit, std.test.TestFailure>",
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
fn official_text_resolves_to_versioned_symbols() {
    for (path, symbol) in [
        (
            "official.text.template.compile",
            "reml_official_text_template_compile_v1",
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
            "official.text.template.render",
            "reml_official_text_template_render_v1",
        ),
        (
            "official.text.template.render_to_sink",
            "reml_official_text_template_render_to_sink_v1",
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
    for ty in ["Template", "TemplateFilters"] {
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
    let ty = "Result<Str, TemplateError>";
    let lifecycle = resolve_type_lifecycle(ty).expect(ty);
    assert!(lifecycle.is_declared_unique_pointer());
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
        14
    );
    assert_eq!(
        generated_v3_interop::ROUTES
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        2
    );
    assert_eq!(
        unsupported_interop_api(StdApiId::from_canonical_path("std.c.raw.addr_of")),
        None
    );
    for path in [
        "std.c.raw.debug_repr",
        "std.c.raw.check_alignment",
        "std.c.raw.bounds_check",
        "std.c.raw.read",
        "std.c.raw.copy_to",
        "std.c.raw.copy_nonoverlapping",
        "std.c.raw.fill",
        "std.c.raw.read_unaligned",
        "std.c.raw.require_non_null",
        "std.c.raw.write",
        "std.c.raw.write_unaligned",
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
fn every_intrinsic_has_its_own_lowering() {
    assert_eq!(generated_v3_intrinsics::ROUTES.len(), 48);
    for route in generated_v3_intrinsics::ROUTES {
        let id = StdApiId(route.id);
        assert_eq!(route.route, "custom_llvm", "{}", route.canonical_path);
        match resolve(id) {
            // The backend generates the code itself.
            Some(BuiltinCallKind::CPointer(_)) => {
                assert_eq!(route.symbol, None, "{}", route.canonical_path);
            }
            kind => assert!(
                kind.is_some_and(crate::codegen::builtin::math::handles),
                "{}",
                route.canonical_path
            ),
        }
    }
}

#[test]
fn interop_platform_routes_are_direct() {
    for route in generated_v3_interop_platform::ROUTES {
        let expected_symbol = match route.canonical_path {
            "std.c.ffi.arena" => Some("reml_std_interop_ffi_arena_v1"),
            "std.c.ffi.bind_verified" => Some("reml_std_interop_ffi_bind_verified_v1"),
            "std.c.ffi.call_verified" => Some("reml_std_interop_ffi_call_verified_v1"),
            "std.c.ffi.call" => Some("reml_std_interop_ffi_call_v2"),
            "std.c.ffi.load" => Some("reml_std_interop_ffi_load_v2"),
            "std.c.ffi.close" => Some("reml_std_interop_ffi_close_v2"),
            "std.c.ffi.symbol" => Some("reml_std_interop_ffi_symbol_v2"),
            "std.c.ffi.marshal" => Some("reml_std_interop_ffi_marshal_v1"),
            "std.c.ffi.unmarshal" => Some("reml_std_interop_ffi_unmarshal_v1"),
            "std.c.resource.borrow" => Some("reml_std_interop_resource_borrow_v1"),
            "std.c.resource.close" => Some("reml_std_interop_resource_close_v1"),
            "std.c.resource.is_closed" => Some("reml_std_interop_resource_is_closed_v1"),
            "std.c.resource.limit" => Some("reml_std_interop_resource_limit_v1"),
            "std.c.resource.owned" => Some("reml_std_interop_resource_owned_v1"),
            "std.c.resource.transfer" => Some("reml_std_interop_resource_transfer_v1"),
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
