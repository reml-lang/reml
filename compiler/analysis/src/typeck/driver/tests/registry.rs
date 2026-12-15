//! Regression tests for the frontend registry.
use super::*;

#[test]
fn implementation_api_registry_inventory_dump() {
    let env = prelude_env();
    let mut values = env.audit_local_binding_names();
    let mut types = env.audit_local_type_decl_names();
    let mut constructors = env.audit_local_type_constructor_names();
    let mut value_surfaces = env.audit_local_binding_surfaces();
    let mut type_surfaces = env.audit_local_type_decl_surfaces();
    let mut constructor_surfaces = env.audit_local_type_constructor_surfaces();
    values.sort();
    types.sort();
    constructors.sort();
    value_surfaces.sort_by(|left, right| left.name.cmp(&right.name));
    type_surfaces.sort_by(|left, right| left.name.cmp(&right.name));
    constructor_surfaces.sort_by(|left, right| left.name.cmp(&right.name));

    assert!(
        !values.is_empty(),
        "stdlib value inventory must not be empty"
    );
    assert!(!types.is_empty(), "stdlib type inventory must not be empty");

    if let Ok(path) = std::env::var("REML_IMPL_API_AUDIT_OUT") {
        let payload = serde_json::json!({
            "values": values,
            "types": types,
            "constructors": constructors,
            "valueSurfaces": value_surfaces,
            "typeSurfaces": type_surfaces,
            "constructorSurfaces": constructor_surfaces,
        });
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&payload).expect("serialize registry inventory"),
        )
        .expect("write registry inventory");
    }
}

#[test]
fn all_physical_manifest_entries_match_the_frontend_registry() {
    let env = prelude_env();
    let manifest = manifest();
    validate_manifest(&manifest).expect("checked-in manifestは有効であること");

    let registry_values = env
        .audit_local_binding_surfaces()
        .into_iter()
        .map(|entry| entry.name)
        .collect::<BTreeSet<_>>();
    let registry_types = env
        .audit_local_type_decl_surfaces()
        .into_iter()
        .map(|entry| entry.name)
        .collect::<BTreeSet<_>>();
    let registry_constructors = env
        .audit_local_type_constructor_surfaces()
        .into_iter()
        .filter(|entry| {
            entry.metadata.role == SurfaceRole::PreludeBuiltin
                && entry.metadata.canonical_name.as_ref() == Some(&entry.name)
        })
        .map(|entry| entry.name)
        .collect::<BTreeSet<_>>();

    let manifest_paths = |category| {
        manifest
            .entries
            .iter()
            .filter(|entry| entry.category == category)
            .map(|entry| entry.source_path.clone())
            .collect::<BTreeSet<_>>()
    };
    assert!(manifest_paths(StdApiCategory::Value).is_subset(&registry_values));
    assert!(manifest_paths(StdApiCategory::Type).is_subset(&registry_types));
    let constructor_paths = manifest_paths(StdApiCategory::Constructor);
    assert!(constructor_paths.iter().all(|path| !path.contains("::")));
    assert!(constructor_paths.is_subset(&registry_constructors));
}
