//! Tests route contract precedence, rejected inputs, and boundaries.
use super::*;

#[test]
fn all_generated_routes_preserve_custom_and_direct_resolution_priority() {
    let mut actual = Vec::new();
    macro_rules! collect_routes {
        ($family:ident) => {
            for route in $family::ROUTES {
                actual.push(serde_json::json!({"family":stringify!($family), "id":route.id, "path":route.canonical_path, "route":route.route, "builtin":format!("{:?}", resolve(StdApiId(route.id))), "direct":resolve_direct_symbol(StdApiId(route.id))}));
            }
        };
    }
    collect_routes!(generated_v3_collections);
    collect_routes!(generated_v3_concurrency);
    collect_routes!(generated_v3_db);
    collect_routes!(generated_v3_encode);
    collect_routes!(generated_v3_errors);
    collect_routes!(generated_v3_interop);
    collect_routes!(generated_v3_interop_platform);
    collect_routes!(generated_v3_io);
    collect_routes!(generated_v3_math);
    collect_routes!(generated_v3_net);
    collect_routes!(generated_v3_observability);
    collect_routes!(generated_v3_parse);
    collect_routes!(generated_v3_path);
    collect_routes!(generated_v3_platform);
    collect_routes!(generated_v3_random_crypto_identity);
    collect_routes!(generated_v3_system);
    collect_routes!(generated_v3_testing_tooling);
    collect_routes!(generated_v3_text);
    collect_routes!(generated_v3_time);
    collect_routes!(generated_v3_tools);

    for id in [
        0,
        u64::MAX,
        StdApiId::from_canonical_path("std.missing.unregistered").0,
    ] {
        actual.push(serde_json::json!({"unknown_id":id, "builtin":format!("{:?}",resolve(StdApiId(id))), "direct":resolve_direct_symbol(StdApiId(id))}));
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/all_generated_route_resolution.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
