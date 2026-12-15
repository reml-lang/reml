//! `std.system.inspect` bounded migration unit.

use super::*;
use crate::stdlib::*;

const VALUES: &[(&str, &str, &str, usize)] = &[
    (
        "std.system.inspect.execution_metrics_scope.sub_scope",
        "std-system-inspect-sub-scope.lowering-v1",
        "reml_std_system_inspect_execution_metrics_sub_scope",
        2,
    ),
    (
        "std.system.inspect.execution_metrics_scope.registry",
        "std-system-inspect-registry.lowering-v1",
        "reml_std_system_inspect_execution_metrics_registry",
        1,
    ),
    (
        "std.system.inspect.execution_metrics_scope.resolved_limits",
        "std-system-inspect-resolved-limits.lowering-v1",
        "reml_std_system_inspect_execution_metrics_resolved_limits",
        1,
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, _, _, _)| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.push(type_surface(
        "MetricsRegistry",
        TypeDeclarationKind::Opaque {
            layout_owner:
                "runtime/src/runtime/runtime_bridge_lane.rs::ExecutionMetricsRegistryView".into(),
        },
    ));
    surfaces.push(type_surface(
        "ResourceLimitDigest",
        TypeDeclarationKind::Alias {
            target: named("ResourceLimitSet"),
        },
    ));
    surfaces.push(type_surface(
        "ExecutionMetricsScope",
        TypeDeclarationKind::Record {
            fields: vec![
                field("registry", named("MetricsRegistry"), 0),
                field("execution_id", named("Str"), 1),
                field("pipeline_id", named("Str"), 2),
                field("node_path", app("List", vec![named("Str")]), 3),
                field("resolved_limits", named("ResourceLimitDigest"), 4),
                field(
                    "execution_plan",
                    app("Option", vec![named("ExecutionPlanDigest")]),
                    5,
                ),
            ],
        },
    ));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES
        .iter()
        .map(|(path, _, _, _)| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(surfaces.iter().filter(|surface| surface.category == StdlibCategory::Type).map(|surface| FrontendSemantics {
        surface_key: surface.key.clone(), signature: None, binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact, source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types".into(),
    }));
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES
            .iter()
            .map(|(path, hook, _, _)| execution(path, hook))
            .collect(),
        artifact_abis: VALUES
            .iter()
            .map(|(path, _, symbol, arity)| abi(path, symbol, *arity))
            .collect(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.system.inspect.execution_metrics_scope".into(),
        catalog_family: "system".into(),
        subfamily: Some("inspect".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}
fn type_surface(path: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.system.inspect".into(),
        catalog_family: "system".into(),
        subfamily: Some("inspect".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}
fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}
fn app(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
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
fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
    surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path), signature: None,
    binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.system.inspect-family-schemes-v1:{path}")) },
    registration_phase: RegistrationPhase::DependentValue, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(),
    fingerprint_policy: FingerprintPolicy::CustomScheme,
    source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_system_inspect".into(),
    }
}

fn execution(path: &str, hook: &str) -> ExecutionContractV3 {
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(hook.into()),
            abi_keys: vec![AbiKey::new(format!("abi:value:{path}"))],
        },
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: evidence(),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: evidence(),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: evidence(),
                },
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/src/runtime/runtime_bridge_lane.rs".into()],
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-inspect-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/codegen.rs".into(),
    }
}
fn evidence() -> AvailabilityEvidence {
    AvailabilityEvidence {
        status: Availability::Supported,
        reason: "current typed route/providerを確認".into(),
        owner: "SIC2-W9-system-inspect-FG5".into(),
        evidence: vec!["runtime/src/lib.rs".into()],
        reopen_condition: "route/provider evidenceが変化する".into(),
    }
}
fn abi(path: &str, symbol: &str, arity: usize) -> ArtifactAbiContractV3 {
    let parameters = (0..arity)
        .map(|index| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            ownership: Ownership::Borrowed,
        })
        .collect();
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-system-inspect-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/runtime/runtime_bridge_lane.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_inspect_contract_classifies_three_values_and_three_types() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 6);
        assert_eq!(contract.execution.len(), 3);
        assert_eq!(contract.artifact_abis.len(), 3);
    }

    #[test]
    fn three_canonical_execution_metrics_scope_paths_have_no_aliases() {
        let contract = catalog_contract();
        for member in ["sub_scope", "registry", "resolved_limits"] {
            let canonical = format!("std.system.inspect.execution_metrics_scope.{member}");
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == canonical)
                .expect("execution_metrics_scope canonical surface");
            assert!(surface.aliases.is_empty());
        }
    }

    #[test]
    fn three_execution_metrics_scope_apis_return_owned_values_from_borrowed_public_records() {
        let contract = catalog_contract();
        for (path, arity) in VALUES.iter().map(|(path, _, _, arity)| (*path, *arity)) {
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .expect("inspect ABI");
            let AbiShape::Explicit {
                parameters,
                result_ownership,
                ..
            } = &abi.shape
            else {
                panic!("explicit inspect ABI")
            };
            assert_eq!(parameters.len(), arity, "{path}");
            assert!(parameters
                .iter()
                .all(|parameter| parameter.ownership == Ownership::Borrowed));
            assert_eq!(*result_ownership, Ownership::Owned, "{path}");
        }
    }
}
