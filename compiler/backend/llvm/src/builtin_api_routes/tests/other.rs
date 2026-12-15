//! Tests route outputs and boundaries for the remaining builtin families.
use super::*;

#[test]
fn portable_observability_resolves_to_eight_direct_symbols() {
    for operation in [
        "debug", "emit", "error", "event", "field", "flush", "info", "warn",
    ] {
        let path = format!("std.observability.log.{operation}");
        // The leveled entry points moved to the v2 ABI; the rest keep v1.
        let version = match operation {
            "debug" | "emit" | "info" | "warn" => "v2",
            _ => "v1",
        };
        let expected = format!("reml_std_observability_log_{operation}_{version}");
        assert_eq!(
            resolve_direct_symbol(StdApiId::from_canonical_path(&path)),
            Some(expected.as_str()),
            "{path}"
        );
    }
}

#[test]
fn encode_values_have_direct_routes() {
    let expected = reml_contracts::stdlib::v3::encode_catalog_contract()
        .execution
        .len();
    assert_eq!(generated_v3_encode::ROUTES.len(), expected);
    assert_eq!(
        generated_v3_encode::ROUTES
            .iter()
            .filter(|route| route.route == "direct_native")
            .count(),
        expected
    );
    assert_eq!(
        generated_v3_encode::ROUTES
            .iter()
            .filter(|route| route.route == "unsupported")
            .count(),
        0
    );
    for (path, symbol) in [
        ("std.encode.json.array", "reml_std_encode_json_array_v1"),
        ("std.encode.json.bool", "reml_std_encode_json_bool_v1"),
        ("std.encode.json.null", "reml_std_encode_json_null_v1"),
        ("std.encode.json.number", "reml_std_encode_json_number_v1"),
        ("std.encode.json.object", "reml_std_encode_json_object_v1"),
        ("std.encode.json.string", "reml_std_encode_json_string_v1"),
        (
            "std.encode.manifest.declared_effects",
            "reml_std_encode_manifest_declared_effects_v1",
        ),
        (
            "std.encode.manifest.iter_dsl",
            "reml_std_encode_manifest_iter_dsl_v1",
        ),
        (
            "std.encode.manifest.prepare_manifest",
            "reml_std_encode_manifest_prepare_manifest_v1",
        ),
        (
            "std.encode.manifest.as_manifest",
            "reml_std_encode_manifest_as_manifest_v1",
        ),
        (
            "std.encode.base64.decode",
            "reml_std_encode_base64_decode_v1",
        ),
        ("std.encode.binary.write", "reml_std_encode_binary_write_v1"),
        ("std.encode.csv.reader", "reml_std_encode_csv_reader_v2"),
        ("std.encode.json.encoder", "reml_std_encode_json_encoder_v1"),
        ("std.encode.json.parse", "reml_std_encode_json_parse_v1"),
        ("std.encode.json.read", "reml_std_encode_json_read_v1"),
        ("std.encode.json.write", "reml_std_encode_json_write_v1"),
        (
            "std.encode.schema.merge_patches",
            "reml_std_encode_schema_merge_patches_v1",
        ),
        (
            "std.encode.schema.prepare_mapping",
            "reml_std_encode_schema_prepare_mapping_v1",
        ),
        (
            "std.encode.schema.apply_mapping",
            "reml_std_encode_schema_apply_mapping_v1",
        ),
        (
            "std.encode.schema.transform_data",
            "reml_std_encode_schema_transform_data_v2",
        ),
        (
            "std.encode.json.stringify",
            "reml_std_encode_json_stringify_v1",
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
fn pilot_symbol_resolves_using_only_generated_routes() {
    for (id, canonical_path, route, _) in generated_v3_routes() {
        if route != "direct_native" {
            continue;
        }
        assert!(
            resolve_direct_symbol(StdApiId(id)).is_some(),
            "{canonical_path}"
        );
    }
}

#[test]
fn slot_and_collect_list_resolve_using_only_generated_routes() {
    for path in [
        "std.collections.iter.collect_list",
        "std.collections.slot.new",
        "std.collections.slot.share",
        "std.collections.slot.get",
        "std.collections.slot.set",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            resolve_direct_symbol(id).is_some(),
            "generated route missing: {path}"
        );
    }
}

#[test]
fn encode_schema_resolves_to_generated_direct_symbols() {
    let id = StdApiId::from_canonical_path("std.encode.schema.schema");
    assert_eq!(unsupported_encode_api(id), None);
    assert_eq!(
        resolve_direct_symbol(id),
        Some("reml_std_encode_schema_schema_v1")
    );
    assert!(unsupported_encode_api(StdApiId::from_canonical_path("std.path.path")).is_none());
}

#[test]
fn encode_routes_including_codecs_resolve_to_generated_direct_symbols() {
    let direct = generated_v3_encode::ROUTES
        .iter()
        .filter(|entry| entry.route == "direct_native")
        .collect::<Vec<_>>();
    assert_eq!(
        direct.len(),
        reml_contracts::stdlib::v3::encode_catalog_contract()
            .artifact_abis
            .len()
    );
    assert_eq!(
        generated_v3_encode::ROUTES
            .iter()
            .filter(|entry| entry.route == "unsupported")
            .count(),
        0
    );
    for route in direct {
        assert_eq!(
            resolve_direct_symbol(StdApiId(route.id)),
            route.symbol,
            "{}",
            route.canonical_path
        );
    }
}
