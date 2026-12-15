//! Groups declarations left in the old type registry into bounded units by owning family.

use super::*;
use crate::stdlib::*;

#[path = "../../../../../../libraries/std/errors/api/declarations.rs"]
mod errors;
#[path = "../../../../../../libraries/std/math/api/declarations.rs"]
mod math;
#[path = "../../../../../../libraries/std/parse/api/declarations.rs"]
mod parse;
#[path = "../../../../../../libraries/std/prelude/api/declarations.rs"]
mod prelude;
#[path = "../../../../../../libraries/std/system/api/declarations.rs"]
mod system;
#[path = "../../../../../../libraries/std/text/api/declarations.rs"]
mod text;
#[path = "../../../../../../libraries/std/tools/api/declarations.rs"]
mod tools;

pub use parse::{StreamAccessErrorTag, StreamStateTag};

pub fn catalog_contract() -> StdlibContractV3 {
    let mut out = StdlibContractV3::default();
    for unit in [
        prelude::contract(),
        parse::contract(),
        errors::contract(),
        math::contract(),
        text::contract(),
        system::contract(),
        tools::contract(),
    ] {
        out.surfaces.extend(unit.surfaces);
        out.frontend.extend(unit.frontend);
        out.execution.extend(unit.execution);
    }
    out.surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    out.frontend
        .sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    out.execution
        .sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    out
}

fn finalize(surfaces: Vec<SurfaceCatalogEntry>) -> StdlibContractV3 {
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: None,
            binding: FrontendBinding::None,
            registration_phase: RegistrationPhase::StdlibType,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                    .into(),
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: Vec::new(),
        artifact_abis: Vec::new(),
    }
}

fn base(
    family: &str,
    spec: &str,
    category: StdlibCategory,
    path: &str,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: family.into(),
        catalog_family: family.into(),
        subfamily: Some("declarations".into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: spec.into(),
    }
}

fn opaque(family: &str, spec: &str, path: &str, parameters: &[&str]) -> SurfaceCatalogEntry {
    base(
        family,
        spec,
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
            },
        }),
    )
}

fn builtin(
    family: &str,
    spec: &str,
    path: &str,
    parameters: &[&str],
    runtime_layout: &str,
) -> SurfaceCatalogEntry {
    base(
        family,
        spec,
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            declaration: TypeDeclarationKind::Builtin {
                runtime_layout: runtime_layout.into(),
            },
        }),
    )
}

fn alias(family: &str, spec: &str, path: &str, target: TypeExpr) -> SurfaceCatalogEntry {
    base(
        family,
        spec,
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Alias { target },
        }),
    )
}

fn record(family: &str, spec: &str, path: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    base(
        family,
        spec,
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Record { fields },
        }),
    )
}

fn sum_canonical(
    family: &str,
    spec: &str,
    owner: &str,
    variants: &[&str],
) -> Vec<SurfaceCatalogEntry> {
    let paths = variants
        .iter()
        .map(|variant| format!("{owner}::{variant}"))
        .collect::<Vec<_>>();
    let mut out = vec![base(
        family,
        spec,
        StdlibCategory::Type,
        owner,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Sum {
                constructors: paths
                    .iter()
                    .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                    .collect(),
            },
        }),
    )];
    for (tag, path) in paths.iter().enumerate() {
        out.push(base(
            family,
            spec,
            StdlibCategory::Constructor,
            path,
            SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
        ));
    }
    out
}

fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}

fn option(inner: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "Option".into(),
        arguments: vec![inner],
    }
}

fn applied(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments,
    }
}

fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn residual_declarations_cover_seven_bounded_units() {
        let contract = catalog_contract();
        assert!(contract.execution.iter().any(|entry| {
            entry.surface_key.as_str() == "value:std.tools.ContextBridge::inherit"
        }));
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 162);
    }
}
