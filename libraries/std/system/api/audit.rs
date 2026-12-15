//! `std.system.diagnostics` / `std.system.audit` bounded migration unit.

use super::*;
use crate::stdlib::*;

/// Public path identifying the audit record in type checking and MIR.
pub const AUDIT_ENVELOPE_TYPE: &str = "std.system.audit.AuditEnvelope";

pub const VALUES: &[&str] = &[
    "std.system.audit.apply_policy",
    "std.system.audit.audit_with_policy",
    "std.system.audit.emit",
    "std.system.audit.new_context",
    "std.system.audit.with_context",
    "std.system.audit.with_metadata",
    "std.system.audit.write_file",
    "std.system.diagnostics.emit",
];

const TYPES: &[&str] = &[
    "AuditError",
    "AuditErrorKind",
    "AuditContext",
    "AuditEnvelope",
    "AuditEvent",
    "AuditLevel",
    "AuditPolicy",
    "AuditSink",
];

const AUDIT_LEVEL_VARIANTS: &[&str] = &["Off", "Error", "Warning", "Info", "Debug", "Trace"];
const AUDIT_ERROR_KIND_VARIANTS: &[&str] = &["Transport", "Encoding", "PolicyViolation"];

const AUDIT_EVENT_VARIANTS: &[(&str, Option<&str>)] = &[
    ("PipelineStarted", None),
    ("PipelineCompleted", None),
    ("PipelineFailed", None),
    ("CapabilityMismatch", None),
    ("AsyncSupervisorRestarted", None),
    ("AsyncSupervisorExhausted", None),
    ("ConfigCompatChanged", None),
    ("EnvMutation", None),
    ("FiberSpawned", None),
    ("FiberYielded", None),
    ("FiberParked", None),
    ("FiberWoken", None),
    ("FiberCompleted", None),
    ("FiberDropped", None),
    ("Custom", Some("Str")),
];

const ROUTES: &[(&str, &str, Option<&str>)] = &[
    (
        "std.system.audit.emit",
        "std-system-audit-emit.lowering-v2",
        Some("reml_std_system_audit_emit"),
    ),
    (
        "std.system.diagnostics.emit",
        "std-system-diagnostics-emit.lowering-v1",
        Some("reml_std_system_diagnostics_emit"),
    ),
];

const DIRECT_ROUTES: &[(&str, &str)] = &[
    (
        "std.system.audit.apply_policy",
        "reml_std_system_audit_apply_policy",
    ),
    (
        "std.system.audit.with_context",
        "reml_std_system_audit_with_context",
    ),
    (
        "std.system.audit.audit_with_policy",
        "reml_std_system_audit_audit_with_policy",
    ),
    (
        "std.system.audit.new_context",
        "reml_std_system_audit_new_context",
    ),
    (
        "std.system.audit.with_metadata",
        "reml_std_system_audit_with_metadata",
    ),
    (
        "std.system.audit.write_file",
        "reml_std_system_audit_write_file",
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| type_surface(path)));
    surfaces.extend(
        AUDIT_EVENT_VARIANTS
            .iter()
            .enumerate()
            .map(|(tag, (variant, payload))| {
                constructor_surface("AuditEvent", variant, *payload, tag as u32)
            }),
    );
    surfaces.extend(
        AUDIT_LEVEL_VARIANTS
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor_surface("AuditLevel", variant, None, tag as u32)),
    );
    surfaces.extend(
        AUDIT_ERROR_KIND_VARIANTS
            .iter()
            .enumerate()
            .map(|(tag, variant)| constructor_surface("AuditErrorKind", variant, None, tag as u32)),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES
        .iter()
        .map(|path| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|path| type_frontend(path)));
    frontend.extend(
        AUDIT_EVENT_VARIANTS
            .iter()
            .map(|(variant, _)| constructor_frontend("AuditEvent", variant)),
    );
    frontend.extend(
        AUDIT_LEVEL_VARIANTS
            .iter()
            .map(|variant| constructor_frontend("AuditLevel", variant)),
    );
    frontend.extend(
        AUDIT_ERROR_KIND_VARIANTS
            .iter()
            .map(|variant| constructor_frontend("AuditErrorKind", variant)),
    );
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: ROUTES
            .iter()
            .filter_map(|(path, _, symbol)| symbol.map(|symbol| abi(path, symbol)))
            .chain(DIRECT_ROUTES.iter().map(|(path, symbol)| abi(path, symbol)))
            .collect(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("system path").0.into(),
        catalog_family: "system".into(),
        subfamily: Some(
            if path.starts_with("std.system.audit.") {
                "audit"
            } else {
                "diagnostics"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let named = |path: &str, arguments| TypeExpr::named(path, arguments);
    let declaration = if path == "AuditError" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("kind", named("AuditErrorKind", vec![])),
                ("message", named("Str", vec![])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "AuditErrorKind" {
        TypeDeclarationKind::Sum {
            constructors: AUDIT_ERROR_KIND_VARIANTS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("AuditErrorKind::{variant}"),
                    )
                })
                .collect(),
        }
    } else if path == "AuditLevel" {
        TypeDeclarationKind::Sum {
            constructors: AUDIT_LEVEL_VARIANTS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("AuditLevel::{variant}"),
                    )
                })
                .collect(),
        }
    } else if path == "AuditPolicy" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("level", named("AuditLevel", vec![])),
                (
                    "include_patterns",
                    named("List", vec![named("Str", vec![])]),
                ),
                (
                    "exclude_patterns",
                    named("List", vec![named("Str", vec![])]),
                ),
                (
                    "retention_days",
                    named("Option", vec![named("UInt32", vec![])]),
                ),
                ("anonymize_pii", TypeExpr::primitive(PrimitiveType::Bool)),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "AuditSink" {
        TypeDeclarationKind::Alias {
            target: TypeExpr::Function {
                parameters: vec![named("Diagnostic", vec![])],
                result: Box::new(named(
                    "Result",
                    vec![
                        TypeExpr::primitive(PrimitiveType::Unit),
                        named("AuditError", vec![]),
                    ],
                )),
                effects: EffectSet::default(),
            },
        }
    } else if path == "AuditContext" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("domain", named("Str", vec![])),
                ("subject", named("Str", vec![])),
                ("sink", named("AuditSink", vec![])),
                (
                    "metadata",
                    named("Map", vec![named("Str", vec![]), named("Json", vec![])]),
                ),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "AuditEnvelope" {
        let option = |ty| named("Option", vec![ty]);
        TypeDeclarationKind::Record {
            fields: vec![
                ("audit_id", option(named("Uuid", vec![]))),
                ("change_set", option(named("Json", vec![]))),
                ("capability", option(named("CapabilityId", vec![]))),
                (
                    "metadata",
                    named("Map", vec![named("Str", vec![]), named("Json", vec![])]),
                ),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "AuditEvent" {
        TypeDeclarationKind::Sum {
            constructors: AUDIT_EVENT_VARIANTS
                .iter()
                .map(|(variant, _)| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("AuditEvent::{variant}"),
                    )
                })
                .collect(),
        }
    } else {
        TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/audit".into(),
        }
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.system.audit".into(),
        catalog_family: "system".into(),
        subfamily: Some("audit".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn constructor_surface(
    owner: &str,
    variant: &str,
    payload: Option<&str>,
    tag: u32,
) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: format!("std.system.audit.{owner}"),
        catalog_family: "system".into(),
        subfamily: Some("audit".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: payload
                .into_iter()
                .map(|name| TypeExpr::named(name, vec![]))
                .collect(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: value_signature(path),
        binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.system.audit-family-schemes-v1:{path}")) },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_system_audit".into(),
    }
}

fn value_signature(path: &str) -> Option<Signature> {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let result = |value| TypeExpr::named("Result", vec![value, named("AuditError")]);
    let unit = TypeExpr::primitive(PrimitiveType::Unit);
    let metadata = TypeExpr::named("Map", vec![named("Str"), named("Json")]);
    let (parameters, result, effects, ownership) = match path {
        "std.system.audit.apply_policy" => (
            vec![
                ("event", named("AuditEvent")),
                ("policy", named("AuditPolicy")),
            ],
            TypeExpr::named("Option", vec![named("AuditEvent")]),
            vec!["audit".into()],
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.system.audit.emit" => (
            vec![
                ("diagnostic", named("Diagnostic")),
                ("sink", named("AuditSink")),
            ],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("AuditError"),
                ],
            ),
            vec!["audit".into()],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.system.audit.with_context" => (
            vec![
                ("event", named("AuditEvent")),
                ("context", named("AuditContext")),
            ],
            named("AuditEvent"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.system.audit.audit_with_policy" => (
            vec![
                ("event", named("AuditEvent")),
                ("sink", named("AuditSink")),
                ("policy", named("AuditPolicy")),
            ],
            result(unit),
            vec!["audit".into()],
            vec![Ownership::Borrowed; 3],
        ),
        "std.system.audit.new_context" => (
            vec![
                ("domain", named("Str")),
                ("subject", named("Str")),
                ("sink", named("AuditSink")),
            ],
            result(named("AuditContext")),
            Vec::new(),
            vec![Ownership::Borrowed; 3],
        ),
        "std.system.audit.with_metadata" => (
            vec![("context", named("AuditContext")), ("metadata", metadata)],
            named("AuditContext"),
            Vec::new(),
            vec![Ownership::Borrowed; 2],
        ),
        "std.system.audit.write_file" => (
            vec![
                ("event", named("AuditEvent")),
                ("directory", named("Str")),
                ("policy", named("AuditPolicy")),
            ],
            result(unit),
            vec!["audit".into(), "io".into()],
            vec![Ownership::Borrowed; 3],
        ),
        _ => return None,
    };
    Some(Signature {
        id: format!("{}-v2", path.replace('.', "-")),
        type_parameters: Vec::new(),
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet {
            effects,
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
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
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn constructor_frontend(owner: &str, variant: &str) -> FrontendSemantics {
    let path = format!("{owner}::{variant}");
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let route = ROUTES.iter().find(|(candidate, _, _)| candidate == &path);
    let direct = DIRECT_ROUTES
        .iter()
        .any(|(candidate, _)| candidate == &path);
    let execution_route = match route {
        Some((_, id, symbol)) => ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(*id),
            abi_keys: symbol
                .is_some()
                .then(|| AbiKey::new(format!("abi:value:{path}")))
                .into_iter()
                .collect(),
        },
        None if direct => ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        None => ExecutionRouteV3::Unsupported {
            reason: "canonical pathへjoin済みのtyped loweringまたはexact ABI providerがない".into(),
            owner: "runtime/src/audit".into(),
            reopen_condition: "canonical signatureを満たすproviderとfamily fixtureを追加する"
                .into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: execution_route,
        availability: availability(route.is_some() || direct),
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                "runtime/src/diagnostics/diagnostic_api.rs".into(),
                "runtime/src/audit/mod.rs".into(),
            ],
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-audit-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if direct {
            "compiler/backend/llvm/src/generated/stdlib_v3/system.rs"
        } else {
            "compiler/backend/llvm/src/builtin_api_routes.rs"
        }
        .into(),
    }
}

fn availability(implemented: bool) -> AvailabilityContract {
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current typed loweringを確認".into()
        } else {
            "canonical exact routeを未確認".into()
        },
        owner: "SIC2-W9-system-audit-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、ABI、engine evidenceが変化する".into(),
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
            row(Engine::PublicMir, Availability::NotAudited, "SIC2-W9"),
            row(
                Engine::DirectRuntime,
                if implemented {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime",
            ),
            row(Engine::FixedPipeline, Availability::NotAudited, "SIC2-W9"),
            row(
                Engine::LlvmAot,
                if implemented {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "compiler/backend/llvm",
            ),
            row(Engine::Jit, Availability::NotAudited, "SIC2-W9"),
            row(Engine::Interpreter, Availability::NotAudited, "SIC2-W9"),
            row(Engine::Wasm, Availability::NotAudited, "SIC2-W9"),
        ],
        targets: vec![TargetAvailability {
            target: "native".into(),
            availability: ev(
                if implemented {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime",
            ),
        }],
        required_features: Vec::new(),
    }
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: match path {
                "std.system.audit.emit" => vec![
                    pointer("diagnostic", Ownership::Borrowed),
                    pointer("sink", Ownership::Borrowed),
                ],
                "std.system.diagnostics.emit" => {
                    vec![pointer("diagnostic", Ownership::Borrowed)]
                }
                "std.system.audit.apply_policy" => vec![
                    pointer("event", Ownership::Owned),
                    pointer("policy", Ownership::Borrowed),
                ],
                "std.system.audit.with_context" => vec![
                    pointer("event", Ownership::Owned),
                    pointer("context", Ownership::Borrowed),
                ],
                "std.system.audit.audit_with_policy" => vec![
                    pointer("event", Ownership::Borrowed),
                    pointer("sink", Ownership::Borrowed),
                    pointer("policy", Ownership::Borrowed),
                ],
                "std.system.audit.new_context" => vec![
                    string("domain"),
                    string("subject"),
                    pointer("sink", Ownership::Borrowed),
                ],
                "std.system.audit.with_metadata" => vec![
                    pointer("context", Ownership::Borrowed),
                    pointer("metadata", Ownership::Borrowed),
                ],
                "std.system.audit.write_file" => vec![
                    pointer("event", Ownership::Borrowed),
                    string("directory"),
                    pointer("policy", Ownership::Borrowed),
                ],
                _ => unreachable!("unknown system audit ABI: {path}"),
            },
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
            abi_variant: if path == "std.system.audit.emit" {
                "std-system-audit-v2"
            } else if path.starts_with("std.system.audit.") {
                "std-system-audit-context-policy-v1"
            } else {
                "std-system-audit-v1"
            }
            .into(),
            source_owner: match path {
                "std.system.audit.emit" => "runtime/src/audit/mod.rs",
                "std.system.audit.apply_policy" | "std.system.audit.with_context" => {
                    "runtime/src/audit_context_abi.rs"
                }
                "std.system.diagnostics.emit" => "runtime/src/diagnostics/diagnostic_api.rs",
                _ => "runtime/src/audit_dispatch_abi.rs",
            }
            .into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src".into(),
        native_owner: "runtime/src".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_audit_contract_classifies_eight_values_eight_types_and_24_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 40);
        assert_eq!(contract.frontend.len(), 40);
        assert_eq!(contract.execution.len(), 8);
        assert_eq!(contract.artifact_abis.len(), 8);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Constructor)
                .count(),
            24
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            2
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            6
        );
    }

    #[test]
    fn three_portable_audit_apis_preserve_canonical_signatures_and_effects() {
        let contract = catalog_contract();
        let signature = |path: &str| {
            contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .unwrap_or_else(|| panic!("missing signature: {path}"))
        };
        let emit = signature("std.system.audit.emit");
        assert_eq!(emit.parameters.len(), 2);
        assert_eq!(emit.effects.effects, vec!["audit"]);
        assert_eq!(
            emit.ownership.parameters,
            vec![Ownership::Borrowed, Ownership::Borrowed]
        );
        let apply = signature("std.system.audit.apply_policy");
        assert_eq!(apply.parameters.len(), 2);
        assert_eq!(apply.effects.effects, vec!["audit"]);
        let with_context = signature("std.system.audit.with_context");
        assert_eq!(with_context.parameters.len(), 2);
        assert!(with_context.effects.effects.is_empty());
    }
}
