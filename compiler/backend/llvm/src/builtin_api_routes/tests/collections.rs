//! Tests successful, unsupported, and boundary cases for collection routes.
use super::*;

#[test]
fn collections_list_classifies_29_direct_and_no_unsupported_routes() {
    let list_routes = generated_v3_collections::ROUTES
        .iter()
        .filter(|route| route.canonical_path.starts_with("std.collections.list."))
        .collect::<Vec<_>>();
    assert_eq!(list_routes.len(), 29);
    assert_eq!(
        list_routes
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        29
    );
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path(
            "std.collections.list.singleton"
        )),
        Some("reml_std_collections_list_singleton")
    );
    assert_eq!(
        list_routes
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        0
    );
}

#[test]
fn collections_map_resolves_six_direct_routes_and_one_custom_hook() {
    for (path, symbol) in [
        (
            "std.collections.map.contains_key",
            "reml_std_collections_map_contains_key",
        ),
        (
            "std.collections.map.from_list",
            "reml_std_collections_map_from_list",
        ),
        (
            "std.collections.map.from_pairs",
            "reml_std_collections_map_from_pairs",
        ),
        ("std.collections.map.get", "reml_std_collections_map_get"),
        (
            "std.collections.map.insert",
            "reml_std_collections_map_insert",
        ),
    ] {
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(path)),
            Some(symbol),
            "{path}"
        );
    }
    assert_eq!(
        resolve(StdApiId::from_canonical_path("std.collections.map.empty")),
        Some(BuiltinCallKind::MapEmpty)
    );
}

#[test]
fn collections_iter_classifies_22_direct_routes_and_three_custom_hooks() {
    let iter_routes = generated_v3_collections::ROUTES
        .iter()
        .filter(|route| route.canonical_path.starts_with("std.collections.iter."))
        .collect::<Vec<_>>();
    assert_eq!(iter_routes.len(), 25);
    assert_eq!(
        iter_routes
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        22
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path("std.collections.iter.fold")),
        Some(BuiltinCallKind::IterFold)
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path(
            "std.collections.iter.collect"
        )),
        Some(BuiltinCallKind::IterCollect)
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path(
            "std.collections.iter.try_collect"
        )),
        Some(BuiltinCallKind::IterTryCollect)
    );
    assert_eq!(
        iter_routes
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        3
    );
    assert_eq!(
        iter_routes
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        0
    );
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path(
            "std.collections.iter.from_generator"
        )),
        Some("reml_std_collections_iter_from_generator")
    );
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path(
            "std.collections.iter.flat_map"
        )),
        Some("reml_std_collections_iter_flat_map")
    );
    for (path, symbol) in [
        (
            "std.collections.iter.collect_buffer",
            "reml_std_collections_iter_collect_buffer_v1",
        ),
        (
            "std.collections.iter.collect_map",
            "reml_std_collections_iter_collect_map",
        ),
        (
            "std.collections.iter.collect_set",
            "reml_std_collections_iter_collect_set",
        ),
        (
            "std.collections.iter.collect_table",
            "reml_std_collections_iter_collect_table_v2",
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
fn collections_containers_classify_direct_empty_and_unsupported_routes() {
    let routes = generated_v3_collections::ROUTES
        .iter()
        .filter(|route| {
            ["map", "set", "table"].iter().any(|family| {
                route
                    .canonical_path
                    .starts_with(&format!("std.collections.{family}."))
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(routes.len(), 32);
    assert_eq!(
        routes
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        27
    );
    assert_eq!(
        routes
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        4
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path("std.collections.map.empty")),
        Some(BuiltinCallKind::MapEmpty)
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path(
            "std.collections.map.empty_map"
        )),
        Some(BuiltinCallKind::MapEmptyMap)
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path("std.collections.set.empty")),
        Some(BuiltinCallKind::SetEmpty)
    );
    assert_eq!(
        resolve(StdApiId::from_canonical_path(
            "std.collections.set.empty_set"
        )),
        Some(BuiltinCallKind::SetEmptySet)
    );
    assert_eq!(
        routes
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        1
    );
    assert_eq!(
        resolve_direct_symbol(StdApiId::from_canonical_path(
            "std.collections.map.from_pairs"
        )),
        Some("reml_std_collections_map_from_pairs")
    );
}

#[test]
fn map_to_list_slot_operations_and_set_contains_resolve_to_direct_symbols() {
    for (path, symbol) in [
        (
            "std.collections.map.to_list",
            "reml_std_collections_map_to_list",
        ),
        ("std.collections.slot.new", "reml_slot_new_checked_v1"),
        ("std.collections.slot.share", "reml_slot_share_checked_v1"),
        ("std.collections.slot.get", "reml_slot_get_checked_v1"),
        ("std.collections.slot.set", "reml_slot_set_checked_v1"),
        (
            "std.collections.set.contains",
            "reml_std_collections_set_contains",
        ),
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn set_empty_uses_a_custom_hook_and_set_and_table_operations_use_direct_symbols() {
    let empty_id = StdApiId::from_canonical_path("std.collections.set.empty");
    assert_eq!(resolve(empty_id), Some(BuiltinCallKind::SetEmpty));
    assert!(resolve_direct_symbol(empty_id).is_none());
    for (path, symbol) in [
        (
            "std.collections.set.difference",
            "reml_std_collections_set_difference",
        ),
        (
            "std.collections.set.from_list",
            "reml_std_collections_set_from_list",
        ),
        (
            "std.collections.set.insert",
            "reml_std_collections_set_insert",
        ),
        (
            "std.collections.set.is_empty",
            "reml_std_collections_set_is_empty",
        ),
        ("std.collections.set.len", "reml_std_collections_set_len"),
        (
            "std.collections.set.to_list",
            "reml_std_collections_set_to_list",
        ),
        (
            "std.collections.table.insert",
            "reml_table_insert_checked_v2",
        ),
        ("std.collections.table.iter", "reml_table_iter_checked_v2"),
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn table_operations_resolve_to_direct_symbols() {
    for (path, symbol) in [
        (
            "std.collections.table.load_csv",
            "reml_std_collections_table_load_csv_v2",
        ),
        (
            "std.collections.table.load_csv_with_header",
            "reml_std_collections_table_load_csv_with_header_v2",
        ),
        (
            "std.collections.table.new_table",
            "reml_table_new_checked_v2",
        ),
        (
            "std.collections.table.remove",
            "reml_table_remove_checked_v2",
        ),
        (
            "std.collections.table.freeze",
            "reml_table_freeze_checked_v2",
        ),
        ("std.collections.table.share", "reml_table_share_checked_v2"),
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(resolve_direct_symbol(id), Some(symbol), "{path}");
    }
}

#[test]
fn retired_storage_operations_have_no_direct_symbol() {
    for path in [
        "std.collections.cell.new_cell",
        "std.collections.cell.get",
        "std.collections.cell.set",
        "std.collections.ref.new_ref",
        "std.collections.ref.clone_ref",
        "std.collections.ref.get",
        "std.collections.ref.set",
        "std.collections.vec.new",
        "std.collections.vec.push",
        "std.collections.vec.pop",
        "std.collections.vec.with_capacity",
        "std.collections.vec.collect_from",
        "std.collections.table.to_map",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(resolve_direct_symbol(id).is_none(), "{path}");
        assert!(
            reml_contracts::stdlib_api::retired_collection_message(id).is_some(),
            "{path}"
        );
    }
}

#[test]
fn collections_collectors_resolve_to_generated_direct_symbols() {
    for path in [
        "std.collections.iter.collect_list",
        "std.collections.iter.collect_buffer",
        "std.collections.iter.collect_map",
        "std.collections.iter.collect_set",
        "std.collections.iter.collect_table",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(unsupported_collections_api(id).is_none(), "{path}");
        assert!(resolve_direct_symbol(id).is_some(), "{path}");
    }
}
