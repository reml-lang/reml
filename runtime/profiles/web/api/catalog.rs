//! `reml-profile-web` runtime-profile interface contract.
//!
//! `profile.web` is activated only by the independently resolved web profile
//! artifact. It is intentionally not part of the core authored contract or the
//! host profile artifact.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationPhase,
    StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TraitAssociatedType,
    TypeDeclaration, TypeDeclarationKind,
};

pub const PROFILE_ID: &str = "reml-profile-web";
pub const PROFILE_NAMESPACE: &str = "profile.web";
pub const ABI_VARIANT: &str = "reml-profile-web-0.1-v1";
pub const WEB_FETCH_CAPABILITY: &str = "web";
pub const WEB_FETCH_SYMBOL: &str = "reml_profile_web_fetch_v2";

const SPEC_OWNER: &str = "runtime/profiles/web/reference.md";
pub(super) const VALUE_PATHS: &[&str] = &[
    "profile.web.abort",
    "profile.web.body_stream",
    "profile.web.clone",
    "profile.web.fetch",
    "profile.web.load",
    "profile.web.parse_url",
    "profile.web.storage",
    "profile.web.store",
];
const WEB_ERROR_KIND_VARIANTS: &[&str] = &[
    "Aborted",
    "LimitExceeded",
    "InvalidValue",
    "BodyConsumed",
    "ProviderFailure",
    "CapabilityDenied",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = ["AbortController", "WebResponse", "WebStorage"]
        .into_iter()
        .map(opaque_type_surface)
        .chain([
            trait_type_surface("StructuredClone"),
            record_type_surface(
                "CloneLimits",
                vec![
                    field("max_depth", named("Int"), 1),
                    field("max_bytes", named("Int"), 0),
                    field("max_items", named("Int"), 2),
                ],
            ),
            sum_type_surface("WebErrorKind", WEB_ERROR_KIND_VARIANTS),
            record_type_surface(
                "WebError",
                vec![
                    field("kind", named("WebErrorKind"), 0),
                    field("message", named("Str"), 1),
                ],
            ),
            record_type_surface(
                "WebRequest",
                vec![
                    field("body", TypeExpr::primitive(PrimitiveType::Bytes), 0),
                    field(
                        "headers",
                        TypeExpr::named("Map", vec![named("Str"), named("Str")]),
                        1,
                    ),
                    field("method", named("Str"), 2),
                    field("url", named("Url"), 3),
                ],
            ),
            record_type_surface(
                "FetchOptions",
                vec![
                    field("body_limit", named("Int"), 0),
                    field("cancellation", named("Cancellation"), 1),
                    field("deadline", named("Deadline"), 2),
                ],
            ),
        ])
        .chain(
            WEB_ERROR_KIND_VARIANTS
                .iter()
                .enumerate()
                .map(|(tag, variant)| constructor_surface("WebErrorKind", variant, tag as u32)),
        )
        .chain(VALUE_PATHS.iter().map(|path| value_surface(path)))
        .collect::<Vec<_>>();
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .filter(|surface| surface.category != StdlibCategory::Value)
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: None,
            binding: FrontendBinding::None,
            registration_phase: if surface.category == StdlibCategory::Constructor {
                RegistrationPhase::Constructor
            } else {
                RegistrationPhase::StdlibType
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_profile_web_types"
                    .into(),
        })
        .chain(VALUE_PATHS.iter().map(|path| FrontendSemantics {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            signature: Some(signature(path)),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_profile_web_contract".into(),
        }))
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = VALUE_PATHS
        .iter()
        .map(|path| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUE_PATHS
        .iter()
        .map(|path| value_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "profile.web.abort" => Some("reml_profile_web_abort_v1"),
        "profile.web.body_stream" => Some("reml_profile_web_body_stream_v1"),
        "profile.web.clone" => Some("reml_profile_web_clone_v1"),
        "profile.web.fetch" => Some(WEB_FETCH_SYMBOL),
        "profile.web.load" => Some("reml_profile_web_load_v1"),
        "profile.web.parse_url" => Some("reml_profile_web_parse_url_v1"),
        "profile.web.storage" => Some("reml_profile_web_storage_v1"),
        "profile.web.store" => Some("reml_profile_web_store_v1"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let unit = TypeExpr::primitive(PrimitiveType::Unit);
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "profile.web.abort" => (
            Vec::new(),
            vec![
                parameter("controller", named("AbortController")),
                parameter("reason", named("Text")),
            ],
            unit,
            vec!["web"],
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "profile.web.body_stream" => (
            Vec::new(),
            vec![parameter("response", named("WebResponse"))],
            TypeExpr::named(
                "AsyncStream",
                vec![TypeExpr::primitive(PrimitiveType::Bytes)],
            ),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "profile.web.clone" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["StructuredClone".into()],
            }],
            vec![
                parameter("value", TypeExpr::variable("T")),
                parameter("limits", named("CloneLimits")),
            ],
            result(TypeExpr::variable("T"), named("WebError")),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "profile.web.fetch" => (
            Vec::new(),
            vec![
                parameter("request", named("WebRequest")),
                parameter("options", named("FetchOptions")),
            ],
            result(named("WebResponse"), named("WebError")),
            vec!["web", "async"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.web.load" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["StructuredClone".into()],
            }],
            vec![
                parameter("storage", named("WebStorage")),
                parameter("key", named("Text")),
            ],
            result(
                TypeExpr::named("Option", vec![TypeExpr::variable("T")]),
                named("WebError"),
            ),
            vec!["web"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.web.parse_url" => (
            Vec::new(),
            vec![
                parameter("text", named("Text")),
                parameter("base", TypeExpr::named("Option", vec![named("Url")])),
            ],
            result(named("Url"), named("UrlError")),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.web.storage" => (
            Vec::new(),
            vec![parameter("namespace", named("Text"))],
            result(named("WebStorage"), named("WebError")),
            vec!["web"],
            vec![Ownership::Borrowed],
        ),
        "profile.web.store" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["StructuredClone".into()],
            }],
            vec![
                parameter("storage", named("WebStorage")),
                parameter("key", named("Text")),
                parameter("value", TypeExpr::variable("T")),
            ],
            result(unit, named("WebError")),
            vec!["web"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        _ => unreachable!("fixed profile web path"),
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

fn value_execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-profile-web artifactのversioned ABIで提供".into(),
            owner: "PROFILE-WEB".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このruntime-profile sliceでは未監査".into(),
            owner: "P50-embedded-host-runtime-profile-multi-layer-gap-002".into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine/provider fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:profile:{PROFILE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, "compiler/analysis/src/typeck/driver.rs"),
                supported(Engine::DirectRuntime, "runtime/profiles/web/src/mod.rs"),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "profile provider staticlib ABI".into(),
                    owner: "PROFILE-WEB".into(),
                    evidence: vec!["runtime/profiles/web/src/mod.rs".into()],
                    reopen_condition: "native profile providerが変化する".into(),
                },
            }],
            required_features: vec![PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/profiles/web/src/mod.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: "P50-embedded-host-runtime-profile-multi-layer-gap-002".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn value_abi(path: &str) -> ArtifactAbiContractV3 {
    let web_handle = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_profile_web_value_v1".into(),
        },
        ownership,
    };
    let reml_value = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let parameters = match path {
        "profile.web.abort" => vec![
            web_handle("controller", Ownership::Owned),
            AbiParameter {
                name: "reason".into(),
                ty: AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                ownership: Ownership::Borrowed,
            },
        ],
        "profile.web.body_stream" => vec![web_handle("response", Ownership::Owned)],
        "profile.web.clone" => vec![
            reml_value("value", Ownership::Owned),
            reml_value("limits", Ownership::Borrowed),
        ],
        "profile.web.fetch" => vec![
            reml_value("request", Ownership::Borrowed),
            reml_value("options", Ownership::Borrowed),
            AbiParameter {
                name: "launch_id".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::U64,
                },
                ownership: Ownership::Copy,
            },
        ],
        "profile.web.load" => vec![
            reml_value("storage", Ownership::Borrowed),
            AbiParameter {
                name: "key".into(),
                ty: AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                ownership: Ownership::Borrowed,
            },
        ],
        "profile.web.parse_url" => vec![
            AbiParameter {
                name: "text".into(),
                ty: AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                ownership: Ownership::Borrowed,
            },
            reml_value("base", Ownership::Borrowed),
        ],
        "profile.web.storage" => vec![AbiParameter {
            name: "namespace".into(),
            ty: AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            ownership: Ownership::Borrowed,
        }],
        "profile.web.store" => vec![
            reml_value("storage", Ownership::Borrowed),
            AbiParameter {
                name: "key".into(),
                ty: AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                ownership: Ownership::Borrowed,
            },
            reml_value("value", Ownership::Borrowed),
        ],
        _ => unreachable!("fixed profile web path"),
    };
    let result = AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:profile:{PROFILE_ID}:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result,
            result_ownership: if path == "profile.web.abort" {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: vec![PROFILE_ID.into()],
            symbol: direct_symbol(path).expect("fixed profile web path").into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: ABI_VARIANT.into(),
            source_owner: "runtime/profiles/web/src/mod.rs".into(),
            implementation_hook: Some(format!("{PROFILE_ID}@0.1.0")),
        }],
        runtime_owner: "runtime/profiles/web/src/mod.rs".into(),
        native_owner: "runtime-profile-artifact:reml-profile-web".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-web".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn opaque_type_surface(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/reml-profile-web:{name}"),
        },
    )
}

fn trait_type_surface(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Trait {
            associated_types: Vec::<TraitAssociatedType>::new(),
            methods: Vec::new(),
        },
    )
}

fn sum_type_surface(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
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

fn record_type_surface(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-web".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Experimental,
        namespace: PROFILE_NAMESPACE.into(),
        catalog_family: "profile-web".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_web_catalog_is_independent_and_complete() {
        let profile = catalog_contract();
        super::super::validate_contract_v3(&profile).expect("profile web contract valid");
        assert_eq!(profile.surfaces.len(), 23);
        assert_eq!(profile.frontend.len(), 23);
        assert_eq!(profile.execution.len(), 8);
        assert_eq!(profile.artifact_abis.len(), 8);
        assert!(profile
            .surfaces
            .iter()
            .filter(|surface| surface.category == StdlibCategory::Value)
            .all(|surface| surface.canonical_path.starts_with("profile.web.")));
    }

    #[test]
    fn clone_constraint_and_consuming_ownership_are_explicit() {
        let profile = catalog_contract();
        let signature = |path: &str| {
            profile
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("profile signature")
        };
        assert_eq!(
            signature("profile.web.clone").type_parameters[0].constraints,
            vec!["StructuredClone"]
        );
        assert_eq!(
            signature("profile.web.body_stream").ownership.parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("profile.web.store").type_parameters[0].constraints,
            vec!["StructuredClone"]
        );
        assert_eq!(
            signature("profile.web.parse_url").result,
            TypeExpr::named("Result", vec![named("Url"), named("UrlError")])
        );
    }
}
