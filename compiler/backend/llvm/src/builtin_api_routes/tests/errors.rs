//! Tests error route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn errors_custom_routes_keep_generated_hooks_and_abi_references() {
    assert_eq!(generated_v3_errors::ROUTES.len(), 37);
    assert_eq!(
        generated_v3_errors::ROUTES
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        27
    );
    assert_eq!(
        generated_v3_errors::ROUTES
            .iter()
            .filter(|route| route.abi_key.is_some())
            .count(),
        35
    );
    for route in generated_v3_errors::ROUTES
        .iter()
        .filter(|route| route.route == "custom_llvm")
    {
        assert!(
            resolve(StdApiId(route.id)).is_some(),
            "{}",
            route.canonical_path
        );
        assert_eq!(
            unsupported_errors_api(StdApiId(route.id)),
            None,
            "{}",
            route.canonical_path
        );
    }
    let builder =
        resolve_type_lifecycle("DiagnosticBuilder").expect("DiagnosticBuilder unique lifecycle");
    assert!(builder.is_declared_unique_pointer());
    assert_eq!(
        builder.release_symbol,
        Some("reml_std_errors_diagnostic_builder_release_v1")
    );
}

#[test]
fn errors_from_error_and_from_str_resolve_to_the_same_typed_route() {
    for path in [
        "std.errors.diagnostic.from_error",
        "std.errors.diagnostic.from_str",
    ] {
        assert_eq!(
            resolve(StdApiId::from_canonical_path(path)),
            Some(BuiltinCallKind::DiagnosticFromError)
        );
        assert_eq!(
            unsupported_errors_api(StdApiId::from_canonical_path(path)),
            None
        );
    }
    assert!(unsupported_errors_api(StdApiId::from_canonical_path("std.path.path")).is_none());
}
