//! Tests I/O route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn tools_routes_resolve_forty_one_providers_and_one_unsupported_entry_from_generated_projection() {
    assert_eq!(generated_v3_tools::ROUTES.len(), 42);
    assert_eq!(
        generated_v3_tools::ROUTES
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        5
    );
    assert_eq!(
        generated_v3_tools::ROUTES
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        36
    );
    assert_eq!(
        generated_v3_tools::ROUTES
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        1
    );
    assert_eq!(
        unsupported_tools_api(StdApiId::from_canonical_path(
            "std.tools.ContextBridge::inherit"
        )),
        Some("std.tools.ContextBridge::inherit")
    );
    for route in generated_v3_tools::ROUTES
        .iter()
        .filter(|route| route.route == "custom_llvm")
    {
        assert!(
            resolve(StdApiId(route.id)).is_some(),
            "{}",
            route.canonical_path
        );
    }
    for route in generated_v3_tools::ROUTES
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
}

#[test]
fn net_routes_resolve_providers_from_generated_projection() {
    assert_eq!(generated_v3_net::ROUTES.len(), 26);
    assert!(generated_v3_net::ROUTES
        .iter()
        .all(|route| route.route == "direct_native"));
    for route in generated_v3_net::ROUTES {
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
    for (path, symbol) in [
        (
            "std.net.addr.format_socket",
            "reml_std_net_addr_format_socket_v1",
        ),
        ("std.net.addr.parse_ip", "reml_std_net_addr_parse_ip_v1"),
        (
            "std.net.addr.parse_socket",
            "reml_std_net_addr_parse_socket_v1",
        ),
        ("std.net.naming.resolve", "reml_std_net_naming_resolve_v1"),
        (
            "std.net.naming.resolve_async",
            "reml_std_net_naming_resolve_async_v1",
        ),
        (
            "std.net.naming.error_kind",
            "reml_std_net_naming_error_kind_v1",
        ),
        ("std.net.naming.reverse", "reml_std_net_naming_reverse_v1"),
        ("std.net.url.resolve", "reml_std_net_url_resolve_v1"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}

#[test]
fn pilot_direct_routes_resolve_from_generated_projection() {
    for (id, canonical_path, route, symbol) in generated_v3_routes() {
        if route != "direct_native" {
            continue;
        }
        assert_eq!(route, "direct_native");
        assert_eq!(
            resolve_direct_symbol(StdApiId(id)),
            symbol,
            "{}",
            canonical_path
        );
    }
}

#[test]
fn seven_db_direct_routes_resolve_from_generated_projection() {
    for (path, symbol) in [
        (
            "std.db.migration.validate_migration",
            "Migration_u002Evalidate_migration",
        ),
        (
            "std.db.migration.estimate_migration_cost",
            "Migration_u002Eestimate_migration_cost",
        ),
        (
            "std.db.migration.backup_before_migration",
            "Migration_u002Ebackup_before_migration",
        ),
        (
            "std.db.migration.rollback_migration",
            "Migration_u002Erollback_migration",
        ),
        (
            "std.db.migration.verify_migration",
            "Migration_u002Everify_migration",
        ),
        (
            "std.db.migration.render_summary",
            "Migration_u002Erender_summary",
        ),
        (
            "std.db.migration.diff_to_table",
            "reml_std_db_migration_diff_to_table_v2",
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
fn io_print_functions_resolve_to_typed_result_providers() {
    for (path, symbol) in [
        ("std.io.print", "reml_std_io_print"),
        ("std.io.println", "reml_std_io_println"),
        ("std.io.eprintln", "reml_std_io_eprintln"),
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(resolve(id), None);
        assert_eq!(resolve_direct_symbol(id), Some(symbol));
    }
}

#[test]
fn third_io_stream_batch_resolves_five_custom_hooks_and_three_direct_routes() {
    for (path, expected) in [
        ("std.io.stream.flush", BuiltinCallKind::IoStreamFlush),
        ("std.io.stream.read", BuiltinCallKind::IoStreamRead),
        (
            "std.io.stream.read_exact",
            BuiltinCallKind::IoStreamReadExact,
        ),
        ("std.io.stream.write", BuiltinCallKind::IoStreamWrite),
        ("std.io.stream.write_all", BuiltinCallKind::IoStreamWriteAll),
    ] {
        assert_eq!(resolve(StdApiId::from_canonical_path(path)), Some(expected));
    }
    for (path, symbol) in [
        (
            "std.io.stream.open_reader",
            "reml_std_io_stream_open_reader",
        ),
        (
            "std.io.stream.open_writer",
            "reml_std_io_stream_open_writer",
        ),
        ("std.io.write_bytes", "reml_std_io_write_bytes"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol)
        );
    }
}

#[test]
fn io_open_and_create_resolve_to_generated_native_symbols() {
    for (path, symbol) in [
        ("std.io.open", "reml_std_io_open"),
        ("std.io.create", "reml_std_io_create"),
    ] {
        let id = StdApiId::from_canonical_path(path);
        let route = generated_v3_io::ROUTES
            .iter()
            .find(|entry| entry.id == id.0)
            .expect("generated io route");
        assert_eq!(route.route, "direct_native");
        assert_eq!(resolve_direct_symbol(id), Some(symbol));
    }
}

#[test]
fn io_direct_routes_resolve_to_generated_abi_symbols() {
    let direct = generated_v3_io::ROUTES
        .iter()
        .filter(|entry| entry.route == "direct_native")
        .collect::<Vec<_>>();
    assert_eq!(direct.len(), 54);
    for route in direct {
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
    assert_eq!(
        generated_v3_io::ROUTES
            .iter()
            .filter(|entry| entry.route == "unsupported")
            .count(),
        0
    );
}

#[test]
fn only_canonical_io_names_resolve_to_generated_symbols() {
    for (canonical, retired, symbol) in [
        ("std.io.stream.copy", "std.io.copy", "reml_std_io_copy"),
        (
            "std.io.fs.metadata",
            "std.io.metadata",
            "reml_std_io_metadata",
        ),
        ("std.io.fs.remove", "std.io.remove", "reml_std_io_fs_remove"),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(canonical)),
            Some(symbol)
        );
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(retired)),
            None
        );
    }
    assert!(unsupported_io_api(StdApiId::from_canonical_path("std.io.fs.remove")).is_none());
}
