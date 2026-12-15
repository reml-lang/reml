//! `reml-official-time` package contract.
//!
//! This surface is separate from the checked core standard library.
//! The frontend and backend enable it only when the package artifact resolves.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationPhase,
    StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TypeDeclaration,
    TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-time";
pub const PACKAGE_NAMESPACE: &str = "official.time";
pub const ABI_VARIANT: &str = "reml-official-time-0.1-v1";

const SPEC_OWNER: &str = "libraries/plugins/time/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_time.rs";
const SCOPE: &str = "P50-time-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.time.civil.database_version",
    "official.time.civil.format_iso8601",
    "official.time.civil.format_localized",
    "official.time.civil.in_zone",
    "official.time.civil.load_zone",
    "official.time.civil.local_datetime",
    "official.time.civil.locale_data_version",
    "official.time.civil.parse_rfc3339",
    "official.time.civil.resolve_local",
    "official.time.civil.to_timestamp",
];
const DATABASES: &[&str] = &["Embedded", "System"];
const PRECISIONS: &[&str] = &[
    "Auto",
    "Seconds",
    "Milliseconds",
    "Microseconds",
    "Nanoseconds",
];
const LOCAL_POLICIES: &[&str] = &["Reject", "Earlier", "Later"];
const LOCAL_FIELDS: &[&str] = &[
    "year",
    "month",
    "day",
    "hour",
    "minute",
    "second",
    "nanosecond",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        sum_type("TimeZoneDatabase", DATABASES),
        record_type("OffsetDateTime", offset_date_time_fields()),
        sum_type("TimePrecision", PRECISIONS),
        opaque_type("TimeZone"),
        record_type("TimeZoneError", time_zone_error_fields()),
        record_type("DateTimeParseError", parse_error_fields()),
        record_type("LocalDateTime", local_date_time_fields()),
        sum_type("LocalTimePolicy", LOCAL_POLICIES),
        record_type("LocalTimeError", local_time_error_fields()),
        record_type(
            "LocalizedDateTimeError",
            fields(vec![
                ("code", named("Str")),
                ("message", named("Str")),
                ("locale", named("Str")),
            ]),
        ),
        opaque_type("ZonedDateTime"),
    ]);
    surfaces.extend(enum_constructors("TimeZoneDatabase", DATABASES));
    surfaces.extend(enum_constructors("TimePrecision", PRECISIONS));
    surfaces.extend(enum_constructors("LocalTimePolicy", LOCAL_POLICIES));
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
                "compiler/analysis/src/typeck/driver.rs::apply_official_time_package_contract"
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
        "official.time.civil.database_version" => Some("reml_official_time_database_version_v1"),
        "official.time.civil.format_iso8601" => Some("reml_official_time_format_iso8601_v1"),
        "official.time.civil.format_localized" => Some("reml_official_time_format_localized_v1"),
        "official.time.civil.in_zone" => Some("reml_official_time_in_zone_v1"),
        "official.time.civil.load_zone" => Some("reml_official_time_load_zone_v1"),
        "official.time.civil.local_datetime" => Some("reml_official_time_local_datetime_v1"),
        "official.time.civil.locale_data_version" => {
            Some("reml_official_time_locale_data_version_v1")
        }
        "official.time.civil.parse_rfc3339" => Some("reml_official_time_parse_rfc3339_v1"),
        "official.time.civil.resolve_local" => Some("reml_official_time_resolve_local_v1"),
        "official.time.civil.to_timestamp" => Some("reml_official_time_to_timestamp_v1"),
        _ => None,
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: PACKAGE_NAMESPACE.into(),
        catalog_family: "official-time".into(),
        subfamily: Some("civil".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PACKAGE_NAMESPACE.into(),
        catalog_family: "official-time".into(),
        subfamily: Some("civil".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("packages/{PACKAGE_ID}:{name}"),
        },
    )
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

fn enum_constructors(owner: &str, variants: &[&str]) -> Vec<SurfaceCatalogEntry> {
    variants
        .iter()
        .enumerate()
        .map(|(tag, variant)| {
            let path = format!("{owner}::{variant}");
            SurfaceCatalogEntry {
                key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
                canonical_path: path,
                category: StdlibCategory::Constructor,
                stability: Stability::Experimental,
                namespace: format!("{PACKAGE_NAMESPACE}.{owner}"),
                catalog_family: "official-time".into(),
                subfamily: Some("civil".into()),
                aliases: Vec::new(),
                declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
                specification_owner: SPEC_OWNER.into(),
            }
        })
        .collect()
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

fn offset_date_time_fields() -> Vec<RecordField> {
    fields(vec![
        ("timestamp", TypeExpr::named("Timestamp", Vec::new())),
        ("offset_seconds", TypeExpr::primitive(PrimitiveType::Int)),
    ])
}

fn local_date_time_fields() -> Vec<RecordField> {
    fields(
        LOCAL_FIELDS
            .iter()
            .map(|&name| (name, TypeExpr::primitive(PrimitiveType::Int)))
            .collect(),
    )
}

fn time_zone_error_fields() -> Vec<RecordField> {
    fields(vec![
        ("code", named("Str")),
        ("message", named("Str")),
        ("zone", named("Str")),
    ])
}

fn parse_error_fields() -> Vec<RecordField> {
    fields(vec![
        ("code", named("Str")),
        ("message", named("Str")),
        ("byte_offset", TypeExpr::primitive(PrimitiveType::Int)),
    ])
}

fn local_time_error_fields() -> Vec<RecordField> {
    fields(vec![
        ("code", named("Str")),
        ("message", named("Str")),
        ("candidate_count", TypeExpr::primitive(PrimitiveType::Int)),
    ])
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

fn signature(path: &str) -> Signature {
    let result = |ok, err| TypeExpr::named("Result", vec![ok, err]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let (parameters, output, ownership, result_ownership) = match path {
        "official.time.civil.database_version" => (
            vec![parameter("database", named("TimeZoneDatabase"))],
            named("Str"),
            vec![Ownership::Copy],
            Ownership::Owned,
        ),
        "official.time.civil.format_iso8601" => (
            vec![
                parameter("value", named("OffsetDateTime")),
                parameter("precision", named("TimePrecision")),
            ],
            named("Str"),
            vec![Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
        ),
        "official.time.civil.format_localized" => (
            vec![
                parameter("value", named("ZonedDateTime")),
                parameter("locale", named("LocaleId")),
            ],
            result(named("Str"), named("LocalizedDateTimeError")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.time.civil.in_zone" => (
            vec![
                parameter("timestamp", named("Timestamp")),
                parameter("zone", named("TimeZone")),
            ],
            named("ZonedDateTime"),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.time.civil.load_zone" => (
            vec![
                parameter("name", named("Str")),
                parameter("database", named("TimeZoneDatabase")),
            ],
            result(named("TimeZone"), named("TimeZoneError")),
            vec![Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
        ),
        "official.time.civil.local_datetime" => (
            LOCAL_FIELDS
                .iter()
                .map(|&name| parameter(name, TypeExpr::primitive(PrimitiveType::Int)))
                .collect(),
            result(named("LocalDateTime"), named("LocalTimeError")),
            vec![Ownership::Copy; LOCAL_FIELDS.len()],
            Ownership::Owned,
        ),
        "official.time.civil.locale_data_version" => {
            (Vec::new(), named("Str"), Vec::new(), Ownership::Owned)
        }
        "official.time.civil.parse_rfc3339" => (
            vec![parameter("text", named("Str"))],
            result(named("OffsetDateTime"), named("DateTimeParseError")),
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.time.civil.resolve_local" => (
            vec![
                parameter("value", named("LocalDateTime")),
                parameter("zone", named("TimeZone")),
                parameter("policy", named("LocalTimePolicy")),
            ],
            result(named("ZonedDateTime"), named("LocalTimeError")),
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
        ),
        "official.time.civil.to_timestamp" => (
            vec![parameter("value", named("ZonedDateTime"))],
            named("Timestamp"),
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        _ => unreachable!("fixed official.time path"),
    };
    Signature {
        id: path.into(),
        type_parameters: Vec::new(),
        parameters,
        result: output,
        effects: EffectSet {
            effects: Vec::new(),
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
            reason: "resolved reml-official-time artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-TIME".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "package ABI majorまたはtimezone database identityが変化する".into(),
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
            engines: vec![supported(Engine::Frontend, SPEC_OWNER), supported(Engine::DirectRuntime, RUNTIME_OWNER), supported(Engine::LlvmAot, "compiler/backend/llvm/src/builtin_api_routes.rs"), not_audited(Engine::Jit), not_audited(Engine::Interpreter), EngineAvailability { engine: Engine::Wasm, availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.time.unsupported_target".into(), owner: "PKG-OFFICIAL-TIME".into(), evidence: Vec::new(), reopen_condition: "compatible Wasm package provider and timezone database fixture are added".into() } }],
            targets: vec![
                TargetAvailability { target: "macos-arm64".into(), availability: AvailabilityEvidence { status: Availability::Supported, reason: "versioned TZif provider staticlib fixture".into(), owner: "PKG-OFFICIAL-TIME".into(), evidence: vec![RUNTIME_OWNER.into()], reopen_condition: "native providerまたはdatabase identityが変化する".into() } },
                TargetAvailability { target: "wasm32-*".into(), availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.time.unsupported_target".into(), owner: "PKG-OFFICIAL-TIME".into(), evidence: Vec::new(), reopen_condition: "Wasm provider and deterministic timezone database are implemented".into() } },
                TargetAvailability { target: "other".into(), availability: AvailabilityEvidence { status: Availability::NotAudited, reason: "macOS arm64証拠を他targetへ外挿しない".into(), owner: SCOPE.into(), evidence: Vec::new(), reopen_condition: "target固有fixtureを追加する".into() } },
            ],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy { fixtures: vec![RUNTIME_OWNER.into()], required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot], owner: SCOPE.into() },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol".into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let parameters = match path {
        "official.time.civil.database_version" => vec![pointer("database", Ownership::Copy)],
        "official.time.civil.format_iso8601" => vec![
            pointer("value", Ownership::Borrowed),
            pointer("precision", Ownership::Copy),
        ],
        "official.time.civil.format_localized" => vec![
            pointer("value", Ownership::Borrowed),
            pointer("locale", Ownership::Borrowed),
        ],
        "official.time.civil.in_zone" => vec![
            pointer("timestamp", Ownership::Borrowed),
            pointer("zone", Ownership::Borrowed),
        ],
        "official.time.civil.load_zone" => {
            vec![string("name"), pointer("database", Ownership::Copy)]
        }
        "official.time.civil.local_datetime" => LOCAL_FIELDS
            .iter()
            .map(|name| AbiParameter {
                name: (*name).into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
                ownership: Ownership::Copy,
            })
            .collect(),
        "official.time.civil.locale_data_version" => Vec::new(),
        "official.time.civil.parse_rfc3339" => vec![string("text")],
        "official.time.civil.resolve_local" => vec![
            pointer("value", Ownership::Borrowed),
            pointer("zone", Ownership::Borrowed),
            pointer("policy", Ownership::Copy),
        ],
        "official.time.civil.to_timestamp" => vec![pointer("value", Ownership::Borrowed)],
        _ => unreachable!("fixed official.time path"),
    };
    let result = if matches!(
        path,
        "official.time.civil.database_version"
            | "official.time.civil.format_iso8601"
            | "official.time.civil.locale_data_version"
    ) {
        AbiType::Struct {
            layout_id: "reml_string_t".into(),
        }
    } else {
        AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        }
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result,
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.time path")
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
    fn official_time_defines_ten_values_and_eleven_types_outside_core() {
        let contract = catalog_contract();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Value)
                .count(),
            10
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Type)
                .count(),
            11
        );
        assert_eq!(contract.execution.len(), VALUES.len());
        assert_eq!(contract.artifact_abis.len(), VALUES.len());
        assert!(contract
            .execution
            .iter()
            .all(|entry| entry
                .availability
                .engines
                .iter()
                .any(|engine| engine.engine == Engine::Wasm
                    && engine.availability.status == Availability::Unsupported
                    && engine.availability.reason == "official.time.unsupported_target")));
    }

    #[test]
    fn signatures_use_str_and_explicit_policy_without_defaults() {
        let contract = catalog_contract();
        let load = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:official.time.civil.load_zone")
            .and_then(|entry| entry.signature.as_ref())
            .expect("load_zone signature");
        assert_eq!(load.parameters.len(), 2);
        assert_eq!(load.parameters[0].ty, named("Str"));
        let format = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:official.time.civil.format_iso8601")
            .and_then(|entry| entry.signature.as_ref())
            .expect("format signature");
        assert_eq!(format.parameters.len(), 2);
    }

    #[test]
    fn checked_in_package_artifact_preserves_identity() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-time.json"
        ))
        .expect("official time artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        assert_eq!(value["values"], serde_json::json!(VALUES));
        assert_eq!(value["types"].as_array().map(Vec::len), Some(11));
        assert_eq!(value["availability"]["unsupportedEngines"][0], "wasm");
        assert_eq!(value["availability"]["unsupportedTargets"][0], "wasm32-*");
    }
}
