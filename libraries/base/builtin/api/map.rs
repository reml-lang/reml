//! persistent `base.builtin.map` authoring source.

use super::{
    collection_family, collection_namespace, collection_specification, AbiKey, AbiOwnerKey,
    AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ExecutionContractV3, ExecutionRouteV3,
    FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole, RegistrationPhase,
    StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TypeDeclaration,
    TypeDeclarationKind,
};
use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, BuiltinLoweringId, CallingConvention,
    EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2,
    Ownership, OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

pub const MAP_GET: &str = "base.builtin.map.get";
pub const MAP_CONTAINS_KEY: &str = "base.builtin.map.contains_key";
pub const MAP_LEN: &str = "base.builtin.map.len";
pub const MAP_UPDATE: &str = "base.builtin.map.update";

const VALUES: &[&str] = &[
    "base.builtin.map.from_pairs",
    "base.builtin.map.from_list",
    "base.builtin.map.empty",
    "base.builtin.map.empty_map",
    "base.builtin.map.insert",
    "base.builtin.map.get",
    "base.builtin.map.contains_key",
    "base.builtin.map.contains",
    "base.builtin.map.to_list",
    "base.builtin.map.keys",
    MAP_LEN,
    "base.builtin.map.merge",
    "base.builtin.map.remove",
    MAP_UPDATE,
    "base.builtin.map.values",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path, "map_persistent"))
        .collect::<Vec<_>>();
    surfaces.push(type_surface("Map", "base.builtin.map", &["K", "V"]));
    let mut frontend = VALUES
        .iter()
        .map(|path| value_frontend(path, map_signature(path)))
        .collect::<Vec<_>>();
    frontend.push(type_frontend("Map"));
    let mut execution = VALUES
        .iter()
        .map(|path| {
            value_execution(
                path,
                direct_symbol(path).map(|_| direct_source(path)),
                matches!(
                    *path,
                    "base.builtin.map.empty" | "base.builtin.map.empty_map"
                ),
            )
        })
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
pub(super) fn type_surface(
    path: &str,
    namespace: &str,
    parameters: &[&str],
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: namespace.into(),
        catalog_family: collection_family(namespace),
        subfamily: Some(format!("{}_persistent", path.to_lowercase())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters.iter().map(|name| tp(name)).collect(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "libraries/std/collections/src".into(),
            },
        }),
        specification_owner: collection_specification(namespace),
    }
}
pub(super) fn value_frontend(path: &str, signature: Signature) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature),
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
pub(super) fn type_frontend(path: &str) -> FrontendSemantics {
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
        "base.builtin.map.from_pairs"
            | "base.builtin.map.from_list"
            | "base.builtin.map.insert"
            | "base.builtin.map.get"
            | "base.builtin.map.contains_key"
            | "base.builtin.map.contains"
            | "base.builtin.map.merge"
            | "base.builtin.map.remove"
            | MAP_UPDATE
    )
}

fn map_signature(path: &str) -> Signature {
    let v = |name: &str| TypeExpr::variable(name);
    let n = |name: &str, args| TypeExpr::named(name, args);
    let map = |k, value| n("Map", vec![k, value]);
    let list = |value| n("List", vec![value]);
    let tuple = |a, b| n("Tuple", vec![a, b]);
    let k = || v("K");
    let value = || v("V");
    let (tps, inputs, output): (Vec<&str>, Vec<TypeExpr>, TypeExpr) = match path {
        "base.builtin.map.from_pairs" => (
            vec!["K", "V"],
            vec![list(tuple(k(), value()))],
            n("Result", vec![map(k(), value()), n("CollectError", vec![])]),
        ),
        "base.builtin.map.from_list" => (
            vec!["K", "V"],
            vec![list(tuple(k(), value()))],
            map(k(), value()),
        ),
        "base.builtin.map.empty" | "base.builtin.map.empty_map" => {
            (vec!["K", "V"], vec![], map(k(), value()))
        }
        "base.builtin.map.insert" => (
            vec!["K", "V"],
            vec![map(k(), value()), k(), value()],
            map(k(), value()),
        ),
        "base.builtin.map.get" => (
            vec!["K", "V"],
            vec![map(k(), value()), k()],
            n("Option", vec![value()]),
        ),
        "base.builtin.map.contains_key" | "base.builtin.map.contains" => (
            vec!["K", "V"],
            vec![map(k(), value()), k()],
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        "base.builtin.map.to_list" => (
            vec!["K", "V"],
            vec![map(k(), value())],
            list(tuple(k(), value())),
        ),
        "base.builtin.map.keys" => (
            vec!["K", "V"],
            vec![map(k(), value())],
            n("Iter", vec![k()]),
        ),
        MAP_LEN => (
            vec!["K", "V"],
            vec![map(k(), value())],
            TypeExpr::primitive(PrimitiveType::Int),
        ),
        "base.builtin.map.merge" => (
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
        "base.builtin.map.remove" => (
            vec!["K", "V"],
            vec![map(k(), value()), k()],
            tuple(n("Option", vec![value()]), map(k(), value())),
        ),
        MAP_UPDATE => (
            vec!["K", "V"],
            vec![map(k(), value()), k(), option_transform(value())],
            map(k(), value()),
        ),
        "base.builtin.map.values" => (
            vec!["K", "V"],
            vec![map(k(), value())],
            n("Iter", vec![value()]),
        ),
        _ => unreachable!("fixed map path"),
    };
    let compared = compares_keys(path).then_some("K");
    signature(path, &tps, compared, inputs, output)
}

/// `compared` is the type parameter whose values the operation compares as keys.
pub(super) fn signature(
    path: &str,
    type_parameters: &[&str],
    compared: Option<&str>,
    inputs: Vec<TypeExpr>,
    result: TypeExpr,
) -> Signature {
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: type_parameters
            .iter()
            .map(|name| {
                let mut parameter = tp(name);
                if compared == Some(*name) {
                    parameter.constraints.push("CollectionKey".into());
                }
                parameter
            })
            .collect(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Owned; inputs.len()],
            result: Ownership::Owned,
        },
        parameters: inputs
            .into_iter()
            .enumerate()
            .map(|(i, ty)| Parameter {
                name: format!("arg{i}"),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet::default(),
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

/// `source` is the file that implements the operation, if it has a native implementation.
/// `custom` marks operations that the LLVM backend lowers itself.
pub(super) fn value_execution(
    path: &str,
    source: Option<&str>,
    custom: bool,
) -> ExecutionContractV3 {
    let direct = source.is_some();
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
            reason: if path == "base.builtin.map.from_pairs" {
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
            } else {
                source
                    .unwrap_or("compiler/contracts/data/stdlib_implementation_inventory.json")
                    .into()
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
        "base.builtin.map.from_list" => "reml_std_collections_map_from_list",
        "base.builtin.map.from_pairs" => "reml_std_collections_map_from_pairs",
        "base.builtin.map.empty" => "reml_std_collections_map_empty",
        "base.builtin.map.insert" => "reml_std_collections_map_insert",
        "base.builtin.map.contains_key" => "reml_std_collections_map_contains_key",
        "base.builtin.map.get" => "reml_std_collections_map_get",
        "base.builtin.map.to_list" => "reml_std_collections_map_to_list",
        "base.builtin.map.keys" => "reml_std_collections_map_keys",
        MAP_LEN => "reml_std_collections_map_len",
        "base.builtin.map.merge" => "reml_std_collections_map_merge",
        "base.builtin.map.remove" => "reml_std_collections_map_remove",
        MAP_UPDATE => "reml_std_collections_map_update",
        "base.builtin.map.values" => "reml_std_collections_map_values",
        _ => return None,
    })
}
fn direct_source(path: &str) -> &'static str {
    if matches!(
        path,
        "base.builtin.map.insert"
            | "base.builtin.map.empty"
            | "base.builtin.map.contains_key"
            | MAP_LEN
    ) {
        "runtime/native/src/std_collections_exports.c"
    } else {
        "runtime/src/lib.rs"
    }
}
pub(super) fn ptr() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}
fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = direct_symbol(path)?;
    let (parameters, result, result_ownership) = match path {
        "base.builtin.map.empty" => (vec![], ptr(), Ownership::Owned),
        "base.builtin.map.insert" => (
            vec![p("map"), p("key"), p("value")],
            ptr(),
            Ownership::Owned,
        ),
        "base.builtin.map.keys" | "base.builtin.map.values" => {
            (vec![p("map")], ptr(), Ownership::Owned)
        }
        "base.builtin.map.merge" => (
            vec![p("base"), p("delta"), p("resolve")],
            ptr(),
            Ownership::Owned,
        ),
        "base.builtin.map.remove" => (vec![p("map"), p("key")], ptr(), Ownership::Owned),
        MAP_UPDATE => (vec![p("map"), p("key"), p("f")], ptr(), Ownership::Owned),
        "base.builtin.map.get" => (vec![p("map"), p("key")], ptr(), Ownership::Owned),
        "base.builtin.map.contains_key" => (
            vec![p("map"), p("key")],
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
        "base.builtin.map.from_pairs"
        | "base.builtin.map.from_list"
        | "base.builtin.map.to_list" => (vec![p("input")], ptr(), Ownership::Owned),
        _ => unreachable!("direct map ABI"),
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

/// A borrowed boxed value.
pub(super) fn p(name: &str) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty: ptr(),
        ownership: Ownership::Borrowed,
    }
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;
    #[test]
    fn map_contract_classifies_15_values_and_one_type() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 16);
        assert_eq!(c.artifact_abis.len(), 13);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            12
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            2
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            1
        );
    }
}
