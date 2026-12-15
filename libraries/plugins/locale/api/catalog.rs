//! `reml-official-locale` package contract.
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
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration, ConstructorTagPolicy,
    ExecutionContractV3, ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RecordField, RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry,
    SurfaceDeclaration, SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-locale";
pub const PACKAGE_VERSION: &str = "0.1.0";
pub const PACKAGE_NAMESPACE: &str = "official.locale";
pub const ABI_VARIANT: &str = "reml-official-locale-0.1-v1";

const SPEC_OWNER: &str = "libraries/plugins/locale/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_locale.rs";
const SCOPE: &str = "P50-localization-gui-media-gpu-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.locale.collator",
    "official.locale.compare",
    "official.locale.data_version",
    "official.locale.format_message",
    "official.locale.format_message_with_resolution",
    "official.locale.parse",
    "official.locale.plural_category",
    "official.locale.system",
];

const ERROR_KINDS: &[&str] = &[
    "InvalidLocale",
    "UnsupportedLocale",
    "InvalidOptions",
    "MissingMessage",
    "MissingArgument",
    "InvalidPattern",
    "InvalidDecimal",
    "LimitExceeded",
    "ProviderUnavailable",
    "CapabilityDenied",
    "SystemLocaleUnavailable",
];
const MESSAGE_VALUES: &[&str] = &["Text", "Integer", "Decimal", "Boolean"];
const PLURAL_KINDS: &[&str] = &["Cardinal", "Ordinal"];
const PLURAL_CATEGORIES: &[&str] = &["Zero", "One", "Two", "Few", "Many", "Other"];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        record_type("LocaleError", locale_error_fields()),
        sum_type("LocaleErrorKind", ERROR_KINDS),
        record_type("CollationOptions", collation_options_fields()),
        opaque_type("Collator"),
        record_type("MessageCatalog", message_catalog_fields()),
        record_type(
            "FormattedMessage",
            fields(vec![
                ("requested_locale", TypeExpr::named("Str", Vec::new())),
                ("resolved_locale", TypeExpr::named("Str", Vec::new())),
                ("text", TypeExpr::named("Str", Vec::new())),
            ]),
        ),
        sum_type("MessageValue", MESSAGE_VALUES),
        record_type("Decimal", decimal_fields()),
        sum_type("PluralKind", PLURAL_KINDS),
        sum_type("PluralCategory", PLURAL_CATEGORIES),
    ]);
    surfaces.extend(enum_constructors("LocaleErrorKind", ERROR_KINDS));
    surfaces.extend(message_value_constructors());
    surfaces.extend(enum_constructors("PluralKind", PLURAL_KINDS));
    surfaces.extend(enum_constructors("PluralCategory", PLURAL_CATEGORIES));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value
                || surface.category == StdlibCategory::Constructor
            {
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
                "compiler/analysis/src/typeck/driver.rs::apply_official_locale_package_contract"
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
        "official.locale.collator" => Some("reml_official_locale_collator_v1"),
        "official.locale.compare" => Some("reml_official_locale_compare_v1"),
        "official.locale.data_version" => Some("reml_official_locale_data_version_v1"),
        "official.locale.format_message" => Some("reml_official_locale_format_message_v1"),
        "official.locale.format_message_with_resolution" => {
            Some("reml_official_locale_format_message_with_resolution_v1")
        }
        "official.locale.parse" => Some("reml_official_locale_parse_v1"),
        "official.locale.plural_category" => Some("reml_official_locale_plural_category_v1"),
        "official.locale.system" => Some("reml_official_locale_system_v1"),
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
        catalog_family: "official-locale".into(),
        subfamily: None,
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
        catalog_family: "official-locale".into(),
        subfamily: None,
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
        .map(|(tag, variant)| constructor(owner, variant, tag as u32, Vec::new()))
        .collect()
}

fn message_value_constructors() -> Vec<SurfaceCatalogEntry> {
    [
        ("Text", TypeExpr::named("Str", Vec::new())),
        ("Integer", TypeExpr::primitive(PrimitiveType::Int)),
        ("Decimal", TypeExpr::named("Decimal", Vec::new())),
        ("Boolean", TypeExpr::primitive(PrimitiveType::Bool)),
    ]
    .into_iter()
    .enumerate()
    .map(|(tag, (variant, payload))| {
        constructor("MessageValue", variant, tag as u32, vec![payload])
    })
    .collect()
}

fn constructor(
    owner: &str,
    variant: &str,
    tag: u32,
    parameters: Vec<TypeExpr>,
) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Experimental,
        namespace: format!("{PACKAGE_NAMESPACE}.{owner}"),
        catalog_family: "official-locale".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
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

fn locale_error_fields() -> Vec<RecordField> {
    fields(vec![
        ("kind", TypeExpr::named("LocaleErrorKind", Vec::new())),
        ("code", TypeExpr::named("Str", Vec::new())),
        ("message", TypeExpr::named("Str", Vec::new())),
        (
            "context",
            TypeExpr::named(
                "Map",
                vec![
                    TypeExpr::named("Str", Vec::new()),
                    TypeExpr::named("Str", Vec::new()),
                ],
            ),
        ),
    ])
}

fn collation_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("sensitivity", TypeExpr::named("Str", Vec::new())),
        ("numeric", TypeExpr::primitive(PrimitiveType::Bool)),
        ("case_level", TypeExpr::primitive(PrimitiveType::Bool)),
        (
            "alternate_shifted",
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
        (
            "backward_second_level",
            TypeExpr::primitive(PrimitiveType::Bool),
        ),
    ])
}

fn message_catalog_fields() -> Vec<RecordField> {
    let text = || TypeExpr::named("Str", Vec::new());
    fields(vec![
        ("default_locale", TypeExpr::named("LocaleId", Vec::new())),
        (
            "messages",
            TypeExpr::named(
                "Map",
                vec![text(), TypeExpr::named("Map", vec![text(), text()])],
            ),
        ),
    ])
}

fn decimal_fields() -> Vec<RecordField> {
    fields(vec![
        ("coefficient", TypeExpr::primitive(PrimitiveType::Int)),
        ("scale", TypeExpr::primitive(PrimitiveType::Int)),
    ])
}

fn signature(path: &str) -> Signature {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let result = |ok, err| TypeExpr::named("Result", vec![ok, err]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let (parameters, output, ownership, result_ownership) = match path {
        "official.locale.collator" => (
            vec![
                parameter("locale", named("LocaleId")),
                parameter("options", named("CollationOptions")),
            ],
            result(named("Collator"), named("LocaleError")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.locale.compare" => (
            vec![
                parameter("collator", named("Collator")),
                parameter("left", named("Str")),
                parameter("right", named("Str")),
            ],
            named("Ordering"),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            Ownership::Copy,
        ),
        "official.locale.data_version" => (Vec::new(), named("Str"), Vec::new(), Ownership::Owned),
        "official.locale.format_message" | "official.locale.format_message_with_resolution" => (
            vec![
                parameter("catalog", named("MessageCatalog")),
                parameter("locale", named("LocaleId")),
                parameter("key", named("Str")),
                parameter(
                    "arguments",
                    TypeExpr::named("Map", vec![named("Str"), named("MessageValue")]),
                ),
            ],
            result(
                named(if path == "official.locale.format_message" {
                    "Str"
                } else {
                    "FormattedMessage"
                }),
                named("LocaleError"),
            ),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            Ownership::Owned,
        ),
        "official.locale.parse" => (
            vec![parameter("tag", named("Str"))],
            result(named("LocaleId"), named("LocaleError")),
            vec![Ownership::Borrowed],
            Ownership::Owned,
        ),
        "official.locale.plural_category" => (
            vec![
                parameter("locale", named("LocaleId")),
                parameter("value", named("Decimal")),
                parameter("kind", named("PluralKind")),
            ],
            result(named("PluralCategory"), named("LocaleError")),
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
        ),
        "official.locale.system" => (
            Vec::new(),
            result(named("LocaleId"), named("LocaleError")),
            Vec::new(),
            Ownership::Owned,
        ),
        _ => unreachable!("fixed official.locale path"),
    };
    Signature {
        id: path.into(),
        type_parameters: Vec::new(),
        parameters,
        result: output,
        effects: EffectSet {
            effects: if path == "official.locale.system" {
                vec!["runtime".into()]
            } else {
                Vec::new()
            },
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
            reason: "resolved reml-official-locale artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-LOCALE".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "package ABI majorまたはcompiled data identityが変化する".into(),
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
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, SPEC_OWNER),
                supported(Engine::DirectRuntime, RUNTIME_OWNER),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "ICU4X compiled-data package staticlib fixture".into(),
                        owner: "PKG-OFFICIAL-LOCALE".into(),
                        evidence: vec![RUNTIME_OWNER.into()],
                        reopen_condition: "native providerまたはdata identityが変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "other".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::NotAudited,
                        reason: "macOS arm64証拠を他targetへ外挿しない".into(),
                        owner: SCOPE.into(),
                        evidence: Vec::new(),
                        reopen_condition: "target固有fixtureを追加する".into(),
                    },
                },
            ],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME_OWNER.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: SCOPE.into(),
        },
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
        "official.locale.collator" => vec![
            pointer("locale", Ownership::Borrowed),
            pointer("options", Ownership::Borrowed),
        ],
        "official.locale.compare" => vec![
            pointer("collator", Ownership::Borrowed),
            string("left"),
            string("right"),
        ],
        "official.locale.data_version" | "official.locale.system" => Vec::new(),
        "official.locale.format_message" | "official.locale.format_message_with_resolution" => {
            vec![
                pointer("catalog", Ownership::Borrowed),
                pointer("locale", Ownership::Borrowed),
                string("key"),
                pointer("arguments", Ownership::Borrowed),
            ]
        }
        "official.locale.parse" => vec![string("tag")],
        "official.locale.plural_category" => vec![
            pointer("locale", Ownership::Borrowed),
            pointer("value", Ownership::Borrowed),
            pointer("kind", Ownership::Copy),
        ],
        _ => unreachable!("fixed official.locale path"),
    };
    let result = match path {
        "official.locale.data_version" => AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        _ => AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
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
            failure: if path == "official.locale.format_message_with_resolution" {
                FailureEnvelope::CheckedResult {
                    layout_id: "Result<FormattedMessage,LocaleError>".into(),
                }
            } else {
                FailureEnvelope::None
            },
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.locale path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: RUNTIME_OWNER.into(),
            implementation_hook: Some(format!("{PACKAGE_ID}@{PACKAGE_VERSION}")),
        }],
        runtime_owner: RUNTIME_OWNER.into(),
        native_owner: format!("package-artifact:{PACKAGE_ID}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_package_defines_eight_values_and_ten_types_outside_core() {
        let contract = catalog_contract();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Value)
                .count(),
            8
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Type)
                .count(),
            10
        );
        assert_eq!(contract.execution.len(), 8);
        assert_eq!(contract.artifact_abis.len(), 8);
    }

    #[test]
    fn only_system_locale_requires_a_runtime_effect() {
        let contract = catalog_contract();
        for frontend in contract
            .frontend
            .iter()
            .filter(|entry| entry.signature.is_some())
        {
            let effects = &frontend
                .signature
                .as_ref()
                .expect("signature")
                .effects
                .effects;
            if frontend.surface_key.as_str() == "value:official.locale.system" {
                assert_eq!(effects, &["runtime"]);
            } else {
                assert!(effects.is_empty(), "{}", frontend.surface_key.as_str());
            }
        }
    }

    #[test]
    fn checked_in_package_artifact_preserves_identity() {
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-locale.json"
        ))
        .expect("official locale artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
        assert_eq!(value["values"].as_array().map(Vec::len), Some(8));
    }
}
