//! `std.observability.log` portable structured logging contract.

use super::*;
use crate::stdlib::*;

const SPEC: &str = "libraries/std/observability/reference.md";
const OWNER: &str = "P50-observability-portable-std-multi-layer-gap-001";
const RUNTIME: &str = "runtime/src/observability/logging.rs";
const VALUES: &[&str] = &[
    "std.observability.log.debug",
    "std.observability.log.emit",
    "std.observability.log.error",
    "std.observability.log.event",
    "std.observability.log.field",
    "std.observability.log.flush",
    "std.observability.log.info",
    "std.observability.log.warn",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = declarations();
    surfaces.extend(VALUES.iter().map(|path| value_surface(path)));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value {
                FrontendBinding::Custom {
                    id: CustomSchemeId(format!("{}.portable-log-v1", surface.canonical_path)),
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
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_observability".into(),
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().map(|path| abi(path)).collect(),
    }
}

fn declarations() -> Vec<SurfaceCatalogEntry> {
    let levels = ["Debug", "Info", "Warn", "Error"];
    let pressure_reasons = ["QueueCount", "QueueBytes", "Producers"];
    let errors = [
        ("InvalidEvent", "Str"),
        ("InvalidField", "Str"),
        ("LimitExceeded", "Str"),
        ("SerializationFailed", "Str"),
        ("Backpressure", "LogBackpressure"),
        ("SinkFailed", "Str"),
        ("DeadlineExpired", "UInt"),
        ("Internal", "Str"),
    ];
    let mut out = Vec::new();
    out.push(type_surface(
        "LogLevel",
        Vec::new(),
        TypeDeclarationKind::Sum {
            constructors: levels
                .iter()
                .map(|name| key(StdlibCategory::Constructor, &format!("LogLevel::{name}")))
                .collect(),
        },
    ));
    out.push(type_surface(
        "LogError",
        Vec::new(),
        TypeDeclarationKind::Sum {
            constructors: errors
                .iter()
                .map(|(name, _)| key(StdlibCategory::Constructor, &format!("LogError::{name}")))
                .collect(),
        },
    ));
    out.push(type_surface(
        "LogBackpressureReason",
        Vec::new(),
        TypeDeclarationKind::Sum {
            constructors: pressure_reasons
                .iter()
                .map(|name| {
                    key(
                        StdlibCategory::Constructor,
                        &format!("LogBackpressureReason::{name}"),
                    )
                })
                .collect(),
        },
    ));
    out.push(type_surface(
        "LogBackpressure",
        Vec::new(),
        TypeDeclarationKind::Record {
            fields: vec![
                field("limit", named("UInt"), 0),
                field("reason", named("LogBackpressureReason"), 1),
                field("used", named("UInt"), 2),
            ],
        },
    ));
    out.push(type_surface(
        "LogEvent",
        Vec::new(),
        TypeDeclarationKind::Record {
            fields: vec![
                field("level", named("LogLevel"), 0),
                field("message", named("Str"), 1),
                field("fields", app("Map", vec![named("Str"), named("Json")]), 2),
                field("diagnostic", app("Option", vec![named("Diagnostic")]), 3),
            ],
        },
    ));
    out.push(type_surface(
        "LogValue",
        vec![TypeParameter {
            name: "T".into(),
            constraints: Vec::new(),
        }],
        TypeDeclarationKind::Trait {
            associated_types: Vec::new(),
            methods: vec![Signature {
                id: "LogValue.to_log_value".into(),
                type_parameters: Vec::new(),
                parameters: vec![Parameter {
                    name: "self".into(),
                    ty: TypeExpr::variable("T"),
                }],
                result: result(named("Json"), "LogError"),
                effects: EffectSet::default(),
                ownership: OwnershipContract {
                    parameters: vec![Ownership::Borrowed],
                    result: Ownership::Owned,
                },
            }],
        },
    ));
    for (tag, name) in levels.iter().enumerate() {
        out.push(constructor("LogLevel", name, tag as u32, Vec::new()));
    }
    for (tag, (name, payload)) in errors.iter().enumerate() {
        out.push(constructor(
            "LogError",
            name,
            tag as u32,
            vec![named(payload)],
        ));
    }
    for (tag, name) in pressure_reasons.iter().enumerate() {
        out.push(constructor(
            "LogBackpressureReason",
            name,
            tag as u32,
            Vec::new(),
        ));
    }
    out
}

fn key(category: StdlibCategory, path: &str) -> SurfaceKey {
    SurfaceKey::from_category_path(category, path)
}
fn named(path: &str) -> TypeExpr {
    TypeExpr::named(path, Vec::new())
}
fn app(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn result(ok: TypeExpr, error: &str) -> TypeExpr {
    app("Result", vec![ok, named(error)])
}
fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}
fn base(
    category: StdlibCategory,
    path: &str,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: key(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: "std.observability.log".into(),
        catalog_family: "observability".into(),
        subfamily: Some("log".into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}
fn type_surface(
    path: &str,
    type_parameters: Vec<TypeParameter>,
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters,
            declaration,
        }),
    )
}
fn constructor(
    owner: &str,
    variant: &str,
    tag: u32,
    parameters: Vec<TypeExpr>,
) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    base(
        StdlibCategory::Constructor,
        &path,
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: key(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}
fn value_surface(path: &str) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Value,
        path,
        SurfaceDeclaration::ValueIdentity,
    )
}

fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}
fn signature(path: &str) -> Signature {
    let unit = TypeExpr::primitive(PrimitiveType::Unit);
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "std.observability.log.debug"
        | "std.observability.log.info"
        | "std.observability.log.warn" => (
            Vec::new(),
            vec![parameter("message", named("Str"))],
            result(unit, "LogError"),
            vec!["observe"],
            vec![Ownership::Borrowed],
        ),
        "std.observability.log.emit" => (
            Vec::new(),
            vec![parameter("event", named("LogEvent"))],
            result(unit, "LogError"),
            vec!["observe"],
            vec![Ownership::Borrowed],
        ),
        "std.observability.log.event" => (
            Vec::new(),
            vec![
                parameter("level", named("LogLevel")),
                parameter("message", named("Str")),
            ],
            result(named("LogEvent"), "LogError"),
            Vec::new(),
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.observability.log.flush" => (
            Vec::new(),
            vec![parameter("deadline", named("Deadline"))],
            result(unit, "LogError"),
            vec!["observe", "io.async"],
            vec![Ownership::Borrowed],
        ),
        "std.observability.log.field" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["LogValue".into()],
            }],
            vec![
                parameter("event", named("LogEvent")),
                parameter("key", named("Str")),
                parameter("value", TypeExpr::variable("T")),
            ],
            result(named("LogEvent"), "LogError"),
            Vec::new(),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.observability.log.error" => (
            vec![TypeParameter {
                name: "E".into(),
                constraints: vec!["IntoDiagnostic".into()],
            }],
            vec![
                parameter("event", named("LogEvent")),
                parameter("error", TypeExpr::variable("E")),
            ],
            result(named("LogEvent"), "LogError"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed observability path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn evidence(engine: Engine, status: Availability, reason: &str) -> EngineAvailability {
    EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status,
            reason: reason.into(),
            owner: OWNER.into(),
            evidence: vec![SPEC.into(), RUNTIME.into()],
            reopen_condition: "target固有fixtureまたはprovider契約が変化する".into(),
        },
    }
}
fn execution(path: &str) -> ExecutionContractV3 {
    let guest_builder = matches!(
        path,
        "std.observability.log.event"
            | "std.observability.log.field"
            | "std.observability.log.error"
    );
    ExecutionContractV3 {
        surface_key: key(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                evidence(
                    Engine::Frontend,
                    Availability::Supported,
                    "typed contract projection",
                ),
                evidence(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "deterministic in-memory provider",
                ),
                evidence(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "versioned direct-native ABI",
                ),
                evidence(
                    Engine::Wasm,
                    if guest_builder {
                        Availability::Supported
                    } else {
                        Availability::Unsupported
                    },
                    if guest_builder {
                        "guest value construction on Core Wasm and WASI Preview 2"
                    } else {
                        "typed failure when no observe host is available"
                    },
                ),
                evidence(Engine::Jit, Availability::NotAudited, "not audited"),
                evidence(Engine::Interpreter, Availability::NotAudited, "not audited"),
            ],
            targets: vec![TargetAvailability {
                target: "aarch64-apple-darwin".into(),
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "C2 native conformance target".into(),
                    owner: OWNER.into(),
                    evidence: vec![RUNTIME.into()],
                    reopen_condition: "ABI/provider変更時".into(),
                },
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: OWNER.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}
fn abi_version(path: &str) -> u8 {
    match path {
        "std.observability.log.debug"
        | "std.observability.log.emit"
        | "std.observability.log.info"
        | "std.observability.log.warn" => 2,
        _ => 1,
    }
}

fn symbol(path: &str) -> String {
    format!("reml_{}_v{}", path.replace('.', "_"), abi_version(path))
}
fn abi(path: &str) -> ArtifactAbiContractV3 {
    let sig = signature(path);
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: key(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: sig
                .parameters
                .iter()
                .zip(&sig.ownership.parameters)
                .map(|(parameter, ownership)| {
                    let string = matches!(
                        &parameter.ty,
                        TypeExpr::Named { path, arguments }
                            if path == "Str" && arguments.is_empty()
                    );
                    AbiParameter {
                        name: parameter.name.clone(),
                        ty: if string {
                            AbiType::Struct {
                                layout_id: "reml_string_t".into(),
                            }
                        } else {
                            AbiType::Pointer {
                                mutable: true,
                                pointee: "reml_value".into(),
                            }
                        },
                        ownership: if string { Ownership::Copy } else { *ownership },
                    }
                })
                .collect(),
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: Vec::new(),
            symbol: symbol(path),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: format!("std-observability-log-v{}", abi_version(path)),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: RUNTIME.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_logging_contract_has_typed_pressure_and_eight_routes() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 29);
        assert_eq!(contract.execution.len(), 8);
        assert_eq!(contract.artifact_abis.len(), 8);
    }
}
