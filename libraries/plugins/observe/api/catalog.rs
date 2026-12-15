//! `reml-official-observe` bridge / metric package contract.
//!
//! This surface is separate from the core standard library and enabled only when the package artifact resolves.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration, ConstructorTagPolicy,
    ExecutionContractV3, ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RecordField, RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry,
    SurfaceDeclaration, SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-observe";
pub const PACKAGE_NAMESPACE: &str = "official.observe";
pub const ABI_VARIANT: &str = "reml-official-observe-0.1-v1";

const SPEC_OWNER: &str = "libraries/plugins/observe/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_observe.rs";
const SCOPE: &str = "P50-observability-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.observe.bridge.detach",
    "official.observe.bridge.diagnostic_to_log",
    "official.observe.bridge.flush",
    "official.observe.bridge.install",
    "official.observe.bridge.log_to_trace",
    "official.observe.bridge.security_to_audit",
    "official.observe.metric.add",
    "official.observe.metric.counter",
    "official.observe.metric.histogram",
    "official.observe.metric.record",
    "official.observe.shutdown",
    "official.observe.trace.context",
    "official.observe.trace.event",
    "official.observe.trace.extract",
    "official.observe.trace.in_span",
    "official.observe.trace.inject",
    "official.observe.trace.span",
];
const BRIDGE_ERRORS: &[&str] = &[
    "InvalidOptions",
    "AlreadyInstalled",
    "AlreadyDetached",
    "DeadlineExpired",
    "LimitExceeded",
    "ProviderUnavailable",
    "ProviderFailure",
];
const METRIC_VALUES: &[(&str, PrimitiveType)] = &[
    ("Int", PrimitiveType::Int),
    ("Float", PrimitiveType::Float),
    ("Text", PrimitiveType::String),
    ("Bool", PrimitiveType::Bool),
];
const OBSERVE_ERRORS: &[&str] = &[
    "InvalidOptions",
    "LimitExceeded",
    "ProviderUnavailable",
    "DeadlineExpired",
    "AlreadyShutdown",
    "InvalidHandle",
    "Internal",
];
const TRACE_ERRORS: &[&str] = &[
    "InvalidCarrier",
    "InvalidContext",
    "LimitExceeded",
    "ProviderShutdown",
    "Internal",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        opaque_type("Bridge"),
        opaque_type("BridgeHandle"),
        sum_type("BridgeError", BRIDGE_ERRORS),
        record_type(
            "DiagnosticLogOptions",
            fields(vec![
                ("include_notes", primitive(PrimitiveType::Bool)),
                ("max_message_bytes", uint()),
            ]),
        ),
        record_type(
            "LogTraceOptions",
            fields(vec![("minimum_level", uint()), ("max_attributes", uint())]),
        ),
        record_type(
            "SecurityAuditOptions",
            fields(vec![
                ("redact_all_values", primitive(PrimitiveType::Bool)),
                ("max_attributes", uint()),
            ]),
        ),
        opaque_type("Counter"),
        sum_type(
            "MetricValue",
            &METRIC_VALUES
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>(),
        ),
        record_type(
            "MetricOptions",
            fields(vec![
                ("description", string()),
                ("unit", string()),
                ("max_attributes", uint()),
            ]),
        ),
        record_type(
            "HistogramOptions",
            fields(vec![
                ("description", string()),
                ("unit", string()),
                (
                    "bounds",
                    named("List", vec![primitive(PrimitiveType::Float)]),
                ),
                ("max_attributes", uint()),
            ]),
        ),
        opaque_type("Histogram"),
        sum_type("ObserveError", OBSERVE_ERRORS),
        record_type(
            "TraceContext",
            fields(vec![
                ("trace_id", string()),
                ("span_id", string()),
                ("sampled", primitive(PrimitiveType::Bool)),
            ]),
        ),
        opaque_type("Span"),
        record_type(
            "HeaderMap",
            fields(vec![("entries", named("Map", vec![string(), string()]))]),
        ),
        sum_type("TraceError", TRACE_ERRORS),
    ]);
    surfaces.extend(enum_constructors("BridgeError", BRIDGE_ERRORS));
    surfaces.extend(payload_constructors("MetricValue", METRIC_VALUES));
    surfaces.extend(enum_constructors("ObserveError", OBSERVE_ERRORS));
    surfaces.extend(enum_constructors("TraceError", TRACE_ERRORS));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if matches!(
                surface.category,
                StdlibCategory::Value | StdlibCategory::Constructor
            ) {
                FrontendBinding::Generated
            } else {
                FrontendBinding::None
            },
            registration_phase: match surface.category {
                StdlibCategory::Type => RegistrationPhase::StdlibType,
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
                _ => RegistrationPhase::DependentValue,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver.rs::apply_official_observe_package_contract"
                    .into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().map(|path| artifact_abi(path)).collect(),
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "official.observe.bridge.detach" => Some("reml_official_observe_bridge_detach_v1"),
        "official.observe.bridge.diagnostic_to_log" => {
            Some("reml_official_observe_bridge_diagnostic_to_log_v1")
        }
        "official.observe.bridge.flush" => Some("reml_official_observe_bridge_flush_v1"),
        "official.observe.bridge.install" => Some("reml_official_observe_bridge_install_v1"),
        "official.observe.bridge.log_to_trace" => {
            Some("reml_official_observe_bridge_log_to_trace_v1")
        }
        "official.observe.bridge.security_to_audit" => {
            Some("reml_official_observe_bridge_security_to_audit_v1")
        }
        "official.observe.metric.add" => Some("reml_official_observe_metric_add_v1"),
        "official.observe.metric.counter" => Some("reml_official_observe_metric_counter_v1"),
        "official.observe.metric.histogram" => Some("reml_official_observe_metric_histogram_v1"),
        "official.observe.metric.record" => Some("reml_official_observe_metric_record_v1"),
        "official.observe.shutdown" => Some("reml_official_observe_shutdown_v1"),
        "official.observe.trace.context" => Some("reml_official_observe_trace_context_v1"),
        "official.observe.trace.event" => Some("reml_official_observe_trace_event_v1"),
        "official.observe.trace.extract" => Some("reml_official_observe_trace_extract_v1"),
        "official.observe.trace.in_span" => Some("reml_official_observe_trace_in_span_v1"),
        "official.observe.trace.inject" => Some("reml_official_observe_trace_inject_v1"),
        "official.observe.trace.span" => Some("reml_official_observe_trace_span_v1"),
        _ => None,
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn primitive(value: PrimitiveType) -> TypeExpr {
    TypeExpr::primitive(value)
}
fn string() -> TypeExpr {
    named("Str", Vec::new())
}
fn uint() -> TypeExpr {
    named("UInt", Vec::new())
}
fn unit() -> TypeExpr {
    primitive(PrimitiveType::Unit)
}
fn result(ok: TypeExpr) -> TypeExpr {
    result_with(ok, "BridgeError")
}
fn result_with(ok: TypeExpr, error: &str) -> TypeExpr {
    named("Result", vec![ok, named(error, Vec::new())])
}
fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn surface(
    path: &str,
    category: StdlibCategory,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Experimental,
        namespace: PACKAGE_NAMESPACE.into(),
        catalog_family: "official-observe".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC_OWNER.into(),
    }
}
fn value_surface(path: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Value,
        SurfaceDeclaration::ValueIdentity,
    )
}
fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    surface(
        name,
        StdlibCategory::Type,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
    )
}
fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("packages/{PACKAGE_ID}:{name}"),
        },
    )
}
fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}
fn sum_type(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{name}::{variant}"),
                    )
                })
                .collect(),
        },
    )
}
fn fields(entries: Vec<(&str, TypeExpr)>) -> Vec<RecordField> {
    entries
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect()
}
fn constructor(
    owner: &str,
    variant: &str,
    tag: usize,
    parameters: Vec<TypeExpr>,
) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    let mut entry = surface(
        &path,
        StdlibCategory::Constructor,
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag as u32),
        }),
    );
    entry.namespace = format!("{PACKAGE_NAMESPACE}.{owner}");
    entry
}
fn enum_constructors(owner: &str, variants: &[&str]) -> Vec<SurfaceCatalogEntry> {
    variants
        .iter()
        .enumerate()
        .map(|(tag, variant)| constructor(owner, variant, tag, Vec::new()))
        .collect()
}
fn payload_constructors(
    owner: &str,
    variants: &[(&str, PrimitiveType)],
) -> Vec<SurfaceCatalogEntry> {
    variants
        .iter()
        .enumerate()
        .map(|(tag, (variant, ty))| constructor(owner, variant, tag, vec![primitive(*ty)]))
        .collect()
}

fn signature(path: &str) -> Signature {
    let (type_parameters, parameters, output, effects, ownership, result_ownership) = match path {
        "official.observe.bridge.detach" => (
            Vec::new(),
            vec![parameter("handle", named("BridgeHandle", Vec::new()))],
            result(unit()),
            vec!["observe"],
            vec![Ownership::Owned],
            Ownership::Owned,
        ),
        "official.observe.bridge.diagnostic_to_log" => (
            Vec::new(),
            vec![parameter(
                "options",
                named("DiagnosticLogOptions", Vec::new()),
            )],
            named("Bridge", Vec::new()),
            Vec::new(),
            vec![Ownership::Borrowed],
            Ownership::OpaqueHandle,
        ),
        "official.observe.bridge.flush" => (
            Vec::new(),
            vec![
                parameter("handle", named("BridgeHandle", Vec::new())),
                parameter("deadline", named("Deadline", Vec::new())),
            ],
            result(unit()),
            vec!["observe", "io.async"],
            vec![Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
        ),
        "official.observe.bridge.install" => (
            Vec::new(),
            vec![parameter("bridge", named("Bridge", Vec::new()))],
            result(named("BridgeHandle", Vec::new())),
            vec!["observe"],
            vec![Ownership::Owned],
            Ownership::Owned,
        ),
        "official.observe.bridge.log_to_trace" => (
            Vec::new(),
            vec![parameter("options", named("LogTraceOptions", Vec::new()))],
            named("Bridge", Vec::new()),
            Vec::new(),
            vec![Ownership::Borrowed],
            Ownership::OpaqueHandle,
        ),
        "official.observe.bridge.security_to_audit" => (
            Vec::new(),
            vec![parameter(
                "options",
                named("SecurityAuditOptions", Vec::new()),
            )],
            named("Bridge", Vec::new()),
            Vec::new(),
            vec![Ownership::Borrowed],
            Ownership::OpaqueHandle,
        ),
        "official.observe.metric.add" => (
            Vec::new(),
            vec![
                parameter("counter", named("Counter", Vec::new())),
                parameter("value", uint()),
                parameter(
                    "attributes",
                    named("Map", vec![string(), named("MetricValue", Vec::new())]),
                ),
            ],
            result(unit()),
            vec!["observe"],
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.metric.counter" => (
            Vec::new(),
            vec![
                parameter("name", string()),
                parameter("options", named("MetricOptions", Vec::new())),
            ],
            result(named("Counter", Vec::new())),
            vec!["observe"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.metric.histogram" => (
            Vec::new(),
            vec![
                parameter("name", string()),
                parameter("options", named("HistogramOptions", Vec::new())),
            ],
            result_with(named("Histogram", Vec::new()), "ObserveError"),
            vec!["observe"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.metric.record" => (
            Vec::new(),
            vec![
                parameter("histogram", named("Histogram", Vec::new())),
                parameter("value", primitive(PrimitiveType::Float)),
                parameter(
                    "attributes",
                    named("Map", vec![string(), named("MetricValue", Vec::new())]),
                ),
            ],
            result_with(unit(), "ObserveError"),
            vec!["observe"],
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.shutdown" => (
            Vec::new(),
            vec![parameter("deadline", named("Deadline", Vec::new()))],
            result_with(unit(), "ObserveError"),
            vec!["observe", "io.async"],
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.trace.context" => (
            Vec::new(),
            Vec::new(),
            result_with(named("TraceContext", Vec::new()), "TraceError"),
            vec!["observe"],
            Vec::new(),
            Ownership::Owned,
        ),
        "official.observe.trace.event" => (
            Vec::new(),
            vec![
                parameter("span", named("Span", Vec::new())),
                parameter("name", string()),
                parameter(
                    "attributes",
                    named("Map", vec![string(), named("MetricValue", Vec::new())]),
                ),
            ],
            result_with(unit(), "TraceError"),
            vec!["observe"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            Ownership::Owned,
        ),
        "official.observe.trace.extract" => (
            Vec::new(),
            vec![parameter("carrier", named("HeaderMap", Vec::new()))],
            result_with(named("TraceContext", Vec::new()), "TraceError"),
            Vec::new(),
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.trace.in_span" => (
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                },
                TypeParameter {
                    name: "E".into(),
                    constraints: Vec::new(),
                },
            ],
            vec![
                parameter("span", named("Span", Vec::new())),
                parameter(
                    "run",
                    TypeExpr::Function {
                        parameters: Vec::new(),
                        result: Box::new(named(
                            "Result",
                            vec![TypeExpr::variable("T"), TypeExpr::variable("E")],
                        )),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            named(
                "Result",
                vec![TypeExpr::variable("T"), TypeExpr::variable("E")],
            ),
            vec!["observe"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.observe.trace.inject" => (
            Vec::new(),
            vec![
                parameter("context", named("TraceContext", Vec::new())),
                parameter("carrier", named("HeaderMap", Vec::new())),
            ],
            result_with(unit(), "TraceError"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::BorrowedMut],
            Ownership::Owned,
        ),
        "official.observe.trace.span" => (
            Vec::new(),
            vec![
                parameter("name", string()),
                parameter(
                    "attributes",
                    named("Map", vec![string(), named("MetricValue", Vec::new())]),
                ),
            ],
            result_with(named("Span", Vec::new()), "TraceError"),
            vec!["observe"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        _ => unreachable!("fixed official.observe path"),
    };
    Signature {
        id: path.into(),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: result_ownership,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-official-observe artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-OBSERVE".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "package ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このpackage sliceでは未監査".into(),
            owner: SCOPE.into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine/target fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative { abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")) },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, SPEC_OWNER), supported(Engine::DirectRuntime, RUNTIME_OWNER),
                supported(Engine::LlvmAot, "compiler/backend/llvm/src/builtin_api_routes.rs"),
                not_audited(Engine::Jit), not_audited(Engine::Interpreter),
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "official.observe.unsupported_target".into(),
                        owner: "PKG-OFFICIAL-OBSERVE".into(),
                        evidence: Vec::new(),
                        reopen_condition: "compatible Wasm/WASI package providerとexecution証拠を追加する".into(),
                    },
                },
            ],
            targets: vec![
                TargetAvailability { target: "aarch64-apple-darwin".into(), availability: AvailabilityEvidence {
                    status: Availability::Supported, reason: "in-process conformance provider staticlib fixture".into(),
                    owner: "PKG-OFFICIAL-OBSERVE".into(), evidence: vec![RUNTIME_OWNER.into()],
                    reopen_condition: "native providerまたはABIが変化する".into(),
                }},
                TargetAvailability { target: "wasm32-*".into(), availability: AvailabilityEvidence {
                    status: Availability::Unsupported, reason: "official.observe.unsupported_target".into(),
                    owner: "PKG-OFFICIAL-OBSERVE".into(), evidence: Vec::new(),
                    reopen_condition: "compatible package providerを追加する".into(),
                }},
                TargetAvailability { target: "other".into(), availability: AvailabilityEvidence {
                    status: Availability::NotAudited, reason: "macOS arm64証拠を他targetへ外挿しない".into(),
                    owner: SCOPE.into(), evidence: Vec::new(), reopen_condition: "target固有fixtureを追加する".into(),
                }},
            ],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy { fixtures: vec![RUNTIME_OWNER.into()], required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot], owner: SCOPE.into() },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol".into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let parameters = signature(path)
        .parameters
        .iter()
        .enumerate()
        .map(|(index, _)| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            ownership: signature(path).ownership.parameters[index],
        })
        .collect();
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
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
            result_ownership: signature(path).ownership.result,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.observe path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: RUNTIME_OWNER.into(),
            implementation_hook: Some(format!("{PACKAGE_ID}@0.1.0")),
        }],
        runtime_owner: RUNTIME_OWNER.into(),
        native_owner: format!("package-artifact:{PACKAGE_ID}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observe_package_defines_17_values_16_types_and_23_constructors_outside_core() {
        let contract = catalog_contract();
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 17);
        assert_eq!(count(StdlibCategory::Type), 16);
        assert_eq!(count(StdlibCategory::Constructor), 23);
        assert_eq!(contract.execution.len(), 17);
        assert_eq!(contract.artifact_abis.len(), 17);
    }

    #[test]
    fn checked_in_package_artifact_preserves_identity() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-observe.json"
        ))
        .expect("official observe artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        assert_eq!(value["values"].as_array().map(Vec::len), Some(17));
        assert_eq!(value["types"].as_array().map(Vec::len), Some(16));
    }

    #[test]
    fn lifecycle_and_metric_operations_have_stable_ownership() {
        assert_eq!(
            signature("official.observe.bridge.detach")
                .ownership
                .parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("official.observe.bridge.flush")
                .ownership
                .parameters[0],
            Ownership::Borrowed
        );
        assert_eq!(
            signature("official.observe.metric.add")
                .ownership
                .parameters,
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed]
        );
        assert_eq!(
            signature("official.observe.trace.inject")
                .ownership
                .parameters,
            vec![Ownership::Borrowed, Ownership::BorrowedMut]
        );
        assert_eq!(
            signature("official.observe.trace.in_span")
                .type_parameters
                .len(),
            2
        );
    }
}
