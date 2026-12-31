//! `base.builtin.list` subfamily authoring source.

use super::{
    collection_family, collection_namespace, collection_specification, AbiKey, AbiOwnerKey,
    AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration, ConstructorTagPolicy,
    ExecutionContractV3, ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RecordField, RegistrationDependency, RegistrationPhase, StdlibContractV3,
    SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};
use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, CustomSchemeId,
    EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2,
    Ownership, OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

const VALUES: &[(&str, &str)] = &[
    ("base.builtin.list.empty", "list_base"),
    ("base.builtin.list.singleton", "list_base"),
    ("base.builtin.list.is_empty", "list_base"),
    ("base.builtin.list.length", "list_base"),
    ("base.builtin.list.len", "list_base"),
    ("base.builtin.list.range", "list_base"),
    ("base.builtin.list.head", "list_base"),
    ("base.builtin.list.get", "list_base"),
    ("base.builtin.list.pop_back", "list_base"),
    ("base.builtin.list.pop_front", "list_base"),
    ("base.builtin.list.append", "list_transform"),
    ("base.builtin.list.fold", "list_transform"),
    ("base.builtin.list.iter", "list_iteration"),
    ("base.builtin.list.to_iter", "list_iteration"),
    ("base.builtin.list.push_front", "list_transform"),
    ("base.builtin.list.push_back", "list_transform"),
    ("base.builtin.list.filter", "list_transform"),
    ("base.builtin.list.map", "list_transform"),
    ("base.builtin.list.reverse", "list_transform"),
    ("base.builtin.list.contains", "list_query"),
    ("base.builtin.list.find_index", "list_query"),
    ("base.builtin.list.zip", "list_transform"),
    ("base.builtin.list.any", "list_query"),
    ("base.builtin.list.for_each", "list_iteration"),
    ("base.builtin.list.from_iter", "list_iteration"),
    ("base.builtin.list.insert", "list_transform"),
    ("base.builtin.list.remove", "list_transform"),
    ("base.builtin.list.slice", "list_transform"),
];

const BOUNDS_ERROR_KINDS: &[&str] = &["NegativeIndex", "IndexOutOfBounds", "InvalidRange"];
const TO_ITER_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/complex_numbers.reml";

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, subfamily)| value_surface(path, subfamily))
        .collect::<Vec<_>>();
    surfaces.push(list_type_surface());
    surfaces.extend(bounds_type_surfaces());
    let constructors = bounds_constructor_surfaces().collect::<Vec<_>>();
    surfaces.extend(constructors.iter().cloned());
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = surfaces
        .iter()
        .map(|surface| {
            if surface.category == StdlibCategory::Value {
                value_frontend(
                    &surface.canonical_path,
                    list_signature(&surface.canonical_path),
                )
            } else if surface.category == StdlibCategory::Type {
                type_frontend(&surface.canonical_path)
            } else {
                constructor_frontend(surface)
            }
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUES
        .iter()
        .map(|(path, _)| value_execution(path, direct_symbol(path).map(|_| direct_source(path))))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|(path, _)| direct_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

pub(super) fn value_surface(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: collection_namespace(path),
        catalog_family: collection_family(path),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: collection_specification(path),
    }
}

fn list_type_surface() -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, "List"),
        canonical_path: "List".into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "base.builtin.list".into(),
        catalog_family: "builtin".into(),
        subfamily: Some("list_base".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![type_parameter("T")],
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "libraries/std/collections/src/persistent/list.rs".into(),
            },
        }),
        specification_owner: "libraries/base/builtin/reference.md".into(),
    }
}

fn bounds_type_surfaces() -> Vec<SurfaceCatalogEntry> {
    let field = |name: &str, ty, layout_index| RecordField {
        name: name.into(),
        ty,
        layout_index,
    };
    vec![
        SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, "BoundsError"),
            canonical_path: "BoundsError".into(),
            category: StdlibCategory::Type,
            stability: Stability::Stable,
            namespace: "base.builtin.list".into(),
            catalog_family: "builtin".into(),
            subfamily: Some("list_diagnostic".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: Vec::new(),
                declaration: TypeDeclarationKind::Record {
                    fields: vec![
                        field("kind", TypeExpr::named("BoundsErrorKind", vec![]), 0),
                        field("index", TypeExpr::primitive(PrimitiveType::Int), 1),
                        field("length", TypeExpr::primitive(PrimitiveType::Int), 2),
                        field("message", TypeExpr::primitive(PrimitiveType::String), 3),
                    ],
                },
            }),
            specification_owner: "libraries/base/builtin/reference.md".into(),
        },
        SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, "BoundsErrorKind"),
            canonical_path: "BoundsErrorKind".into(),
            category: StdlibCategory::Type,
            stability: Stability::Stable,
            namespace: "base.builtin.list".into(),
            catalog_family: "builtin".into(),
            subfamily: Some("list_diagnostic".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: Vec::new(),
                declaration: TypeDeclarationKind::Sum {
                    constructors: BOUNDS_ERROR_KINDS
                        .iter()
                        .map(|variant| {
                            SurfaceKey::from_category_path(
                                StdlibCategory::Constructor,
                                &format!("BoundsErrorKind::{variant}"),
                            )
                        })
                        .collect(),
                },
            }),
            specification_owner: "libraries/base/builtin/reference.md".into(),
        },
    ]
}

fn bounds_constructor_surfaces() -> impl Iterator<Item = SurfaceCatalogEntry> {
    BOUNDS_ERROR_KINDS.iter().enumerate().map(|(tag, variant)| {
        let path = format!("BoundsErrorKind::{variant}");
        SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
            canonical_path: path,
            category: StdlibCategory::Constructor,
            stability: Stability::Stable,
            namespace: "base.builtin.list".into(),
            catalog_family: "builtin".into(),
            subfamily: Some("list_diagnostic".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "BoundsErrorKind"),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
            specification_owner: "libraries/base/builtin/reference.md".into(),
        }
    })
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

pub(super) fn value_frontend(path: &str, signature: Signature) -> FrontendSemantics {
    let constrained_contains = path == "base.builtin.list.contains";
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature),
        binding: if constrained_contains {
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("{path}.eq-scheme-v1")),
            }
        } else {
            FrontendBinding::Generated
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if constrained_contains {
            FingerprintPolicy::CustomScheme
        } else {
            FingerprintPolicy::Exact
        },
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/collections.rs"
            .into(),
    }
}

fn list_signature(path: &str) -> Signature {
    let v = |name: &str| TypeExpr::variable(name);
    let named = |name: &str, args| TypeExpr::named(name, args);
    let list = |value| named("List", vec![value]);
    let option = |value| named("Option", vec![value]);
    let result = |ok, error| named("Result", vec![ok, error]);
    let tuple = |left, right| named("Tuple", vec![left, right]);
    let function = |parameters, result| TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    };
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let t = || v("T");
    let (parameters, inputs, output): (Vec<&str>, Vec<TypeExpr>, TypeExpr) = match path {
        "base.builtin.list.empty" => (vec!["T"], vec![], list(t())),
        "base.builtin.list.singleton" => (vec!["T"], vec![t()], list(t())),
        "base.builtin.list.is_empty" => (vec!["T"], vec![list(t())], boolean()),
        "base.builtin.list.length" | "base.builtin.list.len" => (vec!["T"], vec![list(t())], int()),
        "base.builtin.list.range" => (vec![], vec![int(), int()], list(int())),
        "base.builtin.list.head" => (vec!["T"], vec![list(t())], option(t())),
        "base.builtin.list.get" => (vec!["T"], vec![list(t()), int()], option(t())),
        "base.builtin.list.pop_back" => (vec!["T"], vec![list(t())], option(tuple(list(t()), t()))),
        "base.builtin.list.pop_front" => {
            (vec!["T"], vec![list(t())], option(tuple(t(), list(t()))))
        }
        "base.builtin.list.append" => (vec!["T"], vec![list(t()), list(t())], list(t())),
        "base.builtin.list.fold" => (
            vec!["T", "S"],
            vec![list(t()), v("S"), function(vec![v("S"), t()], v("S"))],
            v("S"),
        ),
        "base.builtin.list.iter" | "base.builtin.list.to_iter" => {
            (vec!["T"], vec![list(t())], named("Iter", vec![t()]))
        }
        "base.builtin.list.push_front" | "base.builtin.list.push_back" => {
            (vec!["T"], vec![list(t()), t()], list(t()))
        }
        "base.builtin.list.filter" => (
            vec!["T"],
            vec![list(t()), function(vec![t()], boolean())],
            list(t()),
        ),
        "base.builtin.list.map" => (
            vec!["T", "U"],
            vec![list(t()), function(vec![t()], v("U"))],
            list(v("U")),
        ),
        "base.builtin.list.reverse" => (vec!["T"], vec![list(t())], list(t())),
        "base.builtin.list.contains" => (vec!["T"], vec![list(t()), t()], boolean()),
        "base.builtin.list.find_index" => (
            vec!["T"],
            vec![list(t()), function(vec![t()], boolean())],
            option(int()),
        ),
        "base.builtin.list.zip" => (
            vec!["A", "B"],
            vec![list(v("A")), list(v("B"))],
            list(tuple(v("A"), v("B"))),
        ),
        "base.builtin.list.any" => (
            vec!["T"],
            vec![list(t()), function(vec![t()], boolean())],
            boolean(),
        ),
        "base.builtin.list.for_each" => (
            vec!["T"],
            vec![list(t()), function(vec![t()], unit())],
            unit(),
        ),
        "base.builtin.list.from_iter" => (
            vec!["T"],
            vec![named("Iter", vec![t()])],
            result(list(t()), named("CollectError", vec![])),
        ),
        "base.builtin.list.insert" => (
            vec!["T"],
            vec![list(t()), int(), t()],
            result(list(t()), named("BoundsError", vec![])),
        ),
        "base.builtin.list.remove" => (
            vec!["T"],
            vec![list(t()), int()],
            result(tuple(t(), list(t())), named("BoundsError", vec![])),
        ),
        "base.builtin.list.slice" => (
            vec!["T"],
            vec![list(t()), named("Range", vec![int()])],
            result(list(t()), named("BoundsError", vec![])),
        ),
        _ => unreachable!("fixed list path"),
    };
    let parameter_count = inputs.len();
    let mut ownership = vec![Ownership::Owned; parameter_count];
    if matches!(
        path,
        "base.builtin.list.head"
            | "base.builtin.list.get"
            | "base.builtin.list.is_empty"
            | "base.builtin.list.len"
            | "base.builtin.list.length"
    ) {
        ownership[0] = Ownership::Borrowed;
    }
    if path == "base.builtin.list.append" {
        ownership.fill(Ownership::Borrowed);
    }
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: parameters
            .into_iter()
            .map(|name| {
                let mut parameter = type_parameter(name);
                if path == "base.builtin.list.contains" && name == "T" {
                    parameter.constraints.push("Eq".into());
                }
                if name == "T"
                    && matches!(
                        path,
                        "base.builtin.list.head"
                            | "base.builtin.list.get"
                            | "base.builtin.list.append"
                    )
                {
                    parameter.constraints.push("Shareable".into());
                }
                parameter
            })
            .collect(),
        parameters: inputs
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

pub(super) fn type_parameter(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

/// `source` is the file that implements the operation, if it has a native implementation.
pub(super) fn value_execution(path: &str, source: Option<&str>) -> ExecutionContractV3 {
    let direct = source.is_some();
    let mut fixtures = vec![source
        .unwrap_or("compiler/contracts/data/stdlib_implementation_inventory.json")
        .into()];
    let mut required_engines = if direct {
        vec![Engine::DirectRuntime, Engine::LlvmAot]
    } else {
        Vec::new()
    };
    if path == "base.builtin.list.to_iter" {
        fixtures.push(TO_ITER_FIXTURE.into());
        required_engines.push(Engine::PublicMir);
    }
    let route = if direct {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: if path == "base.builtin.list.fold" {
                "現存C providerはgeneric Sをi64へ特殊化しておりcanonical ABIではない".into()
            } else {
                "canonical generic provider/loweringがない".into()
            },
            owner: "libraries/std/collections/src/persistent/list.rs".into(),
            reopen_condition: "generic ABI providerとfamily fixtureを追加する".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: list_availability(path, direct),
        evidence_policy: EvidencePolicy {
            fixtures,
            required_engines,
            owner: "SIC2-W5-collections-list-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if direct {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            "libraries/std/collections/src/persistent/list.rs".into()
        },
    }
}

fn list_availability(path: &str, direct: bool) -> AvailabilityContract {
    let implemented = direct;
    let (public_execution, smoke) = if path == "base.builtin.list.from_iter" {
        (
            Availability::Supported,
            "tests/examples/runtime_smoke/std-canonical-collections-try-collect-smoke.reml",
        )
    } else {
        (Availability::NotAudited, "SIC2-W5")
    };
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current provider/loweringで実装を確認".into(),
            Availability::Unsupported => "current engine providerがない".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "optional profileは未監査として明示".into(),
        },
        owner: "SIC2-W5-collections-list-FG5".into(),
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
            if matches!(
                path,
                "base.builtin.list.get" | "base.builtin.list.length" | "base.builtin.list.len"
            ) {
                row(
                    Engine::PublicMir,
                    Availability::Supported,
                    "tools/reml/tests/reml_cli_shell.rs",
                )
            } else if path == "base.builtin.list.to_iter" {
                row(Engine::PublicMir, Availability::Supported, TO_ITER_FIXTURE)
            } else {
                row(Engine::PublicMir, public_execution, smoke)
            },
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
            row(Engine::Jit, public_execution, smoke),
            row(Engine::Interpreter, Availability::NotAudited, "SIC2-W5"),
            row(Engine::Wasm, Availability::NotAudited, "SIC2-W5"),
        ],
        targets: vec![
            TargetAvailability {
                target: "native".into(),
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
                availability: ev(Availability::NotAudited, "SIC2-W5"),
            },
        ],
        required_features: Vec::new(),
    }
}

fn direct_symbol(path: &str) -> Option<&'static str> {
    Some(match path {
        "base.builtin.list.empty" => "reml_std_collections_list_empty",
        "base.builtin.list.push_front" => "reml_std_collections_list_push_front",
        "base.builtin.list.push_back" => "reml_std_collections_list_push_back",
        "base.builtin.list.append" => "reml_std_collections_list_append",
        "base.builtin.list.singleton" => "reml_std_collections_list_singleton",
        "base.builtin.list.map" => "reml_std_collections_list_map",
        "base.builtin.list.pop_back" => "reml_std_collections_list_pop_back",
        "base.builtin.list.find_index" => "reml_std_collections_list_find_index",
        "base.builtin.list.fold" => "reml_std_collections_list_fold",
        "base.builtin.list.for_each" => "reml_std_collections_list_for_each",
        "base.builtin.list.get" => "reml_std_collections_list_get",
        "base.builtin.list.any" => "reml_std_collections_list_any",
        "base.builtin.list.contains" => "reml_std_collections_list_contains",
        "base.builtin.list.iter" => "reml_std_collections_list_iter",
        "base.builtin.list.to_iter" => "reml_std_collections_list_to_iter",
        "base.builtin.list.filter" => "std_u002Ecollections_u002Elist_u002Efilter",
        "base.builtin.list.is_empty" => "std_u002Ecollections_u002Elist_u002Eis_empty",
        "base.builtin.list.pop_front" => "std_u002Ecollections_u002Elist_u002Epop_front",
        "base.builtin.list.head" => "List_u002Ehead",
        "base.builtin.list.range" => "List_u002Erange",
        "base.builtin.list.reverse" => "std_u002Ecollections_u002Elist_u002Ereverse",
        "base.builtin.list.length" => "std_u002Ecollections_u002Elist_u002Elength",
        "base.builtin.list.len" => "reml_std_collections_list_len",
        "base.builtin.list.zip" => "std_u002Ecollections_u002Elist_u002Ezip",
        "base.builtin.list.from_iter" => "reml_std_collections_list_from_iter",
        "base.builtin.list.insert" => "reml_std_collections_list_insert",
        "base.builtin.list.remove" => "reml_std_collections_list_remove",
        "base.builtin.list.slice" => "reml_std_collections_list_slice",
        _ => return None,
    })
}

fn direct_source(path: &str) -> &'static str {
    if matches!(
        path,
        "base.builtin.list.empty"
            | "base.builtin.list.push_front"
            | "base.builtin.list.push_back"
            | "base.builtin.list.append"
            | "base.builtin.list.iter"
    ) {
        "runtime/native/src/std_collections_iter_exports.c"
    } else {
        "runtime/src/lib.rs"
    }
}

fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = direct_symbol(path)?;
    let i64_parameter = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        ownership: Ownership::Copy,
    };
    let (parameters, result, result_ownership) = match path {
        "base.builtin.list.empty" => (vec![], pointer_result(), Ownership::Owned),
        "base.builtin.list.push_front"
        | "base.builtin.list.push_back"
        | "base.builtin.list.append"
        | "base.builtin.list.zip"
        | "base.builtin.list.map" => (
            vec![pointer("left"), pointer("right")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.iter"
        | "base.builtin.list.to_iter"
        | "base.builtin.list.pop_back"
        | "base.builtin.list.pop_front"
        | "base.builtin.list.head"
        | "base.builtin.list.reverse"
        | "base.builtin.list.from_iter" => {
            (vec![pointer("list")], pointer_result(), Ownership::Owned)
        }
        "base.builtin.list.singleton" => {
            (vec![pointer("value")], pointer_result(), Ownership::Owned)
        }
        "base.builtin.list.insert" => (
            vec![pointer("list"), i64_parameter("index"), pointer("value")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.remove" => (
            vec![pointer("list"), i64_parameter("index")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.slice" => (
            vec![pointer("list"), pointer("range")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.filter" => (
            vec![pointer("list"), pointer("predicate")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.find_index" | "base.builtin.list.for_each" => (
            vec![pointer("list"), pointer("closure")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.fold" => (
            vec![pointer("list"), pointer("init"), pointer("closure")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.get" => (
            vec![pointer("list"), i64_parameter("index")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.any" => (
            vec![pointer("list"), pointer("predicate")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "base.builtin.list.contains" => (
            vec![pointer("list"), pointer("value")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "base.builtin.list.range" => (
            vec![i64_parameter("start"), i64_parameter("end")],
            pointer_result(),
            Ownership::Owned,
        ),
        "base.builtin.list.is_empty" => (
            vec![pointer("list")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "base.builtin.list.length" | "base.builtin.list.len" => (
            vec![pointer("list")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        _ => unreachable!("direct list ABI"),
    };
    Some(native_abi(
        path,
        symbol,
        direct_source(path),
        parameters,
        result,
        result_ownership,
    ))
}

pub(super) fn native_abi(
    path: &str,
    symbol: &str,
    source: &str,
    parameters: Vec<AbiParameter>,
    result: AbiType,
    result_ownership: Ownership,
) -> ArtifactAbiContractV3 {
    let rust = source.ends_with("lib.rs");
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: if rust {
                ArtifactKind::RustStaticlib
            } else {
                ArtifactKind::NativeArchive
            },
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: if rust {
                ArtifactProviderStrength::StrongRust
            } else {
                ArtifactProviderStrength::WeakC
            },
            abi_variant: "std-collections-list-v1".into(),
            source_owner: source.into(),
            implementation_hook: None,
        }],
        runtime_owner: if rust {
            source.into()
        } else {
            "not-applicable".into()
        },
        native_owner: if rust {
            "not-applicable".into()
        } else {
            source.into()
        },
    }
}

pub(super) fn pointer(name: &str) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty: pointer_result(),
        ownership: Ownership::Borrowed,
    }
}

pub(super) fn pointer_result() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;

    #[test]
    fn collections_list_contract_classifies_28_values_three_types_and_three_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("list contract valid");
        assert_eq!(contract.surfaces.len(), 34);
        assert_eq!(contract.frontend.len(), 34);
        assert_eq!(contract.execution.len(), 28);
        assert_eq!(contract.artifact_abis.len(), 28);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            28
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            0
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
        let contains = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:base.builtin.list.contains")
            .expect("List.contains frontend contract");
        assert!(matches!(contains.binding, FrontendBinding::Custom { .. }));
        assert_eq!(
            contains
                .signature
                .as_ref()
                .expect("contains signature")
                .type_parameters[0]
                .constraints,
            vec!["Eq"]
        );
    }
}
