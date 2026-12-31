//! Types and operations of `base.intrinsics`.
//!
//! The backend generates the code of each pointer operation. No runtime function implements one
//! alone. `atomic` and `numbers` declare the operations of the submodules.

use super::*;
use crate::stdlib::*;

mod atomic;
mod numbers;

const NAMESPACE: &str = "base.intrinsics";
const HELD: &str = "base.intrinsics.Held";
const SPECIFICATION: &str = "libraries/base/intrinsics/reference.md";
const LOWERING: &str = "compiler/backend/llvm/src/codegen/c_structs.rs";

const POINTER_TYPES: &[&str] = &["CPtr", "CMutPtr", HELD];

/// Each operation with the lowering that implements it.
const OPERATIONS: &[(&str, &str)] = &[
    ("null", "c-pointer.null"),
    ("null_mut", "c-pointer.null-mut"),
    ("as_const", "c-pointer.as-const"),
    ("cast", "c-pointer.cast"),
    ("cast_mut", "c-pointer.cast-mut"),
    ("offset", "c-pointer.offset"),
    ("offset_mut", "c-pointer.offset-mut"),
    ("is_null", "c-pointer.is-null"),
    ("load_unchecked", "c-pointer.load"),
    ("store_unchecked", "c-pointer.store"),
    ("load_field_unchecked", "c-pointer.load-field"),
    ("store_field_unchecked", "c-pointer.store-field"),
    ("atomic_load", "c-pointer.atomic-load"),
    ("atomic_store", "c-pointer.atomic-store"),
    ("atomic_exchange", "c-pointer.atomic-exchange"),
    (
        "atomic_compare_exchange",
        "c-pointer.atomic-compare-exchange",
    ),
    ("atomic_fetch_add", "c-pointer.atomic-fetch-add"),
    ("atomic_fetch_sub", "c-pointer.atomic-fetch-sub"),
    ("atomic_fetch_and", "c-pointer.atomic-fetch-and"),
    ("atomic_fetch_or", "c-pointer.atomic-fetch-or"),
    ("atomic_fetch_xor", "c-pointer.atomic-fetch-xor"),
    ("hold", "c-pointer.hold"),
    ("read_held", "c-pointer.read-held"),
    ("take_held", "c-pointer.take-held"),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let paths = || {
        OPERATIONS.iter().map(|(operation, lowering)| {
            (*operation, format!("{NAMESPACE}.{operation}"), *lowering)
        })
    };
    let mut surfaces = POINTER_TYPES
        .iter()
        .map(|name| opaque_type(name, LOWERING))
        .collect::<Vec<_>>();
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = surfaces.iter().map(type_frontend).collect::<Vec<_>>();
    surfaces.extend(paths().map(|(_, path, _)| {
        surface(
            &path,
            StdlibCategory::Value,
            SurfaceDeclaration::ValueIdentity,
        )
    }));
    frontend.extend(
        paths().map(|(operation, path, _)| value_frontend(&path, signature(operation))),
    );
    let mut contract = StdlibContractV3 {
        surfaces,
        frontend,
        execution: paths()
            .map(|(_, path, lowering)| execution(&path, lowering))
            .collect(),
        artifact_abis: Vec::new(),
    };
    for unit in [atomic::contract(), numbers::contract()] {
        contract.surfaces.extend(unit.surfaces);
        contract.frontend.extend(unit.frontend);
        contract.execution.extend(unit.execution);
        contract.artifact_abis.extend(unit.artifact_abis);
    }
    contract
}

fn value_frontend(path: &str, signature: Signature) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_intrinsics".into(),
    }
}

fn type_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let owner = match &surface.declaration {
        SurfaceDeclaration::Constructor(constructor) => Some(constructor.owner_type.clone()),
        _ => None,
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: if owner.is_some() {
            RegistrationPhase::Constructor
        } else {
            RegistrationPhase::StdlibType
        },
        depends_on: owner
            .map(|key| RegistrationDependency::Surface { key })
            .into_iter()
            .collect(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

/// Values belong to the module their path names. Types take theirs from the caller, because most
/// of them are known by their bare name.
fn surface(
    path: &str,
    category: StdlibCategory,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    let namespace = match category {
        StdlibCategory::Value => path.rsplit_once('.').expect("qualified intrinsic").0,
        _ => NAMESPACE,
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: namespace.into(),
        catalog_family: "intrinsics".into(),
        subfamily: Some(
            namespace
                .strip_prefix("base.intrinsics.")
                .unwrap_or("pointer")
                .into(),
        ),
        aliases: Vec::new(),
        declaration,
        specification_owner: SPECIFICATION.into(),
    }
}

/// A type with one type parameter whose layout only the backend knows.
fn opaque_type(path: &str, layout_owner: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Type,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: layout_owner.into(),
            },
        }),
    )
}

/// Adds a type whose variants have no payload. The tags follow the order of `variants`.
fn sum_type(contract: &mut StdlibContractV3, module: &str, name: &str, variants: &[&str]) {
    let paths = variants
        .iter()
        .map(|variant| format!("{name}::{variant}"))
        .collect::<Vec<_>>();
    let mut entries = vec![surface(
        name,
        StdlibCategory::Type,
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
    entries.extend(paths.iter().enumerate().map(|(tag, path)| {
        surface(
            path,
            StdlibCategory::Constructor,
            SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, name),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
        )
    }));
    for mut entry in entries {
        entry.namespace = module.into();
        entry.subfamily = module.strip_prefix("base.intrinsics.").map(str::to_owned);
        contract.frontend.push(type_frontend(&entry));
        contract.surfaces.push(entry);
    }
}

fn signature(operation: &str) -> Signature {
    let target = || TypeExpr::variable("T");
    let ptr = || TypeExpr::named("CPtr", vec![target()]);
    let mut_ptr = || TypeExpr::named("CMutPtr", vec![target()]);
    let address = |ty| Parameter {
        name: "address".into(),
        ty,
    };
    let field = || Parameter {
        name: "field".into(),
        ty: TypeExpr::primitive(PrimitiveType::String),
    };
    let value = |ty| Parameter {
        name: "value".into(),
        ty,
    };
    let field_type = || TypeExpr::variable("F");
    let operand = |name: &str| Parameter {
        name: name.into(),
        ty: target(),
    };
    let order = |name: &str| Parameter {
        name: name.into(),
        ty: TypeExpr::named("MemoryOrder", vec![]),
    };
    let count = || Parameter {
        name: "count".into(),
        ty: TypeExpr::primitive(PrimitiveType::Int),
    };
    let cast_result =
        |constructor: &str| TypeExpr::named(constructor, vec![TypeExpr::variable("U")]);
    let held = |constructor: &str| {
        TypeExpr::named(constructor, vec![TypeExpr::named(HELD, vec![target()])])
    };
    let option = |ty| TypeExpr::named("Option", vec![ty]);
    let (parameters, result, effects) = match operation {
        "null" => (vec![], option(ptr()), vec![]),
        "null_mut" => (vec![], option(mut_ptr()), vec![]),
        "as_const" => (vec![address(mut_ptr())], ptr(), vec![]),
        "cast" => (vec![address(ptr())], cast_result("CPtr"), vec![]),
        "cast_mut" => (vec![address(mut_ptr())], cast_result("CMutPtr"), vec![]),
        "offset" => (vec![address(ptr()), count()], ptr(), vec!["unsafe".into()]),
        "offset_mut" => (
            vec![address(mut_ptr()), count()],
            mut_ptr(),
            vec!["unsafe".into()],
        ),
        "is_null" => (
            vec![address(option(ptr()))],
            TypeExpr::primitive(PrimitiveType::Bool),
            vec![],
        ),
        "load_unchecked" => (vec![address(ptr())], target(), vec!["unsafe".into()]),
        "store_unchecked" => (
            vec![address(mut_ptr()), value(target())],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["unsafe".into()],
        ),
        "load_field_unchecked" => (
            vec![address(ptr()), field()],
            field_type(),
            vec!["unsafe".into()],
        ),
        "store_field_unchecked" => (
            vec![address(mut_ptr()), field(), value(field_type())],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["unsafe".into()],
        ),
        "hold" => (vec![value(target())], held("CMutPtr"), vec!["mem".into()]),
        "read_held" => (vec![address(held("CPtr"))], target(), vec!["unsafe".into()]),
        "take_held" => (
            vec![address(held("CMutPtr"))],
            target(),
            vec!["unsafe".into()],
        ),
        "atomic_load" => (
            vec![address(ptr()), order("order")],
            target(),
            vec!["unsafe".into()],
        ),
        "atomic_store" => (
            vec![address(mut_ptr()), value(target()), order("order")],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["unsafe".into()],
        ),
        "atomic_compare_exchange" => (
            vec![
                address(mut_ptr()),
                operand("current"),
                operand("new"),
                order("success"),
                order("failure"),
            ],
            target(),
            vec!["unsafe".into()],
        ),
        "atomic_exchange" | "atomic_fetch_add" | "atomic_fetch_sub" | "atomic_fetch_and"
        | "atomic_fetch_or" | "atomic_fetch_xor" => (
            vec![address(mut_ptr()), value(target()), order("order")],
            target(),
            vec!["unsafe".into()],
        ),
        _ => unreachable!("intrinsic without a signature: {operation}"),
    };
    let type_parameters = match operation {
        "load_field_unchecked" | "store_field_unchecked" => &["T", "F"][..],
        "cast" | "cast_mut" => &["T", "U"][..],
        _ => &["T"][..],
    };
    Signature {
        id: format!("c-pointer-v1:{NAMESPACE}.{operation}"),
        type_parameters: type_parameters
            .iter()
            .map(|name| TypeParameter {
                name: (*name).into(),
                constraints: match operation {
                    "load_unchecked" | "store_unchecked" | "offset" | "offset_mut" => {
                        vec!["CValue".into()]
                    }
                    _ if operation.starts_with("atomic_fetch_") => {
                        vec!["AtomicInteger".into()]
                    }
                    _ if operation.starts_with("atomic_") => vec!["AtomicValue".into()],
                    "read_held" => vec!["HeldValue".into()],
                    _ => vec![],
                },
            })
            .collect(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result,
        effects: EffectSet {
            effects,
            open_row: None,
        },
    }
}

fn execution(path: &str, lowering: &str) -> ExecutionContractV3 {
    let evidence = |status| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "LLVM IR の生成を確認"
        } else {
            "単独で呼べるランタイムの関数がない"
        }
        .into(),
        owner: NAMESPACE.into(),
        evidence: if status == Availability::Supported {
            vec![LOWERING.into()]
        } else {
            Vec::new()
        },
        reopen_condition: "ほかの実行方式に同じ操作を加える".into(),
    };
    let engine = |engine, status| EngineAvailability {
        engine,
        availability: evidence(status),
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(lowering.into()),
            abi_keys: Vec::new(),
        },
        availability: AvailabilityContract {
            engines: vec![
                engine(Engine::Frontend, Availability::Supported),
                engine(Engine::LlvmAot, Availability::Supported),
                engine(Engine::DirectRuntime, Availability::Unsupported),
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(Availability::Supported),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["docs/examples/interop/c_linked_list/main.reml".into()],
            required_engines: Vec::new(),
            owner: NAMESPACE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 領域を読み書きする操作と、移動先の有効性が要る操作には `unsafe` が付く。
    #[test]
    fn operations_that_need_a_valid_region_are_unsafe() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.namespace == NAMESPACE)
                .count(),
            POINTER_TYPES.len() + OPERATIONS.len()
        );
        let safe = OPERATIONS
            .iter()
            .map(|(operation, _)| *operation)
            .filter(|operation| {
                !signature(operation)
                    .effects
                    .effects
                    .contains(&"unsafe".to_owned())
            })
            .collect::<Vec<_>>();
        assert_eq!(
            safe,
            ["null", "null_mut", "as_const", "cast", "cast_mut", "is_null", "hold"]
        );
    }
}
