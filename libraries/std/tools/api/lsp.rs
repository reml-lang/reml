//! `std.tools.lsp` migration unit.

use super::*;
use crate::stdlib::*;

const VALUES: &[(&str, &str)] = &[
    (
        "std.tools.lsp.DiagnosticSeverity::Error",
        "Lsp_u002EDiagnosticSeverity_u003A_u003AError",
    ),
    (
        "std.tools.lsp.DiagnosticSeverity::Hint",
        "Lsp_u002EDiagnosticSeverity_u003A_u003AHint",
    ),
    (
        "std.tools.lsp.DiagnosticSeverity::Information",
        "Lsp_u002EDiagnosticSeverity_u003A_u003AInformation",
    ),
    (
        "std.tools.lsp.DiagnosticSeverity::Warning",
        "Lsp_u002EDiagnosticSeverity_u003A_u003AWarning",
    ),
    ("std.tools.lsp.diagnostic", "Lsp_u002Ediagnostic"),
    (
        "std.tools.lsp.diagnostic_related",
        "Lsp_u002Ediagnostic_related",
    ),
    ("std.tools.lsp.encode_publish", "Lsp_u002Eencode_publish"),
    (
        "std.tools.lsp.encode_publish_versioned",
        "Lsp_u002Eencode_publish_versioned",
    ),
    ("std.tools.lsp.position", "Lsp_u002Eposition"),
    ("std.tools.lsp.range", "Lsp_u002Erange"),
    ("std.tools.lsp.server", "Lsp_u002Eserver"),
    ("std.tools.lsp.utf16_character", "Lsp_u002Eutf16_character"),
];
const TYPES: &[&str] = &[
    "LspServer",
    "LspPosition",
    "LspRange",
    "LspDiagnostic",
    "LspDiagnosticSeverity",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, _)| surface(StdlibCategory::Value, path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| surface(StdlibCategory::Type, path)));
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    let mut frontend = surfaces.iter().map(frontend).collect::<Vec<_>>();
    frontend.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|(path, _)| execution(path)).collect(),
        artifact_abis: VALUES
            .iter()
            .map(|(path, symbol)| abi(path, symbol))
            .collect(),
    }
}
fn surface(category: StdlibCategory, path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: "std.tools.lsp".into(),
        catalog_family: "tools".into(),
        subfamily: Some("lsp".into()),
        aliases: Vec::new(),
        declaration: if category == StdlibCategory::Value {
            SurfaceDeclaration::ValueIdentity
        } else {
            SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: Vec::new(),
                declaration: TypeDeclarationKind::Opaque {
                    layout_owner: "runtime/src/lsp".into(),
                },
            })
        },
        specification_owner: "libraries/std/tools/reference.md".into(),
    }
}
fn frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: if surface.category == StdlibCategory::Value {
            authored_signature(&surface.canonical_path)
        } else {
            None
        },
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
    }
}

fn authored_signature(path: &str) -> Option<Signature> {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let list = |ty| TypeExpr::named("List", vec![ty]);
    let (parameters, result, ownership) = match path {
        "std.tools.lsp.server" => (vec![], named("LspServer"), vec![]),
        "std.tools.lsp.position" => (
            vec![("line", int()), ("character", int())],
            named("LspPosition"),
            vec![Ownership::Copy, Ownership::Copy],
        ),
        "std.tools.lsp.utf16_character" => (
            vec![("line_text", string()), ("byte_offset", int())],
            int(),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.tools.lsp.range" => (
            vec![
                ("start_line", int()),
                ("start_character", int()),
                ("end_line", int()),
                ("end_character", int()),
            ],
            named("LspRange"),
            vec![Ownership::Copy; 4],
        ),
        "std.tools.lsp.diagnostic_related" => (
            vec![
                ("range", named("LspRange")),
                ("severity", named("LspDiagnosticSeverity")),
                ("message", string()),
                ("related_uri", string()),
                ("related_range", named("LspRange")),
                ("related_message", string()),
            ],
            named("LspDiagnostic"),
            vec![Ownership::Borrowed; 6],
        ),
        "std.tools.lsp.encode_publish" => (
            vec![
                ("uri", string()),
                ("diagnostics", list(named("LspDiagnostic"))),
            ],
            string(),
            vec![Ownership::Borrowed; 2],
        ),
        "std.tools.lsp.encode_publish_versioned" => (
            vec![
                ("uri", string()),
                ("version", int()),
                ("diagnostics", list(named("LspDiagnostic"))),
            ],
            string(),
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed],
        ),
        _ => return None,
    };
    Some(Signature {
        id: format!("p50-tools-test-only-001-v1:{path}"),
        type_parameters: Vec::new(),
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
            result: if path == "std.tools.lsp.utf16_character" {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        },
    })
}
fn hook(path: &str) -> Option<String> {
    (path == "std.tools.lsp.server" || path.contains("DiagnosticSeverity::"))
        .then(|| format!("{}.lowering-v1", path.replace('.', "-").replace("::", "-")))
}
fn execution(path: &str) -> ExecutionContractV3 {
    let abi_key = AbiKey::new(format!("abi:value:{path}"));
    let route = if let Some(id) = hook(path) {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(id),
            abi_keys: vec![abi_key],
        }
    } else {
        ExecutionRouteV3::DirectNative { abi_key }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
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
            fixtures: vec!["runtime/src/lsp".into()],
            required_engines: Vec::new(),
            owner: "SIC2-W10-tools-lsp-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm".into(),
    }
}
fn evidence() -> AvailabilityEvidence {
    AvailabilityEvidence {
        status: Availability::Supported,
        reason: "current exact Rust providerを確認".into(),
        owner: "SIC2-W10-tools-lsp-FG5".into(),
        evidence: vec!["runtime/src/lib.rs".into()],
        reopen_condition: "provider/routeが変化する".into(),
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
    let int = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        ownership: Ownership::Copy,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let (parameters, result, ownership) = match path {
        p if p == "std.tools.lsp.server" || p.contains("DiagnosticSeverity::") => (
            vec![],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.tools.lsp.position" => (
            vec![int("line"), int("character")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.tools.lsp.utf16_character" => (
            vec![string("line_text"), int("byte_offset")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.tools.lsp.range" => (
            vec![
                int("start_line"),
                int("start_char"),
                int("end_line"),
                int("end_char"),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.tools.lsp.diagnostic" => (
            vec![ptr("range"), ptr("severity"), string("message")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.tools.lsp.diagnostic_related" => (
            vec![
                ptr("range"),
                ptr("severity"),
                string("message"),
                string("related_uri"),
                ptr("related_range"),
                string("related_message"),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.tools.lsp.encode_publish" => (
            vec![string("uri"), ptr("diagnostics")],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Owned,
        ),
        "std.tools.lsp.encode_publish_versioned" => (
            vec![string("uri"), int("version"), ptr("diagnostics")],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Owned,
        ),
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
            result,
            result_ownership: ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-tools-lsp-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/lsp".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tools_lsp_contract_classifies_12_values_and_five_types() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 17);
        assert_eq!(c.artifact_abis.len(), 12);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            5
        );
    }

    #[test]
    fn p50_first_tools_group_has_seven_full_lsp_signatures() {
        let contract = catalog_contract();
        for path in [
            "std.tools.lsp.diagnostic_related",
            "std.tools.lsp.encode_publish",
            "std.tools.lsp.encode_publish_versioned",
            "std.tools.lsp.position",
            "std.tools.lsp.range",
            "std.tools.lsp.server",
            "std.tools.lsp.utf16_character",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect("P50 tools LSP frontend");
            let signature = frontend.signature.as_ref().expect("complete signature");
            assert!(signature.id.starts_with("p50-tools-test-only-001-v1:"));
            assert_eq!(
                signature.parameters.len(),
                signature.ownership.parameters.len()
            );
            assert!(matches!(frontend.binding, FrontendBinding::Custom { .. }));
            let abi = contract
                .artifact_abis
                .iter()
                .find(|entry| entry.logical_operation == path)
                .expect("strong Rust ABI");
            assert!(abi
                .providers
                .iter()
                .all(|provider| { provider.strength == ArtifactProviderStrength::StrongRust }));
        }
    }
}
