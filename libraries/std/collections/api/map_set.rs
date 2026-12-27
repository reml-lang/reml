//! persistent `std.collections.map` / `std.collections.set` authoring source.

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ExecutionContractV3,
    ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};
use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, BuiltinLoweringId, CallingConvention,
    EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2,
    Ownership, OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

pub const MAP_GET: &str = "std.collections.map.get";
pub const MAP_CONTAINS_KEY: &str = "std.collections.map.contains_key";
pub const MAP_LEN: &str = "std.collections.map.len";
pub const MAP_UPDATE: &str = "std.collections.map.update";

const VALUES: &[&str] = &[
    "std.collections.map.from_pairs",
    "std.collections.map.from_list",
    "std.collections.map.empty",
    "std.collections.map.empty_map",
    "std.collections.map.insert",
    "std.collections.map.get",
    "std.collections.map.contains_key",
    "std.collections.map.contains",
    "std.collections.map.to_list",
    "std.collections.map.keys",
    MAP_LEN,
    "std.collections.map.merge",
    "std.collections.map.remove",
    MAP_UPDATE,
    "std.collections.map.values",
    "std.collections.set.empty",
    "std.collections.set.empty_set",
    "std.collections.set.insert",
    "std.collections.set.contains",
    "std.collections.set.is_empty",
    "std.collections.set.difference",
    "std.collections.set.intersection",
    "std.collections.set.union",
    "std.collections.set.from_list",
    "std.collections.set.to_list",
    "std.collections.set.len",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        type_surface("Map", &["K", "V"]),
        type_surface("Set", &["T"]),
    ]);
    let mut frontend = VALUES
        .iter()
        .map(|path| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend([type_frontend("Map"), type_frontend("Set")]);
    let mut execution = VALUES
        .iter()
        .map(|path| value_execution(path))
        .collect::<Vec<_>>();
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|path| direct_abi(path))
        .collect::<Vec<_>>();
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    frontend.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    execution.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    artifact_abis.sort_by(|a, b| a.abi_key.cmp(&b.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn family(path: &str) -> &'static str {
    if path.contains(".map.") {
        "map"
    } else {
        "set"
    }
}
fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: format!("std.collections.{}", family(path)),
        catalog_family: "collections".into(),
        subfamily: Some(format!("{}_persistent", family(path))),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}
fn type_surface(path: &str, parameters: &[&str]) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: format!("std.collections.{}", path.to_lowercase()),
        catalog_family: "collections".into(),
        subfamily: Some(format!("{}_persistent", path.to_lowercase())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters.iter().map(|name| tp(name)).collect(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "libraries/std/collections/src".into(),
            },
        }),
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}
fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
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

fn compares_keys(path: &str) -> bool {
    matches!(
        path,
        "std.collections.map.from_pairs"
            | "std.collections.map.from_list"
            | "std.collections.map.insert"
            | "std.collections.map.get"
            | "std.collections.map.contains_key"
            | "std.collections.map.contains"
            | "std.collections.map.merge"
            | "std.collections.map.remove"
            | MAP_UPDATE
            | "std.collections.set.insert"
            | "std.collections.set.contains"
            | "std.collections.set.difference"
            | "std.collections.set.intersection"
            | "std.collections.set.union"
            | "std.collections.set.from_list"
    )
}

fn signature(path: &str) -> Signature {
    let v = |name: &str| TypeExpr::variable(name);
    let n = |name: &str, args| TypeExpr::named(name, args);
    let map = |k, value| n("Map", vec![k, value]);
    let set = |value| n("Set", vec![value]);
    let list = |value| n("List", vec![value]);
    let tuple = |a, b| n("Tuple", vec![a, b]);
    let k = || v("K");
    let value = || v("V");
    let t = || v("T");
    let (tps, inputs, output): (Vec<&str>, Vec<TypeExpr>, TypeExpr) = match path {
        "std.collections.map.from_pairs" => (
            vec!["K", "V"],
            vec![list(tuple(k(), value()))],
            n("Result", vec![map(k(), value()), n("CollectError", vec![])]),
        ),
        "std.collections.map.from_list" => (
            vec!["K", "V"],
            vec![list(tuple(k(), value()))],
            map(k(), value()),
        ),
        "std.collections.map.empty" | "std.collections.map.empty_map" => {
            (vec!["K", "V"], vec![], map(k(), value()))
        }
        "std.collections.map.insert" => (
            vec!["K", "V"],
            vec![map(k(), value()), k(), value()],
            map(k(), value()),
        ),
        "std.collections.map.get" => (
            vec!["K", "V"],
            vec![map(k(), value()), k()],
            n("Option", vec![value()]),
        ),
        "std.collections.map.contains_key" | "std.collections.map.contains" => (
            vec!["K", "V"],
            vec![map(k(), value()), k()],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "std.collections.map.to_list" => (
            vec!["K", "V"],
            vec![map(k(), value())],
            list(tuple(k(), value())),
        ),
        "std.collections.map.keys" => (
            vec!["K", "V"],
            vec![map(k(), value())],
            n("Iter", vec![k()]),
        ),
        MAP_LEN => (
            vec!["K", "V"],
            vec![map(k(), value())],
            TypeExpr::primitive(PrimitiveType::Int),
        ),
        "std.collections.map.merge" => (
            vec!["K", "V"],
            vec![
                map(k(), value()),
                map(k(), value()),
                TypeExpr::Function {
                    parameters: vec![value(), value()],
                    result: Box::new(value()),
                    effects: EffectSet::default(),
                },
            ],
            map(k(), value()),
        ),
        "std.collections.map.remove" => (
            vec!["K", "V"],
            vec![map(k(), value()), k()],
            tuple(n("Option", vec![value()]), map(k(), value())),
        ),
        MAP_UPDATE => (
            vec!["K", "V"],
            vec![map(k(), value()), k(), option_transform(value())],
            map(k(), value()),
        ),
        "std.collections.map.values" => (
            vec!["K", "V"],
            vec![map(k(), value())],
            n("Iter", vec![value()]),
        ),
        "std.collections.set.empty" | "std.collections.set.empty_set" => {
            (vec!["T"], vec![], set(t()))
        }
        "std.collections.set.insert" => (vec!["T"], vec![set(t()), t()], set(t())),
        "std.collections.set.contains" => (
            vec!["T"],
            vec![set(t()), t()],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "std.collections.set.is_empty" => (
            vec!["T"],
            vec![set(t())],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "std.collections.set.difference"
        | "std.collections.set.intersection"
        | "std.collections.set.union" => (vec!["T"], vec![set(t()), set(t())], set(t())),
        "std.collections.set.from_list" => (vec!["T"], vec![list(t())], set(t())),
        "std.collections.set.to_list" => (vec!["T"], vec![set(t())], list(t())),
        "std.collections.set.len" => (
            vec!["T"],
            vec![set(t())],
            TypeExpr::primitive(PrimitiveType::Int),
        ),
        _ => unreachable!("fixed map/set path"),
    };
    let count = inputs.len();
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: tps
            .into_iter()
            .map(|name| {
                let mut parameter = tp(name);
                if matches!(name, "K" | "T") && compares_keys(path) {
                    parameter.constraints.push("CollectionKey".into());
                }
                parameter
            })
            .collect(),
        parameters: inputs
            .into_iter()
            .enumerate()
            .map(|(i, ty)| Parameter {
                name: format!("arg{i}"),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Owned; count],
            result: Ownership::Owned,
        },
    }
}
/// `(Option<V>) -> Option<V>`: 値を受け取り、`None` を返すと項目を削除する更新関数。
pub(super) fn option_transform(value: TypeExpr) -> TypeExpr {
    let option = TypeExpr::named("Option", vec![value]);
    TypeExpr::Function {
        parameters: vec![option.clone()],
        result: Box::new(option),
        effects: EffectSet::default(),
    }
}
fn tp(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let direct = direct_symbol(path).is_some();
    let custom = matches!(
        path,
        "std.collections.map.empty"
            | "std.collections.map.empty_map"
            | "std.collections.set.empty"
            | "std.collections.set.empty_set"
    );
    let route = if custom {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(format!("{path}.lowering-v1")),
            abi_keys: direct
                .then(|| AbiKey::new(format!("abi:value:{path}")))
                .into_iter()
                .collect(),
        }
    } else if direct {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: if path == "std.collections.map.from_pairs" {
                "現存ABIはfrontendにないduplicate tag引数を要求する".into()
            } else {
                "現存providerはkeyをreml_string_tへ特殊化しておりgeneric K ABIではない".into()
            },
            owner: "runtime/native/src/std_collections_exports.c".into(),
            reopen_condition: "typed adapterでhidden tagを供給する".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: availability(direct, custom),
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
            owner: "SIC2-W5-collections-map-set-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if custom {
            "compiler/backend/llvm/src/codegen.rs::collections-empty-lowering".into()
        } else {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        },
    }
}
fn availability(direct: bool, custom: bool) -> AvailabilityContract {
    let implemented = direct || custom;
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current provider/loweringで実装を確認".into()
        } else if status == Availability::Unsupported {
            "current engine providerがない".into()
        } else {
            "optional profileは未監査として明示".into()
        },
        owner: "SIC2-W5-collections-map-set-FG5".into(),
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
            row(Engine::PublicMir, Availability::NotAudited, "SIC2-W5"),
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
            row(Engine::Jit, Availability::NotAudited, "SIC2-W5"),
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
        "std.collections.map.from_list" => "reml_std_collections_map_from_list",
        "std.collections.map.from_pairs" => "reml_std_collections_map_from_pairs",
        "std.collections.map.empty" => "reml_std_collections_map_empty",
        "std.collections.map.insert" => "reml_std_collections_map_insert",
        "std.collections.map.contains_key" => "reml_std_collections_map_contains_key",
        "std.collections.map.get" => "reml_std_collections_map_get",
        "std.collections.map.to_list" => "reml_std_collections_map_to_list",
        "std.collections.map.keys" => "reml_std_collections_map_keys",
        MAP_LEN => "reml_std_collections_map_len",
        "std.collections.map.merge" => "reml_std_collections_map_merge",
        "std.collections.map.remove" => "reml_std_collections_map_remove",
        MAP_UPDATE => "reml_std_collections_map_update",
        "std.collections.map.values" => "reml_std_collections_map_values",
        "std.collections.set.empty" => "reml_std_collections_set_empty",
        "std.collections.set.empty_set" => "reml_std_collections_set_empty_set",
        "std.collections.set.insert" => "reml_std_collections_set_insert",
        "std.collections.set.contains" => "reml_std_collections_set_contains",
        "std.collections.set.is_empty" => "reml_std_collections_set_is_empty",
        "std.collections.set.difference" => "reml_std_collections_set_difference",
        "std.collections.set.intersection" => "reml_std_collections_set_intersection",
        "std.collections.set.union" => "reml_std_collections_set_union",
        "std.collections.set.from_list" => "reml_std_collections_set_from_list",
        "std.collections.set.to_list" => "reml_std_collections_set_to_list",
        "std.collections.set.len" => "reml_std_collections_set_len",
        _ => return None,
    })
}
fn direct_source(path: &str) -> &'static str {
    if matches!(
        path,
        "std.collections.map.insert"
            | "std.collections.map.empty"
            | "std.collections.map.contains_key"
            | MAP_LEN
            | "std.collections.set.empty"
            | "std.collections.set.empty_set"
            | "std.collections.set.len"
    ) {
        "runtime/native/src/std_collections_exports.c"
    } else {
        "runtime/src/lib.rs"
    }
}
fn ptr() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}
fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = direct_symbol(path)?;
    let source = direct_source(path);
    let rust = source.ends_with("lib.rs");
    let p = |name: &str| AbiParameter {
        name: name.into(),
        ty: ptr(),
        ownership: Ownership::Borrowed,
    };
    let (parameters, result, result_ownership) = match path {
        "std.collections.map.empty"
        | "std.collections.set.empty"
        | "std.collections.set.empty_set" => (vec![], ptr(), Ownership::Owned),
        "std.collections.map.insert" => (
            vec![p("map"), p("key"), p("value")],
            ptr(),
            Ownership::Owned,
        ),
        "std.collections.map.keys" | "std.collections.map.values" => {
            (vec![p("map")], ptr(), Ownership::Owned)
        }
        "std.collections.map.merge" => (
            vec![p("base"), p("delta"), p("resolve")],
            ptr(),
            Ownership::Owned,
        ),
        "std.collections.map.remove" => (vec![p("map"), p("key")], ptr(), Ownership::Owned),
        MAP_UPDATE => (vec![p("map"), p("key"), p("f")], ptr(), Ownership::Owned),
        "std.collections.map.get" => (vec![p("map"), p("key")], ptr(), Ownership::Owned),
        "std.collections.map.contains_key" => (
            vec![p("map"), p("key")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.collections.set.insert" => (vec![p("set"), p("value")], ptr(), Ownership::Owned),
        "std.collections.set.contains" => (
            vec![p("set"), p("value")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        MAP_LEN => (
            vec![p("map")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.collections.set.len" => (
            vec![p("set")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.collections.set.is_empty" => (
            vec![p("container")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.collections.set.difference"
        | "std.collections.set.intersection"
        | "std.collections.set.union" => (vec![p("left"), p("right")], ptr(), Ownership::Owned),
        "std.collections.map.from_pairs"
        | "std.collections.map.from_list"
        | "std.collections.map.to_list"
        | "std.collections.set.from_list"
        | "std.collections.set.to_list" => (vec![p("input")], ptr(), Ownership::Owned),
        _ => unreachable!("direct map/set ABI"),
    };
    Some(ArtifactAbiContractV3 {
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
            abi_variant: "std-collections-map-set-v1".into(),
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;
    #[test]
    fn map_set_contract_classifies_26_values_and_two_types() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 28);
        assert_eq!(c.artifact_abis.len(), 24);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            21
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            4
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn set_contains_has_a_unique_strong_rust_provider() {
        let contract = catalog_contract();
        let abi = contract
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.collections.set.contains")
            .expect("set.contains ABI");
        assert_eq!(abi.providers.len(), 1);
        assert_eq!(
            abi.providers[0].strength,
            ArtifactProviderStrength::StrongRust
        );
        assert_eq!(abi.runtime_owner, "runtime/src/lib.rs");
        assert_eq!(abi.native_owner, "not-applicable");
    }

    #[test]
    fn set_insert_uses_strong_rust_and_empty_and_len_keep_weak_c_owners() {
        let contract = catalog_contract();
        for (operation, strength, runtime_owner, native_owner) in [
            (
                "std.collections.set.insert",
                ArtifactProviderStrength::StrongRust,
                "runtime/src/lib.rs",
                "not-applicable",
            ),
            (
                "std.collections.set.empty",
                ArtifactProviderStrength::WeakC,
                "not-applicable",
                "runtime/native/src/std_collections_exports.c",
            ),
            (
                "std.collections.set.len",
                ArtifactProviderStrength::WeakC,
                "not-applicable",
                "runtime/native/src/std_collections_exports.c",
            ),
        ] {
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == operation)
                .expect("set ABI");
            assert_eq!(abi.providers.len(), 1, "{operation}");
            assert_eq!(abi.providers[0].strength, strength, "{operation}");
            assert_eq!(abi.runtime_owner, runtime_owner, "{operation}");
            assert_eq!(abi.native_owner, native_owner, "{operation}");
        }
    }
}
