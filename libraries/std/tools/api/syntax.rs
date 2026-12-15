//! `std.tools.syntax` migration unit.
use super::*;
use crate::stdlib::*;

const VALUES: &[(&str, Option<&str>)] = &[
    (
        "std.tools.syntax.apply_standard_capabilities",
        Some("Syntax_u002Eapply_standard_capabilities"),
    ),
    ("std.tools.syntax.collect", Some("Syntax_u002Ecollect")),
    (
        "std.tools.syntax.collect_with_source",
        Some("Syntax_u002Ecollect_with_source"),
    ),
    (
        "std.tools.syntax.standard_capabilities",
        Some("Syntax_u002Estandard_capabilities"),
    ),
];
const TYPES: &[&str] = &["DeriveModel", "LspCapabilities"];
pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, _)| SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            canonical_path: (*path).into(),
            category: StdlibCategory::Value,
            stability: Stability::Stable,
            namespace: "std.tools.syntax".into(),
            catalog_family: "tools".into(),
            subfamily: Some("syntax".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::ValueIdentity,
            specification_owner: "libraries/std/tools/reference.md".into(),
        })
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|name| SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: (*name).into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.tools.syntax".into(),
        catalog_family: "tools".into(),
        subfamily: Some("syntax".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lsp/derive.rs".into(),
            },
        }),
        specification_owner: "libraries/std/tools/reference.md".into(),
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| syntax_signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value {
                FrontendBinding::Custom {
                    id: CustomSchemeId(format!(
                        "std.tools.family-schemes-v1:{}",
                        surface.canonical_path
                    )),
                }
            } else {
                FrontendBinding::None
            },
            registration_phase: if surface.category == StdlibCategory::Value {
                RegistrationPhase::DependentValue
            } else {
                RegistrationPhase::StdlibType
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: if surface.category == StdlibCategory::Value {
                FingerprintPolicy::CustomScheme
            } else {
                FingerprintPolicy::Exact
            },
            source_owner: if surface.category == StdlibCategory::Value {
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_tools".into()
            } else {
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                    .into()
            },
        })
        .collect();
    let execution = VALUES
        .iter()
        .map(|(path, symbol)| ExecutionContractV3 {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            route: symbol.map_or_else(
                || ExecutionRouteV3::Unsupported {
                    reason: "canonical collect provider未実装".into(),
                    owner: "SIC2-W10-tools-syntax-FG3".into(),
                    reopen_condition: "exact provider追加".into(),
                },
                |_| ExecutionRouteV3::DirectNative {
                    abi_key: AbiKey::new(format!("abi:value:{path}")),
                },
            ),
            availability: availability(symbol.is_some()),
            evidence_policy: EvidencePolicy {
                fixtures: vec!["runtime/src/lsp/derive.rs".into()],
                required_engines: Vec::new(),
                owner: "SIC2-W10-tools-syntax-FG5".into(),
            },
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: "runtime/src/lib.rs".into(),
        })
        .collect();
    let artifact_abis = VALUES
        .iter()
        .filter_map(|(path, symbol)| symbol.map(|symbol| abi(path, symbol)))
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn syntax_signature(path: &str) -> Signature {
    let t = || TypeExpr::variable("T");
    let named = |name: &str, args| TypeExpr::named(name, args);
    let (type_parameters, parameters, result, ownership) = match path {
        "std.tools.syntax.collect" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("parser", named("Parser", vec![t()]))],
            named("DeriveModel", Vec::new()),
            vec![Ownership::Borrowed],
        ),
        "std.tools.syntax.collect_with_source" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("parser", named("Parser", vec![t()])),
                ("source", TypeExpr::primitive(PrimitiveType::String)),
                ("config", named("RunConfig", Vec::new())),
            ],
            named("DeriveModel", Vec::new()),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.tools.syntax.standard_capabilities" => (
            Vec::new(),
            vec![("model", named("DeriveModel", Vec::new()))],
            named("LspCapabilities", Vec::new()),
            vec![Ownership::Borrowed],
        ),
        "std.tools.syntax.apply_standard_capabilities" => (
            Vec::new(),
            vec![
                ("model", named("DeriveModel", Vec::new())),
                ("server", named("LspServer", Vec::new())),
            ],
            named("LspServer", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed std.tools.syntax path"),
    };
    Signature {
        id: format!(
            "{}:{path}",
            if path == "std.tools.syntax.apply_standard_capabilities" {
                "p50-tools-test-only-001-v1"
            } else {
                "p50-tools-test-only-002-v1"
            }
        ),
        type_parameters,
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}
fn availability(supported: bool) -> AvailabilityContract {
    let ev = |status| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current providerを確認".into()
        } else {
            "provider未確認".into()
        },
        owner: "SIC2-W10-tools-syntax-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| "runtime/src/lib.rs".into())
            .into_iter()
            .collect(),
        reopen_condition: "provider変更".into(),
    };
    let status = if supported {
        Availability::Supported
    } else {
        Availability::Unsupported
    };
    AvailabilityContract {
        engines: vec![
            EngineAvailability {
                engine: Engine::Frontend,
                availability: ev(Availability::Supported),
            },
            EngineAvailability {
                engine: Engine::LlvmAot,
                availability: ev(status),
            },
            EngineAvailability {
                engine: Engine::DirectRuntime,
                availability: ev(status),
            },
        ],
        targets: vec![TargetAvailability {
            target: "native".into(),
            availability: ev(status),
        }],
        required_features: Vec::new(),
    }
}
fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let ptr = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let parameters = match path {
        "std.tools.syntax.collect" => vec![ptr("parser")],
        "std.tools.syntax.collect_with_source" => {
            vec![ptr("parser"), string("source"), ptr("config")]
        }
        "std.tools.syntax.standard_capabilities" => vec![ptr("model")],
        "std.tools.syntax.apply_standard_capabilities" => vec![ptr("model"), ptr("server")],
        _ => unreachable!(),
    };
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
            abi_variant: "std-tools-syntax-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/lsp/derive.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tools_syntax_contract_classifies_four_values_and_two_types() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 6);
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            2
        );
        assert_eq!(c.artifact_abis.len(), 4);
    }

    #[test]
    fn apply_standard_capabilities_has_full_signature_and_strong_rust_abi() {
        let contract = catalog_contract();
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| {
                entry.surface_key.as_str() == "value:std.tools.syntax.apply_standard_capabilities"
            })
            .expect("apply frontend");
        let signature = frontend.signature.as_ref().expect("complete signature");
        assert_eq!(signature.parameters.len(), 2);
        assert_eq!(signature.ownership.parameters, vec![Ownership::Borrowed; 2]);
        assert_eq!(signature.ownership.result, Ownership::Owned);
        let abi = contract
            .artifact_abis
            .iter()
            .find(|entry| entry.logical_operation == "std.tools.syntax.apply_standard_capabilities")
            .expect("apply ABI");
        assert!(abi
            .providers
            .iter()
            .all(|provider| { provider.strength == ArtifactProviderStrength::StrongRust }));
    }

    #[test]
    fn p50_second_tools_group_has_three_full_syntax_signatures_and_direct_routes() {
        let contract = catalog_contract();
        for path in [
            "std.tools.syntax.collect",
            "std.tools.syntax.collect_with_source",
            "std.tools.syntax.standard_capabilities",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap();
            assert!(frontend.signature.as_ref().is_some_and(|signature| {
                signature.id.starts_with("p50-tools-test-only-002-v1:")
                    && signature.ownership.result == Ownership::Owned
            }));
            assert!(contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .is_some_and(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. })));
            assert!(contract
                .artifact_abis
                .iter()
                .find(|entry| entry.logical_operation == path)
                .is_some_and(|abi| abi
                    .providers
                    .iter()
                    .all(|provider| provider.strength == ArtifactProviderStrength::StrongRust)));
        }
    }
}
