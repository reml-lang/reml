//! `std.collections.iter` subfamily authoring source.

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TraitAssociatedType, TypeDeclaration, TypeDeclarationKind,
};
use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, BuiltinLoweringId, CallingConvention,
    CustomSchemeId, EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding,
    NativeFallbackPolicyV2, Ownership, OwnershipContract, Parameter, PrimitiveType, Signature,
    Stability, StdlibCategory, TargetAvailability, TypeExpr, TypeParameter,
};

pub const ITER_MAX_WITH_KEY: &str = "std.collections.iter.max_with_key";

const VALUES: &[(&str, &str)] = &[
    ("std.collections.iter.all", "iter_terminal"),
    ("std.collections.iter.any", "iter_terminal"),
    ("std.collections.iter.chunks", "iter_transform"),
    ("std.collections.iter.enumerate", "iter_transform"),
    ("std.collections.iter.collect", "iter_collector"),
    ("std.collections.iter.collect_list", "iter_collector"),
    ("std.collections.iter.find", "iter_terminal"),
    (ITER_MAX_WITH_KEY, "iter_terminal"),
    ("std.collections.iter.fold", "iter_transform"),
    ("std.collections.iter.map", "iter_transform"),
    ("std.collections.iter.filter", "iter_transform"),
    ("std.collections.iter.flat_map", "iter_transform"),
    ("std.collections.iter.zip", "iter_transform"),
    ("std.collections.iter.take", "iter_transform"),
    ("std.collections.iter.drop", "iter_transform"),
    (ITER_COLLECT_BUFFER, "iter_collector"),
    ("std.collections.iter.collect_map", "iter_collector"),
    ("std.collections.iter.collect_table", "iter_collector"),
    ("std.collections.iter.collect_set", "iter_collector"),
    ("std.collections.iter.try_fold", "iter_try"),
    ("std.collections.iter.try_collect", "iter_try"),
    ("std.collections.iter.from_generator", "iter_generator"),
    ("std.collections.iter.empty", "iter_generator"),
    ("std.collections.iter.once", "iter_generator"),
    ("std.collections.iter.range", "iter_generator"),
    ("std.collections.iter.unfold", "iter_generator"),
    ("std.collections.iter.try_unfold", "iter_generator"),
    ("std.collections.iter.windows", "iter_transform"),
];

const TYPES: &[(&str, &[&str], &str)] = &[
    ("Iter", &["T"], "iter_transform"),
    (INTO_ITER, &[], "iter_transform"),
    ("Generator", &["T"], "iter_generator"),
    ("CollectError", &[], "iter_collector"),
    ("CollectOutcome", &["T"], "iter_collector"),
    ("CollectFailure", &["E"], "iter_collector"),
    (
        "TryCollectError",
        &["ItemError", "CollectorError"],
        "iter_try",
    ),
    ("Collector", &["T", "C"], "iter_collector"),
    ("CollectErrorKind", &[], "iter_collector"),
    ("GeneratorState", &["T"], "iter_generator"),
    ("GeneratorError", &[], "iter_generator"),
    ("GeneratorErrorKind", &[], "iter_generator"),
];

const COLLECT_ERROR_KINDS: &[&str] = &[
    "OutOfMemory",
    "CapacityOverflow",
    "DuplicateKey",
    "InvalidEncoding",
    "IteratorFailure",
    "UnstableOrder",
    "CapabilityDenied",
    "Custom",
];

/// Resolves the runtime discriminant for `CollectErrorKind` from declaration order.
pub fn collect_error_kind_tag(name: &str) -> Option<i32> {
    COLLECT_ERROR_KINDS
        .iter()
        .position(|kind| *kind == name)
        .and_then(|ordinal| i32::try_from(ordinal).ok())
}

pub const ITER_COLLECT_BUFFER: &str = "std.collections.iter.collect_buffer";
pub const INTO_ITER: &str = "std.collections.iter.IntoIter";

const TRY_COLLECT_ERROR_VARIANTS: &[&str] = &["Item", "Collector", "Iter"];
const GENERATOR_STATE_VARIANTS: &[&str] = &["Yielded", "Complete", "Failed"];
const GENERATOR_ERROR_KINDS: &[&str] = &[
    "InvalidResume",
    "AlreadyCompleted",
    "RuntimeViolation",
    "UnsafeGeneratorState",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let constructors = constructor_surfaces().collect::<Vec<_>>();
    let mut surfaces = VALUES
        .iter()
        .map(|(path, subfamily)| value_surface(path, subfamily))
        .chain(
            TYPES
                .iter()
                .map(|(path, parameters, subfamily)| type_surface(path, parameters, subfamily)),
        )
        .collect::<Vec<_>>();
    surfaces.extend(constructors.iter().cloned());
    let mut frontend = VALUES
        .iter()
        .map(|(path, _)| value_frontend(path))
        .chain(TYPES.iter().map(|(path, _, _)| type_frontend(path)))
        .collect::<Vec<_>>();
    frontend.extend(constructors.iter().map(constructor_frontend));
    let mut execution = VALUES
        .iter()
        .map(|(path, _)| value_execution(path))
        .collect::<Vec<_>>();
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|(path, _)| direct_abi(path))
        .collect::<Vec<_>>();
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn value_surface(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.collections.iter".into(),
        catalog_family: "collections".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}

fn type_surface(path: &str, parameters: &[&str], subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.collections.iter".into(),
        catalog_family: "collections".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters.iter().map(|name| type_parameter(name)).collect(),
            declaration: type_declaration(path),
        }),
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}

fn type_declaration(path: &str) -> TypeDeclarationKind {
    let named = |path: &str, arguments| TypeExpr::named(path, arguments);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let option = |value| named("Option", vec![value]);
    let field = |name: &str, ty, layout_index| RecordField {
        name: name.into(),
        ty,
        layout_index,
    };
    let sum = |owner: &str, variants: &[&str]| TypeDeclarationKind::Sum {
        constructors: variants
            .iter()
            .map(|variant| {
                SurfaceKey::from_category_path(
                    StdlibCategory::Constructor,
                    &format!("{owner}::{variant}"),
                )
            })
            .collect(),
    };
    match path {
        "CollectOutcome" => TypeDeclarationKind::Record {
            fields: vec![
                field("value", TypeExpr::variable("T"), 0),
                field("audit", named("AuditEnvelope", vec![]), 1),
            ],
        },
        "CollectFailure" => TypeDeclarationKind::Record {
            fields: vec![
                field("error", TypeExpr::variable("E"), 0),
                field("audit", named("AuditEnvelope", vec![]), 1),
            ],
        },
        "CollectError" => TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("CollectErrorKind", vec![]), 0),
                field("message", string(), 1),
                field("detail", option(string()), 2),
                field("audit", named("AuditEnvelope", vec![]), 3),
                field("key", option(string()), 4),
                field("capability", option(string()), 5),
            ],
        },
        "CollectErrorKind" => sum("CollectErrorKind", COLLECT_ERROR_KINDS),
        "TryCollectError" => sum("TryCollectError", TRY_COLLECT_ERROR_VARIANTS),
        "GeneratorState" => sum("GeneratorState", GENERATOR_STATE_VARIANTS),
        "GeneratorError" => TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("GeneratorErrorKind", vec![]), 0),
                field("message", string(), 1),
            ],
        },
        "GeneratorErrorKind" => sum("GeneratorErrorKind", GENERATOR_ERROR_KINDS),
        "Collector" => collector_trait_declaration(),
        INTO_ITER => TypeDeclarationKind::Trait {
            associated_types: vec![TraitAssociatedType {
                name: "Item".into(),
                constraints: Vec::new(),
            }],
            methods: vec![Signature {
                id: "IntoIter.into_iter".into(),
                type_parameters: Vec::new(),
                parameters: vec![Parameter {
                    name: "self".into(),
                    ty: TypeExpr::variable("Self"),
                }],
                result: named("Iter", vec![TypeExpr::variable("Item")]),
                effects: EffectSet::default(),
                ownership: OwnershipContract {
                    parameters: vec![Ownership::Owned],
                    result: Ownership::Owned,
                },
            }],
        },
        _ => TypeDeclarationKind::Opaque {
            layout_owner: "libraries/std/prelude/src/iter".into(),
        },
    }
}

fn collector_trait_declaration() -> TypeDeclarationKind {
    let named = |path: &str, arguments| TypeExpr::named(path, arguments);
    let variable = |name: &str| TypeExpr::variable(name);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let result = |ok, error| named("Result", vec![ok, error]);
    let method = |id: &str,
                  parameters: Vec<(&str, TypeExpr)>,
                  result_ty: TypeExpr,
                  effects: &[&str],
                  ownership: Vec<Ownership>| Signature {
        id: id.into(),
        type_parameters: Vec::new(),
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: result_ty,
        effects: EffectSet {
            effects: effects.iter().map(|effect| (*effect).into()).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    };
    TypeDeclarationKind::Trait {
        associated_types: vec![TraitAssociatedType {
            name: "Error".into(),
            constraints: vec!["IntoDiagnostic".into()],
        }],
        methods: vec![
            method("Collector.create", vec![], variable("Self"), &[], vec![]),
            method(
                "Collector.with_capacity",
                vec![("capacity", int())],
                variable("Self"),
                &["mem"],
                vec![Ownership::Copy],
            ),
            method(
                "Collector.push",
                vec![("self", variable("Self")), ("value", variable("T"))],
                result(unit(), variable("Error")),
                &["write"],
                vec![Ownership::BorrowedMut, Ownership::Owned],
            ),
            method(
                "Collector.reserve",
                vec![("self", variable("Self")), ("additional", int())],
                result(unit(), variable("Error")),
                &["write", "mem"],
                vec![Ownership::BorrowedMut, Ownership::Copy],
            ),
            method(
                "Collector.finish",
                vec![("self", variable("Self"))],
                variable("C"),
                &[],
                vec![Ownership::Owned],
            ),
            method(
                "Collector.into_inner",
                vec![("self", variable("Self"))],
                variable("C"),
                &[],
                vec![Ownership::Owned],
            ),
        ],
    }
}

fn constructor_surfaces() -> impl Iterator<Item = SurfaceCatalogEntry> {
    let mut entries = Vec::new();
    let groups = [
        ("CollectErrorKind", COLLECT_ERROR_KINDS),
        ("TryCollectError", TRY_COLLECT_ERROR_VARIANTS),
        ("GeneratorState", GENERATOR_STATE_VARIANTS),
        ("GeneratorErrorKind", GENERATOR_ERROR_KINDS),
    ];
    for (owner, variants) in groups {
        for (tag, variant) in variants.iter().enumerate() {
            let parameters = match (owner, *variant) {
                ("TryCollectError", "Item") => vec![TypeExpr::variable("ItemError")],
                ("TryCollectError", "Collector") => {
                    vec![TypeExpr::variable("CollectorError")]
                }
                ("TryCollectError", "Iter") => {
                    vec![TypeExpr::named("CollectError", vec![])]
                }
                ("GeneratorState", "Yielded") => vec![TypeExpr::variable("T")],
                ("GeneratorState", "Failed") => {
                    vec![TypeExpr::named("GeneratorError", vec![])]
                }
                _ => Vec::new(),
            };
            let path = format!("{owner}::{variant}");
            entries.push(SurfaceCatalogEntry {
                key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
                canonical_path: path,
                category: StdlibCategory::Constructor,
                stability: Stability::Stable,
                namespace: "std.collections.iter".into(),
                catalog_family: "collections".into(),
                subfamily: Some(if owner.starts_with("Generator") {
                    "iter_generator".into()
                } else {
                    "iter_collector".into()
                }),
                aliases: Vec::new(),
                declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters,
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
                specification_owner: "libraries/std/collections/reference.md".into(),
            });
        }
    }
    entries.into_iter()
}

fn value_frontend(path: &str) -> FrontendSemantics {
    let (binding, fingerprint_policy) = if matches!(
        path,
        "std.collections.iter.collect" | "std.collections.iter.try_collect"
    ) {
        (
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("{path}.static-witness-scheme-v1")),
            },
            FingerprintPolicy::CustomScheme,
        )
    } else {
        (FrontendBinding::Generated, FingerprintPolicy::Exact)
    };
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(iter_signature(path)),
        binding,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/collections.rs"
            .into(),
    }
}

fn type_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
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

fn constructor_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
        unreachable!("constructor surface")
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: declaration.owner_type.clone(),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn iter_signature(path: &str) -> Signature {
    let v = |name: &str| TypeExpr::variable(name);
    let named = |name: &str, args| TypeExpr::named(name, args);
    let iter = |value| named("Iter", vec![value]);
    let result = |ok, error| named("Result", vec![ok, error]);
    let outcome = |value| named("CollectOutcome", vec![value]);
    let tuple = |left, right| named("Tuple", vec![left, right]);
    let function = |parameters, result| TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    };
    let t = || v("T");
    let (parameters, inputs, output): (Vec<&str>, Vec<TypeExpr>, TypeExpr) = match path {
        "std.collections.iter.range" => (
            vec![],
            vec![TypeExpr::primitive(PrimitiveType::Int); 3],
            iter(TypeExpr::primitive(PrimitiveType::Int)),
        ),
        "std.collections.iter.all" | "std.collections.iter.any" => (
            vec!["T"],
            vec![
                iter(t()),
                function(vec![t()], TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "std.collections.iter.find" => (
            vec!["T"],
            vec![
                iter(t()),
                function(vec![t()], TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            named("Option", vec![t()]),
        ),
        ITER_MAX_WITH_KEY => (
            vec!["T", "K"],
            vec![iter(t()), function(vec![t()], v("K"))],
            named("Option", vec![tuple(t(), v("K"))]),
        ),
        "std.collections.iter.chunks" | "std.collections.iter.windows" => (
            vec!["T"],
            vec![iter(t()), TypeExpr::primitive(PrimitiveType::Int)],
            result(
                iter(named("List", vec![t()])),
                named("CollectError", vec![]),
            ),
        ),
        "std.collections.iter.collect" => (
            vec!["T", "Value", "C"],
            vec![iter(t()), v("C"), TypeExpr::primitive(PrimitiveType::Int)],
            result(outcome(v("Value")), named("CollectError", vec![])),
        ),
        "std.collections.iter.fold" => (
            vec!["T", "S"],
            vec![iter(t()), v("S"), function(vec![v("S"), t()], v("S"))],
            v("S"),
        ),
        "std.collections.iter.map" => (
            vec!["T", "U"],
            vec![iter(t()), function(vec![t()], v("U"))],
            iter(v("U")),
        ),
        "std.collections.iter.filter" => (
            vec!["T"],
            vec![
                iter(t()),
                function(vec![t()], TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            iter(t()),
        ),
        "std.collections.iter.enumerate" => (
            vec!["T"],
            vec![iter(t())],
            iter(tuple(TypeExpr::primitive(PrimitiveType::Int), t())),
        ),
        "std.collections.iter.flat_map" => (
            vec!["T", "U"],
            vec![iter(t()), function(vec![t()], iter(v("U")))],
            iter(v("U")),
        ),
        "std.collections.iter.zip" => (
            vec!["A", "B"],
            vec![iter(v("A")), iter(v("B"))],
            iter(tuple(v("A"), v("B"))),
        ),
        "std.collections.iter.take" | "std.collections.iter.drop" => (
            vec!["T"],
            vec![iter(t()), TypeExpr::primitive(PrimitiveType::Int)],
            iter(t()),
        ),
        "std.collections.iter.collect_list" => (
            vec!["T"],
            vec![iter(t())],
            result(
                outcome(named("List", vec![t()])),
                named("CollectError", vec![]),
            ),
        ),
        ITER_COLLECT_BUFFER => (
            vec!["T"],
            vec![iter(t())],
            result(
                outcome(named("Buffer", vec![t()])),
                named("CollectError", vec![]),
            ),
        ),
        "std.collections.iter.collect_map" | "std.collections.iter.collect_table" => {
            let target = if path.ends_with("map") {
                "Map"
            } else {
                "Table"
            };
            (
                vec!["K", "V"],
                vec![iter(tuple(v("K"), v("V")))],
                result(
                    outcome(named(target, vec![v("K"), v("V")])),
                    named("CollectError", vec![]),
                ),
            )
        }
        "std.collections.iter.collect_set" => (
            vec!["T"],
            vec![iter(t())],
            result(
                outcome(named("Set", vec![t()])),
                named("CollectError", vec![]),
            ),
        ),
        "std.collections.iter.try_fold" => (
            vec!["T", "S", "E"],
            vec![
                iter(t()),
                v("S"),
                function(vec![v("S"), t()], result(v("S"), v("E"))),
            ],
            result(v("S"), v("E")),
        ),
        "std.collections.iter.try_collect" => (
            vec!["T", "Value", "ItemError", "CollectorError"],
            vec![
                iter(result(t(), v("ItemError"))),
                named("Collector", vec![t(), outcome(v("Value"))]),
            ],
            result(
                outcome(v("Value")),
                named(
                    "CollectFailure",
                    vec![named(
                        "TryCollectError",
                        vec![v("ItemError"), v("CollectorError")],
                    )],
                ),
            ),
        ),
        "std.collections.iter.from_generator" => {
            (vec!["T"], vec![named("Generator", vec![t()])], iter(t()))
        }
        "std.collections.iter.empty" => (vec!["T"], vec![], iter(t())),
        "std.collections.iter.once" => (vec!["T"], vec![t()], iter(t())),
        "std.collections.iter.unfold" => (
            vec!["S", "T"],
            vec![
                v("S"),
                function(vec![v("S")], named("Option", vec![tuple(t(), v("S"))])),
            ],
            iter(t()),
        ),
        "std.collections.iter.try_unfold" => (
            vec!["S", "T", "E"],
            vec![
                v("S"),
                function(
                    vec![v("S")],
                    result(named("Option", vec![tuple(t(), v("S"))]), v("E")),
                ),
            ],
            iter(result(t(), v("E"))),
        ),
        _ => unreachable!("fixed iter path"),
    };
    let parameter_count = inputs.len();
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: parameters
            .into_iter()
            .map(|name| {
                let mut parameter = type_parameter(name);
                if matches!(
                    (path, name),
                    (
                        "std.collections.iter.collect_map"
                            | "std.collections.iter.collect_table"
                            | ITER_MAX_WITH_KEY,
                        "K"
                    ) | ("std.collections.iter.collect_set", "T")
                ) {
                    parameter.constraints.push("CollectionKey".into());
                }
                if path == ITER_MAX_WITH_KEY && name == "T" {
                    parameter.constraints.push("Shareable".into());
                }
                parameter
            })
            .collect(),
        parameters: inputs
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: match (path, index) {
                    (ITER_MAX_WITH_KEY | "std.collections.iter.enumerate", 0) => "self".into(),
                    (ITER_MAX_WITH_KEY, 1) => "key".into(),
                    ("std.collections.iter.once", 0) => "value".into(),
                    ("std.collections.iter.range", 0) => "start".into(),
                    ("std.collections.iter.range", 1) => "end".into(),
                    ("std.collections.iter.range", 2) => "step".into(),
                    ("std.collections.iter.unfold" | "std.collections.iter.try_unfold", 0) => {
                        "state".into()
                    }
                    ("std.collections.iter.unfold" | "std.collections.iter.try_unfold", 1) => {
                        "f".into()
                    }
                    _ => format!("arg{index}"),
                },
                ty,
            })
            .collect(),
        result: output,
        effects: if matches!(path, ITER_COLLECT_BUFFER | ITER_MAX_WITH_KEY) {
            EffectSet {
                effects: ["mem".into(), "panic".into()].into_iter().collect(),
                open_row: None,
            }
        } else if path == "std.collections.iter.range" {
            EffectSet {
                effects: vec!["mem".into(), "panic".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: vec![
                if path == "std.collections.iter.range" {
                    Ownership::Copy
                } else {
                    Ownership::Owned
                };
                parameter_count
            ],
            result: Ownership::Owned,
        },
    }
}

fn type_parameter(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let direct = direct_symbol(path).is_some();
    let custom = matches!(
        path,
        "std.collections.iter.fold"
            | "std.collections.iter.collect"
            | "std.collections.iter.try_collect"
    );
    let route = if direct {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else if custom {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(match path {
                "std.collections.iter.collect" => {
                    "std.collections.iter.collect.static-witness-lowering-v1"
                }
                "std.collections.iter.try_collect" => {
                    "std.collections.iter.try_collect.static-witness-lowering-v1"
                }
                _ => "std.collections.iter.fold.lowering-v1",
            }),
            abi_keys: Vec::new(),
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: "canonical generic provider/loweringがない".into(),
            owner: "libraries/std/prelude/src/iter".into(),
            reopen_condition: "generic providerとfamily fixtureを追加する".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: availability(path, direct, custom),
        evidence_policy: EvidencePolicy {
            fixtures: vec![if custom {
                "compiler/backend/llvm/src/codegen.rs".into()
            } else if direct {
                direct_source(path).into()
            } else {
                "compiler/contracts/data/stdlib_implementation_inventory.json".into()
            }],
            required_engines: if direct {
                vec![Engine::DirectRuntime, Engine::LlvmAot]
            } else if custom {
                vec![Engine::LlvmAot]
            } else {
                Vec::new()
            },
            owner: "SIC2-W5-collections-iter-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if custom {
            if path == "std.collections.iter.collect" {
                "compiler/backend/llvm/src/codegen.rs::IterCollect".into()
            } else {
                "compiler/backend/llvm/src/codegen.rs::IterFold".into()
            }
        } else if direct {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            "libraries/std/prelude/src/iter".into()
        },
    }
}

fn availability(path: &str, direct: bool, custom: bool) -> AvailabilityContract {
    let implemented = direct || custom;
    let (public_execution, smoke) = match path {
        "std.collections.iter.range" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/reliability/modules/segmented_sieve_features.reml",
        ),
        "std.collections.iter.all" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/reliability/modules/iter_all.reml",
        ),
        ITER_MAX_WITH_KEY => (
            Availability::Supported,
            "tools/reml/tests/fixtures/reliability/modules/iter_max_with_key.reml",
        ),
        "std.collections.iter.find" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/reliability/modules/markov_chain_features.reml",
        ),
        "std.collections.iter.enumerate" => (
            Availability::Supported,
            "docs/examples/collections/combinations/main.reml",
        ),
        "std.collections.iter.unfold" => (
            Availability::Supported,
            "docs/examples/collections/linked_list/main.reml",
        ),
        "std.collections.iter.empty"
        | "std.collections.iter.once"
        | "std.collections.iter.try_unfold" => (
            Availability::Supported,
            "tests/examples/runtime_smoke/std-canonical-collections-try-unfold-smoke.reml",
        ),
        "std.collections.iter.try_collect" => (
            Availability::Supported,
            "tests/examples/runtime_smoke/std-canonical-collections-try-collect-audit-smoke.reml",
        ),
        ITER_COLLECT_BUFFER => (
            Availability::Supported,
            "tests/examples/runtime_smoke/std-canonical-collections-collect-buffer-smoke.reml",
        ),
        "std.collections.iter.collect_table" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/reliability/collections/table_storage.reml",
        ),
        _ => (Availability::NotAudited, "SIC2-W5"),
    };
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current provider/loweringで実装を確認".into(),
            Availability::Unsupported => "current engine providerがない".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "optional profileは未監査として明示".into(),
        },
        owner: "SIC2-W5-collections-iter-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、engine、target evidenceが変化する".into(),
    };
    let row = |engine, status, source: &str| EngineAvailability {
        engine,
        availability: ev(status, source),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
            ),
            row(Engine::PublicMir, public_execution, smoke),
            row(
                Engine::DirectRuntime,
                if direct {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime",
            ),
            row(
                Engine::FixedPipeline,
                Availability::NotAudited,
                "stdlib-rebuild-pipeline",
            ),
            row(
                Engine::LlvmAot,
                if implemented {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "compiler/backend/llvm/src/codegen.rs",
            ),
            row(
                Engine::Jit,
                if path == "std.collections.iter.enumerate" {
                    Availability::NotAudited
                } else {
                    public_execution
                },
                smoke,
            ),
            row(Engine::Interpreter, Availability::NotAudited, "SIC2-W5"),
            row(
                Engine::Wasm,
                if matches!(
                    path,
                    "std.collections.iter.collect_table"
                        | "std.collections.iter.enumerate"
                        | "std.collections.iter.range"
                ) {
                    Availability::Unsupported
                } else {
                    Availability::NotAudited
                },
                "SIC2-W5",
            ),
        ],
        targets: vec![
            TargetAvailability {
                target: if matches!(
                    path,
                    ITER_COLLECT_BUFFER
                        | "std.collections.iter.collect_table"
                        | "std.collections.iter.enumerate"
                ) {
                    "arm64-apple-darwin"
                } else {
                    "native"
                }
                .into(),
                availability: ev(
                    if implemented {
                        Availability::Supported
                    } else {
                        Availability::NotAudited
                    },
                    "runtime",
                ),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: ev(
                    if matches!(
                        path,
                        "std.collections.iter.collect_table"
                            | "std.collections.iter.enumerate"
                            | "std.collections.iter.range"
                    ) {
                        Availability::Unsupported
                    } else {
                        Availability::NotAudited
                    },
                    "SIC2-W5",
                ),
            },
        ],
        required_features: Vec::new(),
    }
}

fn direct_symbol(path: &str) -> Option<&'static str> {
    Some(match path {
        "std.collections.iter.all" => "reml_std_collections_iter_all",
        "std.collections.iter.any" => "reml_std_collections_iter_any",
        "std.collections.iter.chunks" => "reml_std_collections_iter_chunks",
        "std.collections.iter.enumerate" => "reml_std_collections_iter_enumerate_v1",
        "std.collections.iter.find" => "reml_std_collections_iter_find",
        ITER_MAX_WITH_KEY => "reml_std_collections_iter_max_with_key_v1",
        "std.collections.iter.map" => "reml_std_collections_iter_map",
        "std.collections.iter.filter" => "reml_std_collections_iter_filter",
        "std.collections.iter.flat_map" => "reml_std_collections_iter_flat_map",
        "std.collections.iter.drop" => "reml_std_collections_iter_drop",
        "std.collections.iter.take" => "reml_std_collections_iter_take",
        "std.collections.iter.zip" => "reml_std_collections_iter_zip",
        "std.collections.iter.from_generator" => "reml_std_collections_iter_from_generator",
        "std.collections.iter.empty" => "reml_std_collections_iter_empty",
        "std.collections.iter.once" => "reml_std_collections_iter_once",
        "std.collections.iter.range" => "reml_std_collections_iter_range_v1",
        "std.collections.iter.unfold" => "reml_std_collections_iter_unfold",
        "std.collections.iter.try_unfold" => "reml_std_collections_iter_try_unfold",
        "std.collections.iter.collect_list" => "reml_std_collections_iter_collect_list",
        ITER_COLLECT_BUFFER => "reml_std_collections_iter_collect_buffer_v1",
        "std.collections.iter.collect_map" => "reml_std_collections_iter_collect_map",
        "std.collections.iter.collect_set" => "reml_std_collections_iter_collect_set",
        "std.collections.iter.collect_table" => "reml_std_collections_iter_collect_table_v2",
        "std.collections.iter.try_fold" => "reml_std_collections_iter_try_fold",
        "std.collections.iter.windows" => "reml_std_collections_iter_windows",
        _ => return None,
    })
}

fn direct_source(path: &str) -> &'static str {
    match path {
        "std.collections.iter.from_generator" => "runtime/src/prelude/iter_ffi.rs",
        "std.collections.iter.enumerate"
        | "std.collections.iter.range"
        | "std.collections.iter.unfold"
        | "std.collections.iter.try_unfold" => "runtime/src/prelude/iter_ffi.rs",
        "std.collections.iter.empty" | "std.collections.iter.once" | ITER_MAX_WITH_KEY => {
            "runtime/src/collections_iter_abi.rs"
        }
        "std.collections.iter.collect_list" => "runtime/src/stdlib/collections/abi.rs",
        ITER_COLLECT_BUFFER => "runtime/src/buffer_abi.rs",
        _ => "runtime/src/lib.rs",
    }
}

fn pointer() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = direct_symbol(path)?;
    let parameter = |name: &str| AbiParameter {
        name: name.into(),
        ty: pointer(),
        ownership: Ownership::Borrowed,
    };
    let mut parameters = match path {
        "std.collections.iter.all"
        | "std.collections.iter.any"
        | "std.collections.iter.find"
        | ITER_MAX_WITH_KEY
        | "std.collections.iter.map"
        | "std.collections.iter.filter"
        | "std.collections.iter.flat_map" => {
            vec![parameter("iter"), parameter("closure")]
        }
        "std.collections.iter.zip" => vec![parameter("left"), parameter("right")],
        "std.collections.iter.drop"
        | "std.collections.iter.take"
        | "std.collections.iter.chunks"
        | "std.collections.iter.windows" => vec![
            parameter("iter"),
            AbiParameter {
                name: "count".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
                ownership: Ownership::Copy,
            },
        ],
        "std.collections.iter.from_generator" => vec![parameter("generator")],
        "std.collections.iter.empty" => vec![],
        "std.collections.iter.once" => vec![parameter("value")],
        "std.collections.iter.range" => ["start", "end", "step"]
            .into_iter()
            .map(|name| AbiParameter {
                name: name.into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
                ownership: Ownership::Copy,
            })
            .collect(),
        "std.collections.iter.unfold" | "std.collections.iter.try_unfold" => {
            vec![parameter("state"), parameter("callback")]
        }
        "std.collections.iter.collect_list"
        | "std.collections.iter.enumerate"
        | ITER_COLLECT_BUFFER
        | "std.collections.iter.collect_map"
        | "std.collections.iter.collect_set"
        | "std.collections.iter.collect_table" => vec![parameter("iter")],
        "std.collections.iter.try_fold" => {
            vec![parameter("iter"), parameter("init"), parameter("closure")]
        }
        _ => unreachable!("direct iter ABI"),
    };
    let source = direct_source(path);
    let bool_result = matches!(
        path,
        "std.collections.iter.all" | "std.collections.iter.any"
    );
    Some(ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: std::mem::take(&mut parameters),
            result: if bool_result {
                AbiType::Scalar {
                    scalar: AbiScalar::Bool,
                }
            } else {
                pointer()
            },
            result_ownership: if bool_result {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: if path == ITER_COLLECT_BUFFER {
                "arm64-apple-darwin"
            } else {
                "native"
            }
            .into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if path == "std.collections.iter.collect_table" {
                "std-collections-iter-table-v2"
            } else {
                "std-collections-iter-v1"
            }
            .into(),
            source_owner: source.into(),
            implementation_hook: None,
        }],
        runtime_owner: source.into(),
        native_owner: if path == "std.collections.iter.from_generator" {
            "runtime/native/src/std_collections_iter_exports.c (weak link fallback)".into()
        } else {
            "not-applicable".into()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;

    #[test]
    fn collections_iter_contract_classifies_28_values_12_types_and_18_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("iter contract valid");
        assert_eq!(contract.surfaces.len(), 58);
        assert_eq!(contract.frontend.len(), 58);
        assert_eq!(contract.execution.len(), 28);
        assert_eq!(contract.artifact_abis.len(), 25);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            25
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            3
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
    }

    #[test]
    fn collector_preserves_public_shape_and_trait_without_becoming_opaque() {
        let contract = catalog_contract();
        let declaration = |name: &str| {
            contract
                .surfaces
                .iter()
                .find_map(|surface| {
                    (surface.canonical_path == name).then_some(&surface.declaration)
                })
                .expect("type declaration")
        };
        assert!(matches!(
            declaration("CollectOutcome"),
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) if fields.len() == 2
        ));
        assert!(matches!(
            declaration("CollectError"),
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) if fields.len() == 6
        ));
        assert!(matches!(
            declaration("Collector"),
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Trait { associated_types, methods },
                ..
            }) if associated_types.len() == 1 && methods.len() == 6
        ));
        assert!(matches!(
            declaration("TryCollectError"),
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Sum { constructors },
                ..
            }) if constructors.len() == 3
        ));
    }
}
