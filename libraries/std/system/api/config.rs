//! Configuration contracts.

use super::*;
use crate::stdlib::*;

pub const VALUES: &[&str] = &[
    "std.system.config.config_compatibility.default",
    "std.system.config.config_compatibility.stable",
    "std.system.config.apply_diff",
    "std.system.config.compare",
    "std.system.config.decode_patch",
    "std.system.config.encode_patch",
    "std.system.config.compatibility_profile",
    "std.system.config.compatibility_profile_for_stage",
    "std.system.config.load",
    "std.system.config.parse_yaml_stream",
    "std.system.config.patch_changes",
    "std.system.config.resolve_compat",
    "std.system.config.validate",
    "std.system.config.with_compat",
];

const TYPES: &[&str] = &[
    "CompatibilityLayer",
    "ConfigComparison",
    "ConfigCompatibility",
    "ConfigCompatibilityOverrides",
    "ConfigCompatibilitySources",
    "ConfigFormat",
    "ConfigPatch",
    "ConfigSource",
    "DuplicateKeyPolicy",
    "KeyPolicy",
    "NumberCompatibility",
    "ResolveCompatOptions",
    "ResolvedConfigCompatibility",
    "TrailingCommaMode",
];

const CONFIG_CONSTRUCTORS: &[(&str, &[&str])] = &[
    ("ConfigComparison", &["Unchanged", "Changed"]),
    ("ConfigFormat", &["Json", "Toml"]),
    ("ConfigSource", &["Cli", "Env", "Manifest", "Default"]),
    (
        "DuplicateKeyPolicy",
        &["Error", "LastWriteWins", "CollectAll"],
    ),
    ("KeyPolicy", &["Forbid", "AllowAlpha", "AllowAlphaNumeric"]),
    (
        "NumberCompatibility",
        &["Strict", "AllowLeadingPlus", "AllowHexFloat"],
    ),
    (
        "TrailingCommaMode",
        &["Forbid", "Arrays", "Objects", "ArraysAndObjects"],
    ),
];

const CONFIG_DIRECT_ROUTES: &[(&str, &str)] = &[
    (
        "std.system.config.encode_patch",
        "reml_std_system_config_encode_patch",
    ),
    (
        "std.system.config.patch_changes",
        "reml_std_system_config_patch_changes",
    ),
    (
        "std.system.config.compatibility_profile",
        "reml_std_system_config_compatibility_profile",
    ),
    (
        "std.system.config.compatibility_profile_for_stage",
        "reml_std_system_config_compatibility_profile_for_stage",
    ),
    (
        "std.system.config.config_compatibility.default",
        "reml_std_system_config_config_compatibility_default",
    ),
    (
        "std.system.config.config_compatibility.stable",
        "reml_std_system_config_config_compatibility_stable",
    ),
    (
        "std.system.config.resolve_compat",
        "reml_std_system_config_resolve_compat",
    ),
    (
        "std.system.config.with_compat",
        "reml_std_system_config_with_compat",
    ),
];

const CONFIG_GENERIC_ROUTES: &[(&str, &str, &str)] = &[
    (
        "std.system.config.load",
        "std-system-config-load.witness-lowering-v1",
        "reml_std_system_config_load",
    ),
    (
        "std.system.config.parse_yaml_stream",
        "std-system-config-parse-yaml-stream.type-lowering-v1",
        "reml_std_system_config_parse_yaml_stream",
    ),
    (
        "std.system.config.validate",
        "std-system-config-validate.witness-lowering-v1",
        "reml_std_system_config_validate",
    ),
    (
        "std.system.config.compare",
        "std-system-config-compare.witness-lowering-v1",
        "reml_std_system_config_compare",
    ),
    (
        "std.system.config.apply_diff",
        "std-system-config-apply-diff.witness-lowering-v1",
        "reml_std_system_config_apply_diff",
    ),
    (
        "std.system.config.decode_patch",
        "std-system-config-decode-patch.witness-lowering-v1",
        "reml_std_system_config_decode_patch",
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| type_surface(path)));
    surfaces.extend(CONFIG_CONSTRUCTORS.iter().flat_map(|(owner, variants)| {
        variants
            .iter()
            .enumerate()
            .map(move |(tag, variant)| constructor_surface(owner, variant, tag as u32))
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES
        .iter()
        .map(|path| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|path| type_frontend(path)));
    frontend.extend(CONFIG_CONSTRUCTORS.iter().flat_map(|(owner, variants)| {
        variants
            .iter()
            .map(move |variant| constructor_frontend(owner, variant))
    }));
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: CONFIG_DIRECT_ROUTES
            .iter()
            .map(|(path, symbol)| config_direct_abi(path, symbol))
            .chain(
                CONFIG_GENERIC_ROUTES
                    .iter()
                    .map(|(path, _, symbol)| config_generic_abi(path, symbol)),
            )
            .collect(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("system config path").0.into(),
        catalog_family: "system".into(),
        subfamily: Some("config".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let named = |path: &str, arguments| TypeExpr::named(path, arguments);
    let record = |fields: Vec<(&str, TypeExpr)>| TypeDeclarationKind::Record {
        fields: fields
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
    };
    let declaration = if path == "CompatibilityLayer" {
        TypeDeclarationKind::Record {
            fields: vec![
                (
                    "compatibility",
                    named("ConfigCompatibilityOverrides", vec![]),
                ),
                ("profile_label", named("Option", vec![named("Str", vec![])])),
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
    } else if path == "ConfigCompatibility" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("trivia", named("ConfigTriviaProfile", vec![])),
                ("trailing_comma", named("TrailingCommaMode", vec![])),
                ("unquoted_key", named("KeyPolicy", vec![])),
                ("duplicate_key", named("DuplicateKeyPolicy", vec![])),
                ("number", named("NumberCompatibility", vec![])),
                (
                    "feature_guard",
                    named("Set", vec![TypeExpr::primitive(PrimitiveType::String)]),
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
    } else if path == "ConfigCompatibilityOverrides" {
        let option = |ty| named("Option", vec![ty]);
        record(vec![
            ("trivia", option(named("ConfigTriviaProfile", vec![]))),
            ("trailing_comma", option(named("TrailingCommaMode", vec![]))),
            ("unquoted_key", option(named("KeyPolicy", vec![]))),
            ("duplicate_key", option(named("DuplicateKeyPolicy", vec![]))),
            ("number", option(named("NumberCompatibility", vec![]))),
            (
                "feature_guard",
                option(named(
                    "Set",
                    vec![TypeExpr::primitive(PrimitiveType::String)],
                )),
            ),
        ])
    } else if path == "ConfigCompatibilitySources" {
        record(
            [
                "trivia",
                "trailing_comma",
                "unquoted_key",
                "duplicate_key",
                "number",
                "feature_guard",
                "profile_label",
            ]
            .into_iter()
            .map(|field| (field, named("ConfigSource", vec![])))
            .collect(),
        )
    } else if path == "ResolveCompatOptions" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("format", named("ConfigFormat", vec![])),
                ("stage", named("StageId", vec![])),
                (
                    "cli",
                    named("Option", vec![named("CompatibilityLayer", vec![])]),
                ),
                (
                    "env",
                    named("Option", vec![named("CompatibilityLayer", vec![])]),
                ),
                (
                    "manifest",
                    named("Option", vec![named("CompatibilityLayer", vec![])]),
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
    } else if path == "ResolvedConfigCompatibility" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("format", named("ConfigFormat", vec![])),
                ("source", named("ConfigSource", vec![])),
                ("profile_label", named("Option", vec![named("Str", vec![])])),
                ("compatibility", named("ConfigCompatibility", vec![])),
                ("sources", named("ConfigCompatibilitySources", vec![])),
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
    } else if let Some((_, variants)) = CONFIG_CONSTRUCTORS.iter().find(|(owner, _)| *owner == path)
    {
        TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{path}::{variant}"),
                    )
                })
                .collect(),
        }
    } else {
        TypeDeclarationKind::Opaque {
            layout_owner: "runtime/core/src/config".into(),
        }
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.system.config".into(),
        catalog_family: "system".into(),
        subfamily: Some("config".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: if matches!(path, "ConfigComparison" | "ConfigPatch") {
                vec![TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            declaration,
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: format!("std.system.config.{owner}"),
        catalog_family: "system".into(),
        subfamily: Some("config".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: if owner == "ConfigComparison" && variant == "Changed" {
                vec![TypeExpr::named(
                    "ConfigPatch",
                    vec![TypeExpr::variable("T")],
                )]
            } else {
                Vec::new()
            },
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
        binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.system.config-family-schemes-v1:{path}")) },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_system_config".into(),
    }
}

fn value_signature(path: &str) -> Option<Signature> {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let var = || TypeExpr::variable("T");
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let schema = || TypeExpr::named("Schema", vec![var()]);
    let patch = || TypeExpr::named("ConfigPatch", vec![var()]);
    let codec = |input, output| TypeExpr::Function {
        parameters: vec![input],
        result: Box::new(result(output, named("Diagnostic"))),
        effects: EffectSet::default(),
    };
    let type_parameter = |name: &str| TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    };
    let (parameters, output, effects, ownership, type_parameters) = match path {
        "std.system.config.apply_diff" => (
            vec![("value", var()), ("patch", patch()), ("schema", schema())],
            result(var(), named("Diagnostic")),
            vec!["config".into()],
            vec![Ownership::Owned, Ownership::Borrowed, Ownership::Borrowed],
            vec![type_parameter("T")],
        ),
        "std.system.config.compare" => (
            vec![
                ("old", var()),
                ("new", var()),
                ("schema", TypeExpr::named("Schema", vec![var()])),
            ],
            result(
                TypeExpr::named("ConfigComparison", vec![var()]),
                named("Diagnostic"),
            ),
            Vec::new(),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            vec![type_parameter("T")],
        ),
        "std.system.config.decode_patch" => (
            vec![
                ("text", TypeExpr::primitive(PrimitiveType::String)),
                ("schema", schema()),
                ("decode", codec(named("Json"), var())),
                ("encode", codec(var(), named("Json"))),
            ],
            result(patch(), named("Diagnostic")),
            Vec::new(),
            vec![Ownership::Borrowed; 4],
            vec![type_parameter("T")],
        ),
        "std.system.config.encode_patch" | "std.system.config.patch_changes" => (
            vec![("patch", patch()), ("encode", codec(var(), named("Json")))],
            result(
                if path.ends_with("encode_patch") {
                    TypeExpr::primitive(PrimitiveType::String)
                } else {
                    named("ChangeSet")
                },
                named("Diagnostic"),
            ),
            Vec::new(),
            vec![Ownership::Borrowed; 2],
            vec![type_parameter("T")],
        ),
        "std.system.config.compatibility_profile" => (
            vec![("name", TypeExpr::primitive(PrimitiveType::String))],
            result(named("ConfigCompatibility"), named("Diagnostic")),
            Vec::new(),
            vec![Ownership::Borrowed],
            Vec::new(),
        ),
        "std.system.config.compatibility_profile_for_stage" => (
            vec![("format", named("ConfigFormat")), ("stage", named("Stage"))],
            named("ConfigCompatibility"),
            Vec::new(),
            vec![Ownership::Copy, Ownership::Copy],
            Vec::new(),
        ),
        "std.system.config.config_compatibility.default" => (
            Vec::new(),
            named("ConfigCompatibility"),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ),
        "std.system.config.config_compatibility.stable" => (
            vec![("format", named("ConfigFormat"))],
            named("ConfigCompatibility"),
            Vec::new(),
            vec![Ownership::Copy],
            Vec::new(),
        ),
        "std.system.config.resolve_compat" => (
            vec![("options", named("ResolveCompatOptions"))],
            named("ResolvedConfigCompatibility"),
            Vec::new(),
            vec![Ownership::Borrowed],
            Vec::new(),
        ),
        "std.system.config.with_compat" => (
            vec![
                ("cfg", named("RunConfig")),
                ("compat", named("ConfigCompatibility")),
            ],
            named("RunConfig"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Vec::new(),
        ),
        "std.system.config.load" => (
            vec![
                ("path", named("Path")),
                ("schema", TypeExpr::named("Schema", vec![var()])),
            ],
            result(var(), named("Diagnostic")),
            vec!["io".into(), "config".into()],
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec![type_parameter("T")],
        ),
        "std.system.config.parse_yaml_stream" => (
            vec![
                (
                    "reader",
                    TypeExpr::named("BufferedReader", vec![TypeExpr::variable("R")]),
                ),
                ("schema", TypeExpr::named("Schema", vec![var()])),
            ],
            result(var(), named("Diagnostic")),
            vec!["io".into(), "io_blocking".into(), "config".into()],
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec![type_parameter("T"), type_parameter("R")],
        ),
        "std.system.config.validate" => (
            vec![
                ("value", var()),
                ("schema", TypeExpr::named("Schema", vec![var()])),
            ],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("Diagnostic"),
            ),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec![type_parameter("T")],
        ),
        _ => return None,
    };
    Some(Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: output,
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
    let generic = CONFIG_GENERIC_ROUTES
        .iter()
        .find(|(candidate, _, _)| *candidate == path);
    let direct = CONFIG_DIRECT_ROUTES
        .iter()
        .any(|(candidate, _)| *candidate == path)
        || generic.is_some();
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: if let Some((_, hook, _)) = generic {
            ExecutionRouteV3::CustomLlvm {
                id: BuiltinLoweringId::new(*hook),
                abi_keys: vec![AbiKey::new(format!("abi:value:{path}"))],
            }
        } else if direct {
            ExecutionRouteV3::DirectNative {
                abi_key: AbiKey::new(format!("abi:value:{path}")),
            }
        } else {
            ExecutionRouteV3::Unsupported {
                reason: "canonical pathへjoin済みのexact provider/loweringがない".into(),
                owner: "runtime/core/src/config".into(),
                reopen_condition: "canonical signatureを満たすproviderとfamily fixtureを追加する"
                    .into(),
            }
        },
        availability: availability(direct),
        evidence_policy: EvidencePolicy {
            fixtures: vec![if direct {
                "runtime/src/lib.rs"
            } else {
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/system_config.rs"
            }
            .into()],
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-config-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if direct {
            "runtime/src/lib.rs"
        } else {
            "runtime/core/src/config"
        }
        .into(),
    }
}

fn availability(direct: bool) -> AvailabilityContract {
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current exact providerを確認".into()
        } else {
            "canonical exact routeを未確認".into()
        },
        owner: "SIC2-W9-system-config-FG5".into(),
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
                if direct {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime/native",
            ),
            row(Engine::FixedPipeline, Availability::NotAudited, "SIC2-W9"),
            row(
                Engine::LlvmAot,
                if direct {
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
                if direct {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime/native",
            ),
        }],
        required_features: Vec::new(),
    }
}

fn config_direct_abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let parameters = match path {
        "std.system.config.encode_patch" | "std.system.config.patch_changes" => vec![
            pointer("patch", Ownership::Borrowed),
            pointer("encode", Ownership::Borrowed),
        ],
        "std.system.config.compatibility_profile" => vec![AbiParameter {
            name: "name".into(),
            ty: AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            ownership: Ownership::Copy,
        }],
        "std.system.config.compatibility_profile_for_stage" => vec![
            pointer("format", Ownership::Copy),
            pointer("stage", Ownership::Copy),
        ],
        "std.system.config.config_compatibility.default" => Vec::new(),
        "std.system.config.config_compatibility.stable" => {
            vec![pointer("format", Ownership::Copy)]
        }
        "std.system.config.resolve_compat" => vec![pointer("options", Ownership::Borrowed)],
        "std.system.config.with_compat" => vec![
            pointer("cfg", Ownership::Borrowed),
            pointer("compat", Ownership::Borrowed),
        ],
        _ => unreachable!("unknown direct config path: {path}"),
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
            artifact: ArtifactKind::NativeArchive,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-system-config-compat-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/core/src/config/compat.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

fn config_generic_abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let mut parameters = match path {
        "std.system.config.load" => vec![
            pointer("path", Ownership::Borrowed),
            pointer("schema", Ownership::Borrowed),
        ],
        "std.system.config.parse_yaml_stream" => vec![
            pointer("reader", Ownership::Borrowed),
            pointer("schema", Ownership::Borrowed),
        ],
        "std.system.config.validate" => vec![
            pointer("value", Ownership::Borrowed),
            pointer("schema", Ownership::Borrowed),
        ],
        "std.system.config.compare" => vec![
            pointer("old", Ownership::Borrowed),
            pointer("new", Ownership::Borrowed),
            pointer("schema", Ownership::Borrowed),
        ],
        "std.system.config.apply_diff" => vec![
            pointer("value", Ownership::Owned),
            pointer("patch", Ownership::Borrowed),
            pointer("schema", Ownership::Borrowed),
        ],
        "std.system.config.decode_patch" => vec![
            pointer("text", Ownership::Borrowed),
            pointer("schema", Ownership::Borrowed),
            pointer("decode", Ownership::Borrowed),
            pointer("encode", Ownership::Borrowed),
        ],
        _ => unreachable!("unknown generic config path: {path}"),
    };
    parameters.push(AbiParameter {
        name: "type_id".into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::U64,
        },
        ownership: Ownership::Copy,
    });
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
            abi_variant: "std-system-config-generic-witness-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/lib.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_config_contract_classifies_values_types_and_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 49);
        assert_eq!(contract.frontend.len(), 49);
        assert_eq!(contract.execution.len(), 14);
        assert_eq!(contract.artifact_abis.len(), 14);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            8
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            6
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
    }

    #[test]
    fn six_portable_config_compatibility_apis_preserve_direct_native_abi() {
        let contract = catalog_contract();
        for (path, symbol) in CONFIG_DIRECT_ROUTES {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect("config compat execution");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == *path)
                .expect("config compat ABI");
            assert_eq!(abi.providers[0].symbol, *symbol);
            if *path == "std.system.config.compatibility_profile" {
                let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                    panic!("compatibility_profile ABI must be explicit");
                };
                assert!(matches!(
                    parameters.as_slice(),
                    [AbiParameter {
                        ty: AbiType::Struct { layout_id },
                        ownership: Ownership::Copy,
                        ..
                    }] if layout_id == "reml_string_t"
                ));
            }
        }
    }

    #[test]
    fn five_generic_config_apis_preserve_witness_abi_with_type_identity() {
        let contract = catalog_contract();
        for (path, hook, symbol) in CONFIG_GENERIC_ROUTES {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect("generic config execution");
            assert!(matches!(
                &execution.route,
                ExecutionRouteV3::CustomLlvm { id, abi_keys }
                    if id.0 == *hook && abi_keys.len() == 1
            ));
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == *path)
                .expect("generic config ABI");
            assert_eq!(abi.providers[0].symbol, *symbol);
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("generic config ABI must be explicit");
            };
            assert_eq!(parameters.last().unwrap().name, "type_id");
            assert_eq!(parameters.last().unwrap().ownership, Ownership::Copy);
        }
    }

    #[test]
    fn two_canonical_config_compatibility_paths_have_no_aliases() {
        let contract = catalog_contract();
        for member in ["default", "stable"] {
            let canonical = format!("std.system.config.config_compatibility.{member}");
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == canonical)
                .expect("config_compatibility canonical surface");
            assert!(surface.aliases.is_empty());
        }
    }

    #[test]
    fn eleven_portable_config_apis_preserve_canonical_signatures_and_effects() {
        let contract = catalog_contract();
        let signature = |path: &str| {
            contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .unwrap_or_else(|| panic!("missing signature: {path}"))
        };
        let compare = signature("std.system.config.compare");
        assert_eq!(compare.type_parameters.len(), 1);
        assert_eq!(compare.parameters.len(), 3);
        assert!(compare.effects.effects.is_empty());
        let apply = signature("std.system.config.apply_diff");
        assert_eq!(apply.type_parameters.len(), 1);
        assert_eq!(apply.effects.effects, vec!["config"]);
        assert_eq!(
            signature("std.system.config.compatibility_profile_for_stage")
                .parameters
                .len(),
            2
        );
        assert!(signature("std.system.config.config_compatibility.default")
            .parameters
            .is_empty());
        let load = signature("std.system.config.load");
        assert_eq!(load.type_parameters.len(), 1);
        assert_eq!(load.effects.effects, vec!["io", "config"]);
        let parse = signature("std.system.config.parse_yaml_stream");
        assert_eq!(parse.type_parameters.len(), 2);
        assert_eq!(parse.parameters.len(), 2);
        assert_eq!(parse.effects.effects, vec!["io", "io_blocking", "config"]);
        let validate = signature("std.system.config.validate");
        assert_eq!(validate.type_parameters.len(), 1);
        assert!(validate.effects.effects.is_empty());
        assert_eq!(
            signature("std.system.config.resolve_compat")
                .parameters
                .len(),
            1
        );
        assert_eq!(
            signature("std.system.config.with_compat").parameters.len(),
            2
        );
    }
}
