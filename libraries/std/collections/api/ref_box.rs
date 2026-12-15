//! 標準の `Box<T>` 型の公開契約。

use super::*;
use crate::stdlib::{FrontendBinding, Stability, StdlibCategory, TypeParameter};

pub fn catalog_contract() -> StdlibContractV3 {
    StdlibContractV3 {
        surfaces: vec![type_surface()],
        frontend: vec![type_frontend()],
        ..StdlibContractV3::default()
    }
}

fn type_surface() -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, "Box"),
        canonical_path: "Box".into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "prelude".into(),
        catalog_family: "collections".into(),
        subfamily: Some("ref_box".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "runtime/native/src/std_collections_exports.c::reml_box_t".into(),
            },
        }),
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}

fn type_frontend() -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, "Box"),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_remains_a_public_type() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 1);
        assert_eq!(contract.surfaces[0].canonical_path, "Box");
    }
}
