//! Shared type declarations for `std.interop`.

use super::*;
use reml_mir::c_scalar::{CIntegerType, C_SCALAR_ALIASES, C_TYPES_NAMESPACE};
use crate::stdlib::*;

const OPAQUE: &[(&str, &[&str], &str)] = &[
    ("LibraryHandle", &[], "safe_facade"),
    ("ForeignFunction", &[], "safe_facade"),
    ("FfiCapability", &[], "safe_facade"),
    ("FfiType", &[], "dsl"),
    ("FfiFnSig", &[], "dsl"),
    ("FfiLibrary", &[], "dsl"),
    ("FfiRawFn", &[], "dsl"),
    ("FfiWrappedFn", &[], "dsl"),
    ("Ptr", &["T"], "raw"),
    ("MutPtr", &["T"], "raw"),
    ("ConstPtr", &["T"], "raw"),
    ("NonNullPtr", &["T"], "raw"),
    ("CPtr", &["T"], "pointer"),
    ("CMutPtr", &["T"], "pointer"),
    ("std.interop.c.pointer.Held", &["T"], "pointer"),
    ("std.interop.c.string.CString", &[], "string"),
    ("std.interop.c.string.CStrView", &[], "string"),
    (C_OUTPUT_BUFFER_TYPE, &[], "output"),
];

pub const FFI_ERROR_KIND_TAGS: &[(&str, u32)] = &[
    ("LibraryNotFound", 0),
    ("SymbolNotFound", 1),
    ("InvalidSignature", 2),
    ("InvalidArgument", 3),
    ("NullReturn", 4),
    ("OwnershipViolation", 5),
    ("UnsupportedPlatform", 6),
    ("CallFailed", 7),
    ("PermissionDenied", 8),
];

const OWNERSHIP_TAGS: &[(&str, u32)] = &[("Borrowed", 0), ("Owned", 1), ("Transferred", 2)];

pub const C_STRING_ERROR_TYPE: &str = "std.interop.c.string.CStringError";
pub use reml_api_ids::C_STR_VIEW_TYPE;
pub const C_STRING_TYPE: &str = "std.interop.c.string.CString";
pub const C_OUTPUT_BUFFER_TYPE: &str = "std.interop.c.memory.COutputBuffer";
pub const C_OUTPUT_ERROR_TYPE: &str = "std.interop.c.memory.COutputError";
pub const C_OUTPUT_ERROR_TAGS: &[(&str, u32)] = &[
    ("Capacity", 0),
    ("InvalidLength", 1),
    ("CallFailed", 2),
    ("InvalidTerminator", 3),
    ("InvalidUtf8", 4),
];
pub const C_STRING_ERROR_TAGS: &[(&str, u32)] = &[
    ("InteriorNul", 0),
    ("InvalidUtf8", 1),
    ("MissingTerminator", 2),
    ("ExpiredView", 3),
    ("Capacity", 4),
    ("InvalidRange", 5),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = OPAQUE
        .iter()
        .map(|(path, parameters, lane)| opaque(path, parameters, lane))
        .collect::<Vec<_>>();
    surfaces.extend(C_SCALAR_ALIASES.iter().map(|&(name, target)| {
        let path = format!("{C_TYPES_NAMESPACE}.{name}");
        alias(&path, named(target), "types")
    }));
    surfaces.extend(CIntegerType::ALL.iter().map(|&ty| {
        base(
            ty.mir_token(),
            "types",
            TypeDeclarationKind::Builtin {
                runtime_layout: ty.mir_token().into(),
            },
        )
    }));
    surfaces.extend([
        alias(
            "FfiArgs",
            applied("Span", vec![named("UInt8")]),
            "safe_facade",
        ),
        alias(
            "FfiValue",
            applied("Span", vec![named("UInt8")]),
            "safe_facade",
        ),
        record(
            "FfiError",
            vec![
                field("kind", named("FfiErrorKind"), 0),
                field("message", named("Str"), 1),
                field("library_path", option("Path"), 2),
                field("symbol_name", option("Str"), 3),
            ],
            "safe_facade",
        ),
        closed_sum("FfiErrorKind", FFI_ERROR_KIND_TAGS, "safe_facade"),
        closed_sum("Ownership", OWNERSHIP_TAGS, "dsl"),
        closed_sum(C_STRING_ERROR_TYPE, C_STRING_ERROR_TAGS, "string"),
        closed_sum(C_OUTPUT_ERROR_TYPE, C_OUTPUT_ERROR_TAGS, "output"),
        record(
            "FfiWrapSpec",
            vec![
                field("name", named("Str"), 0),
                field("null_check", named("Bool"), 1),
                field("ownership_mode", option("Ownership"), 2),
                field("error_map", option("Str"), 3),
            ],
            "dsl",
        ),
    ]);
    surfaces.extend(
        FFI_ERROR_KIND_TAGS
            .iter()
            .map(|&(variant, tag)| constructor("FfiErrorKind", variant, tag, "safe_facade")),
    );
    surfaces.extend(
        OWNERSHIP_TAGS
            .iter()
            .map(|&(variant, tag)| constructor("Ownership", variant, tag, "dsl")),
    );
    surfaces.extend(
        C_STRING_ERROR_TAGS
            .iter()
            .map(|&(variant, tag)| constructor(C_STRING_ERROR_TYPE, variant, tag, "string")),
    );
    surfaces.extend(
        C_OUTPUT_ERROR_TAGS
            .iter()
            .map(|&(variant, tag)| constructor(C_OUTPUT_ERROR_TYPE, variant, tag, "output")),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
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

fn base(path: &str, lane: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: path
            .rsplit_once('.')
            .map_or("std.interop.c", |(namespace, _)| namespace)
            .into(),
        catalog_family: "interop".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}
fn opaque(path: &str, parameters: &[&str], lane: &str) -> SurfaceCatalogEntry {
    let mut surface = base(
        path,
        lane,
        TypeDeclarationKind::Opaque {
            layout_owner: match lane {
                "raw" => "runtime/src/runtime/unsafe_ops.rs",
                "string" => "runtime/src/stdlib/interop/c_string.rs",
                "output" => "runtime/src/stdlib/interop/c_output.rs",
                "pointer" => "compiler/backend/llvm/src/codegen/c_structs.rs",
                _ => "runtime/src/ffi",
            }
            .into(),
        },
    );
    let SurfaceDeclaration::Type(declaration) = &mut surface.declaration else {
        unreachable!()
    };
    declaration.type_parameters = parameters
        .iter()
        .map(|name| TypeParameter {
            name: (*name).into(),
            constraints: Vec::new(),
        })
        .collect();
    surface
}
fn alias(path: &str, target: TypeExpr, lane: &str) -> SurfaceCatalogEntry {
    base(path, lane, TypeDeclarationKind::Alias { target })
}
fn record(path: &str, fields: Vec<RecordField>, lane: &str) -> SurfaceCatalogEntry {
    base(path, lane, TypeDeclarationKind::Record { fields })
}
fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}
fn applied(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments,
    }
}
fn option(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: "Option".into(),
        arguments: vec![named(path)],
    }
}
fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

fn closed_sum(path: &str, variants: &[(&str, u32)], lane: &str) -> SurfaceCatalogEntry {
    base(
        path,
        lane,
        TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|(variant, _)| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{path}::{variant}"),
                    )
                })
                .collect(),
        },
    )
}

fn constructor(owner: &str, variant: &str, tag: u32, lane: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(
            StdlibCategory::Constructor,
            &format!("{owner}::{variant}"),
        ),
        canonical_path: format!("{owner}::{variant}"),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: owner
            .rsplit_once('.')
            .map_or("std.interop.c", |(namespace, _)| namespace)
            .into(),
        catalog_family: "interop".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interop_declarations_uniquely_classify_types_and_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        let c_type_count = C_SCALAR_ALIASES.len() + CIntegerType::ALL.len();
        assert_eq!(
            contract.surfaces.len(),
            38 + C_STRING_ERROR_TAGS.len() + C_OUTPUT_ERROR_TAGS.len() + c_type_count
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            26 + c_type_count
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            12 + C_STRING_ERROR_TAGS.len() + C_OUTPUT_ERROR_TAGS.len()
        );
    }

    #[test]
    fn first_interop_group_preserves_argument_errors_and_opaque_descriptors() {
        let contract = catalog_contract();
        let declaration = |name: &str| {
            &contract
                .surfaces
                .iter()
                .find(|surface| {
                    surface.key == SurfaceKey::from_category_path(StdlibCategory::Type, name)
                })
                .unwrap()
                .declaration
        };
        assert!(
            matches!(declaration("FfiArgs"), SurfaceDeclaration::Type(TypeDeclaration { declaration: TypeDeclarationKind::Alias { target: TypeExpr::Named { path, arguments } }, .. }) if path == "Span" && arguments.as_slice() == [named("UInt8")])
        );
        assert!(
            matches!(declaration("FfiError"), SurfaceDeclaration::Type(TypeDeclaration { declaration: TypeDeclarationKind::Record { fields }, .. }) if fields.len() == 4)
        );
        for name in [
            "ConstPtr",
            "FfiCapability",
            "FfiFnSig",
            "FfiLibrary",
            "FfiRawFn",
            "FfiType",
        ] {
            assert!(matches!(
                declaration(name),
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Opaque { .. },
                    ..
                })
            ));
        }
    }

    #[test]
    fn second_interop_group_preserves_value_alias_and_ownership_sum_types() {
        let contract = catalog_contract();
        let declaration = |name: &str| {
            &contract
                .surfaces
                .iter()
                .find(|surface| {
                    surface.key == SurfaceKey::from_category_path(StdlibCategory::Type, name)
                })
                .unwrap()
                .declaration
        };
        assert!(
            matches!(declaration("FfiValue"), SurfaceDeclaration::Type(TypeDeclaration { declaration: TypeDeclarationKind::Alias { target: TypeExpr::Named { path, arguments } }, .. }) if path == "Span" && arguments.as_slice() == [named("UInt8")])
        );
        assert!(
            matches!(declaration("FfiWrapSpec"), SurfaceDeclaration::Type(TypeDeclaration { declaration: TypeDeclarationKind::Record { fields }, .. }) if fields.len() == 4)
        );
        assert!(
            matches!(declaration("Ownership"), SurfaceDeclaration::Type(TypeDeclaration { declaration: TypeDeclarationKind::Sum { constructors }, .. }) if constructors.len() == 3)
        );
        for name in [
            "FfiWrappedFn",
            "ForeignFunction",
            "LibraryHandle",
            "MutPtr",
            "NonNullPtr",
        ] {
            assert!(matches!(
                declaration(name),
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Opaque { .. },
                    ..
                })
            ));
        }
    }
}
