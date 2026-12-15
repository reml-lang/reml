//! `reml-official-text` package contract.
//!
//! This surface is registered only when the package artifact resolves and stays outside the core standard library.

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
    StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TypeDeclaration,
    TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-text";
pub const PACKAGE_NAMESPACE: &str = "official.text";
pub const ABI_VARIANT: &str = "reml-official-text-0.1-v1";
pub const REGISTER_PURE_FILTER: &str = "official.text.template.filters.register_pure";
pub const REGISTER_SECURE_FILTER: &str = "official.text.template.filters.register_secure";
pub const RENDER_TO_SINK: &str = "official.text.template.render_to_sink";
pub const RENDER_TO_SINK_WITH_CAPABILITIES: &str =
    "official.text.template.render_to_sink_with_capabilities";
pub const RENDER_WITH_CAPABILITIES: &str = "official.text.template.render_with_capabilities";

const SPEC_OWNER: &str = "libraries/std/text/reference.md";
const RUNTIME_OWNER: &str = "runtime/src/official_text.rs";
const SCOPE: &str = "P50-text-official-package-multi-layer-gap-001";

const VALUES: &[&str] = &[
    "official.text.regex.captures",
    "official.text.regex.compile",
    "official.text.regex.find",
    "official.text.regex.is_match",
    "official.text.regex.options.default",
    "official.text.regex.replace",
    "official.text.regex.run_mode.default",
    "official.text.regex.to_diagnostic",
    "official.text.template.compile",
    "official.text.template.compile_with_capabilities",
    "official.text.template.compile_with_filters",
    "official.text.template.filters.empty",
    REGISTER_PURE_FILTER,
    REGISTER_SECURE_FILTER,
    "official.text.template.render",
    RENDER_TO_SINK,
    RENDER_TO_SINK_WITH_CAPABILITIES,
    RENDER_WITH_CAPABILITIES,
    "official.text.template.to_diagnostic",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        opaque_type("Regex"),
        record_type("RegexOptions", regex_options_fields()),
        record_type("RegexRunMode", regex_run_mode_fields()),
        opaque_type("RegexError"),
        record_type("Captures", captures_fields()),
        record_type("Match", match_fields()),
        sum_type("Replacement", &["Literal", "Expand"]),
        opaque_type("Template"),
        opaque_type("SecureTemplate"),
        opaque_type("TemplateFilters"),
        opaque_type("TemplateError"),
        record_type("TemplateLimits", template_limits_fields()),
        sum_type(
            "TemplateValue",
            &[
                "Null", "Bool", "Int", "UInt", "Float", "Str", "List", "Object",
            ],
        ),
        record_type("RenderOptions", render_options_fields()),
    ]);
    surfaces.extend([
        constructor("Replacement", "Literal", 0, vec![named("Str", vec![])]),
        constructor("Replacement", "Expand", 1, vec![named("Str", vec![])]),
        constructor("TemplateValue", "Null", 0, vec![]),
        constructor(
            "TemplateValue",
            "Bool",
            1,
            vec![TypeExpr::primitive(PrimitiveType::Bool)],
        ),
        constructor(
            "TemplateValue",
            "Int",
            2,
            vec![TypeExpr::primitive(PrimitiveType::Int)],
        ),
        constructor("TemplateValue", "UInt", 3, vec![named("UInt", vec![])]),
        constructor(
            "TemplateValue",
            "Float",
            4,
            vec![TypeExpr::primitive(PrimitiveType::Float)],
        ),
        constructor("TemplateValue", "Str", 5, vec![named("Str", vec![])]),
        constructor(
            "TemplateValue",
            "List",
            6,
            vec![named("List", vec![named("TemplateValue", vec![])])],
        ),
        constructor(
            "TemplateValue",
            "Object",
            7,
            vec![named(
                "Map",
                vec![named("Str", vec![]), named("TemplateValue", vec![])],
            )],
        ),
    ]);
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
                "compiler/analysis/src/typeck/driver.rs::apply_official_text_package_contract"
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
        "official.text.regex.captures" => Some("reml_official_text_regex_captures_v1"),
        "official.text.regex.compile" => Some("reml_official_text_regex_compile_v1"),
        "official.text.regex.find" => Some("reml_official_text_regex_find_v1"),
        "official.text.regex.is_match" => Some("reml_official_text_regex_is_match_v1"),
        "official.text.regex.options.default" => {
            Some("reml_official_text_regex_options_default_v1")
        }
        "official.text.regex.replace" => Some("reml_official_text_regex_replace_v1"),
        "official.text.regex.run_mode.default" => {
            Some("reml_official_text_regex_run_mode_default_v1")
        }
        "official.text.regex.to_diagnostic" => Some("reml_official_text_regex_to_diagnostic_v1"),
        "official.text.template.compile" => Some("reml_official_text_template_compile_v1"),
        "official.text.template.compile_with_capabilities" => {
            Some("reml_official_text_template_compile_with_capabilities_v1")
        }
        "official.text.template.compile_with_filters" => {
            Some("reml_official_text_template_compile_with_filters_v1")
        }
        "official.text.template.filters.empty" => {
            Some("reml_official_text_template_filters_empty_v1")
        }
        REGISTER_PURE_FILTER => Some("reml_official_text_template_filters_register_pure_v1"),
        REGISTER_SECURE_FILTER => Some("reml_official_text_template_filters_register_secure_v1"),
        "official.text.template.render" => Some("reml_official_text_template_render_v1"),
        RENDER_TO_SINK => Some("reml_official_text_template_render_to_sink_v1"),
        RENDER_TO_SINK_WITH_CAPABILITIES => {
            Some("reml_official_text_template_render_to_sink_with_capabilities_v1")
        }
        RENDER_WITH_CAPABILITIES => Some("reml_official_text_template_render_with_capabilities_v1"),
        "official.text.template.to_diagnostic" => {
            Some("reml_official_text_template_to_diagnostic_v1")
        }
        _ => None,
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn usize_ty() -> TypeExpr {
    named("USize", vec![])
}
fn result(ok: TypeExpr, error: &str) -> TypeExpr {
    named("Result", vec![ok, named(error, vec![])])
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
        catalog_family: "official-text".into(),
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
fn constructor(
    owner: &str,
    variant: &str,
    tag: u32,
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
            explicit_tag: Some(tag),
        }),
    );
    entry.namespace = format!("{PACKAGE_NAMESPACE}.{owner}");
    entry
}

fn match_fields() -> Vec<RecordField> {
    fields(vec![
        ("start", usize_ty()),
        ("end", usize_ty()),
        ("text", named("Str", vec![])),
    ])
}
fn regex_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("literal", TypeExpr::primitive(PrimitiveType::Bool)),
        ("max_ast_nodes", usize_ty()),
    ])
}
fn regex_run_mode_fields() -> Vec<RecordField> {
    fields(vec![
        ("start_at", named("Option", vec![usize_ty()])),
        ("end_at", named("Option", vec![usize_ty()])),
        ("find_all", TypeExpr::primitive(PrimitiveType::Bool)),
    ])
}
fn captures_fields() -> Vec<RecordField> {
    fields(vec![(
        "groups",
        named("List", vec![named("Option", vec![named("Match", vec![])])]),
    )])
}
fn template_limits_fields() -> Vec<RecordField> {
    fields(vec![
        ("max_source_bytes", usize_ty()),
        ("max_nodes", usize_ty()),
        ("max_depth", usize_ty()),
    ])
}
fn render_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("escape_html", TypeExpr::primitive(PrimitiveType::Bool)),
        ("max_output_bytes", usize_ty()),
    ])
}

fn template_filter_type(secure: bool) -> TypeExpr {
    TypeExpr::Function {
        parameters: vec![
            named("TemplateValue", vec![]),
            named("List", vec![named("TemplateValue", vec![])]),
        ],
        result: Box::new(result(named("TemplateValue", vec![]), "TemplateError")),
        effects: EffectSet {
            effects: vec![],
            open_row: secure.then(|| "filter_effects".into()),
        },
    }
}

fn signature(path: &str) -> Signature {
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let regex = named("Regex", vec![]);
    let text = named("Str", vec![]);
    let secure_render = matches!(
        path,
        RENDER_WITH_CAPABILITIES | RENDER_TO_SINK_WITH_CAPABILITIES
    );
    let streaming = matches!(path, RENDER_TO_SINK | RENDER_TO_SINK_WITH_CAPABILITIES);
    let (parameters, output) = match path {
        "official.text.regex.captures" => (
            vec![parameter("regex", regex), parameter("text", text)],
            result(
                named("Option", vec![named("Captures", vec![])]),
                "RegexError",
            ),
        ),
        "official.text.regex.compile" => (
            vec![
                parameter("pattern", text),
                parameter("options", named("RegexOptions", vec![])),
            ],
            result(named("Regex", vec![]), "RegexError"),
        ),
        "official.text.regex.find" => (
            vec![parameter("regex", regex), parameter("text", text)],
            result(named("Option", vec![named("Match", vec![])]), "RegexError"),
        ),
        "official.text.regex.is_match" => (
            vec![parameter("regex", regex), parameter("text", text)],
            result(TypeExpr::primitive(PrimitiveType::Bool), "RegexError"),
        ),
        "official.text.regex.options.default" => (vec![], named("RegexOptions", vec![])),
        "official.text.regex.replace" => (
            vec![
                parameter("regex", regex),
                parameter("text", text),
                parameter("replacement", named("Replacement", vec![])),
                parameter("limit", usize_ty()),
            ],
            result(named("Str", vec![]), "RegexError"),
        ),
        "official.text.regex.run_mode.default" => (vec![], named("RegexRunMode", vec![])),
        "official.text.regex.to_diagnostic" => (
            vec![parameter("error", named("RegexError", vec![]))],
            named("Diagnostic", vec![]),
        ),
        "official.text.template.compile" => (
            vec![
                parameter("source", text),
                parameter("limits", named("TemplateLimits", vec![])),
            ],
            result(named("Template", vec![]), "TemplateError"),
        ),
        "official.text.template.compile_with_filters"
        | "official.text.template.compile_with_capabilities" => (
            vec![
                parameter("source", text),
                parameter("limits", named("TemplateLimits", vec![])),
                parameter("filters", named("TemplateFilters", vec![])),
            ],
            result(
                named(
                    if path == "official.text.template.compile_with_filters" {
                        "Template"
                    } else {
                        "SecureTemplate"
                    },
                    vec![],
                ),
                "TemplateError",
            ),
        ),
        "official.text.template.filters.empty" => (vec![], named("TemplateFilters", vec![])),
        REGISTER_PURE_FILTER => (
            vec![
                parameter("registry", named("TemplateFilters", vec![])),
                parameter("name", text),
                parameter("filter", template_filter_type(false)),
            ],
            result(named("TemplateFilters", vec![]), "TemplateError"),
        ),
        REGISTER_SECURE_FILTER => (
            vec![
                parameter("registry", named("TemplateFilters", vec![])),
                parameter("name", text),
                parameter("filter", template_filter_type(true)),
                parameter("capability", named("CapabilityId", vec![])),
                parameter("required_stage", named("StageId", vec![])),
            ],
            result(named("TemplateFilters", vec![]), "TemplateError"),
        ),
        "official.text.template.render"
        | RENDER_WITH_CAPABILITIES
        | RENDER_TO_SINK
        | RENDER_TO_SINK_WITH_CAPABILITIES => {
            let mut parameters = vec![
                parameter(
                    "template",
                    named(
                        if secure_render {
                            "SecureTemplate"
                        } else {
                            "Template"
                        },
                        vec![],
                    ),
                ),
                parameter(
                    "values",
                    named(
                        "Map",
                        vec![named("Str", vec![]), named("TemplateValue", vec![])],
                    ),
                ),
                parameter("options", named("RenderOptions", vec![])),
            ];
            let output = if streaming {
                let result = result(TypeExpr::primitive(PrimitiveType::Unit), "TemplateError");
                parameters.push(parameter(
                    "sink",
                    TypeExpr::Function {
                        parameters: vec![text],
                        result: Box::new(result.clone()),
                        effects: EffectSet {
                            effects: vec![],
                            open_row: Some("sink_effects".into()),
                        },
                    },
                ));
                result
            } else {
                result(text, "TemplateError")
            };
            (parameters, output)
        }
        "official.text.template.to_diagnostic" => (
            vec![parameter("error", named("TemplateError", vec![]))],
            named("Diagnostic", vec![]),
        ),
        _ => unreachable!("fixed official.text path"),
    };
    Signature {
        id: format!("p50-official-text-v1:{path}"),
        type_parameters: Vec::<TypeParameter>::new(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result: output,
        effects: EffectSet {
            effects: if path == REGISTER_SECURE_FILTER || secure_render {
                vec!["runtime".into()]
            } else {
                vec![]
            },
            open_row: match path {
                RENDER_WITH_CAPABILITIES => Some("filter_effects".into()),
                RENDER_TO_SINK => Some("sink_effects".into()),
                RENDER_TO_SINK_WITH_CAPABILITIES => Some("render_effects".into()),
                _ => None,
            },
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let availability = |engine, status, reason: &str, evidence: Vec<String>| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status,
            reason: reason.into(),
            owner: "PKG-OFFICIAL-TEXT".into(),
            evidence,
            reopen_condition: "package ABI, provider identity, or target evidence changes".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                availability(Engine::Frontend, Availability::Supported, "resolved artifact", vec![SPEC_OWNER.into()]),
                availability(Engine::DirectRuntime, Availability::Supported, "versioned native provider", vec![RUNTIME_OWNER.into()]),
                availability(Engine::LlvmAot, Availability::Supported, "direct symbol route", vec!["compiler/backend/llvm/src/builtin_api_routes.rs".into()]),
                availability(Engine::Jit, Availability::NotAudited, "not audited", vec![]),
                availability(Engine::Interpreter, Availability::NotAudited, "not audited", vec![]),
                availability(Engine::Wasm, Availability::Unsupported, "official.text.unsupported_target", vec![]),
            ],
            targets: vec![
                TargetAvailability { target: "macos-arm64".into(), availability: AvailabilityEvidence { status: Availability::Supported, reason: "bounded package provider".into(), owner: "PKG-OFFICIAL-TEXT".into(), evidence: vec![RUNTIME_OWNER.into()], reopen_condition: "native provider or ABI changes".into() } },
                TargetAvailability { target: "wasm32-*".into(), availability: AvailabilityEvidence { status: Availability::Unsupported, reason: "official.text.unsupported_target".into(), owner: "PKG-OFFICIAL-TEXT".into(), evidence: vec![], reopen_condition: "compatible Wasm provider and fixture are added".into() } },
                TargetAvailability { target: "other".into(), availability: AvailabilityEvidence { status: Availability::NotAudited, reason: "macOS evidence is not extrapolated".into(), owner: SCOPE.into(), evidence: vec![], reopen_condition: "target-specific fixture is added".into() } },
            ],
            required_features: vec![PACKAGE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME_OWNER.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: SCOPE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol"
                .into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let mut parameters = (0..signature(path).parameters.len())
        .map(|index| AbiParameter {
            name: format!("arg{index}"),
            ty: AbiType::Pointer {
                mutable: true,
                pointee: "reml_official_text_value_v1".into(),
            },
            ownership: Ownership::Borrowed,
        })
        .collect::<Vec<_>>();
    if matches!(
        path,
        REGISTER_SECURE_FILTER | RENDER_WITH_CAPABILITIES | RENDER_TO_SINK_WITH_CAPABILITIES
    ) {
        parameters.push(AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        });
    }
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
                pointee: "reml_official_text_value_v1".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path)
                .expect("fixed official.text path")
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
    fn official_text_defines_nineteen_values_fourteen_types_and_ten_constructors() {
        let contract = catalog_contract();
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 19);
        assert_eq!(count(StdlibCategory::Type), 14);
        assert_eq!(count(StdlibCategory::Constructor), 10);
        assert_eq!(contract.execution.len(), 19);
        assert_eq!(contract.artifact_abis.len(), 19);
    }

    #[test]
    fn signatures_omit_defaults_and_preserve_package_identity() {
        assert_eq!(signature("official.text.regex.compile").parameters.len(), 2);
        assert_eq!(signature("official.text.regex.replace").parameters.len(), 4);
        assert_eq!(
            signature("official.text.template.render").parameters.len(),
            3
        );
        let value: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-text.json"
        ))
        .expect("official text artifact");
        assert_eq!(value["package"]["id"], PACKAGE_ID);
        assert_eq!(value["abi"]["variant"], ABI_VARIANT);
    }
}
