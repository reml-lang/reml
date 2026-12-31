//! Tests error route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn errors_custom_routes_keep_generated_hooks_and_abi_references() {
    assert_eq!(
        generated_v3_errors::ROUTES
            .iter()
            .filter(|route| route.route == "custom_llvm")
            .count(),
        11
    );
    assert_eq!(
        generated_v3_errors::ROUTES
            .iter()
            .filter(|route| route.abi_key.is_some())
            .count(),
        15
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
fn option_and_result_routes_keep_their_hooks_and_abi_references() {
    let routes: Vec<_> = generated_v3_builtin::ROUTES
        .iter()
        .filter(|route| {
            route.canonical_path.starts_with("base.builtin.option.")
                || route.canonical_path.starts_with("base.builtin.result.")
        })
        .collect();
    assert_eq!(routes.len(), 13);
    for route in routes {
        assert_eq!(route.route, "custom_llvm", "{}", route.canonical_path);
        assert!(route.abi_key.is_some(), "{}", route.canonical_path);
        assert!(
            resolve(StdApiId(route.id)).is_some(),
            "{}",
            route.canonical_path
        );
    }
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
