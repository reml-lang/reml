//! `std.text.template` の宣言。テンプレートのコンパイル、フィルターの登録、描画。

use crate::stdlib::*;

use super::*;

const MODULE: &str = "std.text.template";
const SPEC: &str = "libraries/std/text/reference.md";
const RUNTIME: &str = "libraries/std/text/src/template/mod.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/std_text_template.reml";

pub const TEMPLATE_REGISTER_PURE: &str = "std.text.template.filters.register_pure";
pub const TEMPLATE_RENDER_TO_SINK: &str = "std.text.template.render_to_sink";

/// 公開操作とランタイムのシンボル。
const OPERATIONS: &[(&str, &str)] = &[
    (
        "std.text.template.compile",
        "reml_std_text_template_compile_v1",
    ),
    (
        "std.text.template.compile_with_filters",
        "reml_std_text_template_compile_with_filters_v1",
    ),
    (
        "std.text.template.filters.empty",
        "reml_std_text_template_filters_empty_v1",
    ),
    (
        TEMPLATE_REGISTER_PURE,
        "reml_std_text_template_filters_register_pure_v1",
    ),
    (
        "std.text.template.render",
        "reml_std_text_template_render_v1",
    ),
    (
        TEMPLATE_RENDER_TO_SINK,
        "reml_std_text_template_render_to_sink_v1",
    ),
    (
        "std.text.template.to_diagnostic",
        "reml_std_text_template_to_diagnostic_v1",
    ),
];

pub(super) fn values() -> impl Iterator<Item = &'static str> {
    OPERATIONS.iter().map(|(path, _)| *path)
}

pub fn catalog_contract() -> StdlibContractV3 {
    let variants = [
        ("Null", None),
        ("Bool", Some(primitive(PrimitiveType::Bool))),
        ("Int", Some(primitive(PrimitiveType::Int))),
        ("UInt", Some(named("UInt"))),
        ("Float", Some(primitive(PrimitiveType::Float))),
        ("Str", Some(named("Str"))),
        (
            "List",
            Some(TypeExpr::named("List", vec![named("TemplateValue")])),
        ),
        ("Object", Some(value_map())),
    ];
    let mut surfaces = vec![
        opaque_type("Template"),
        opaque_type("TemplateFilters"),
        opaque_type("TemplateError"),
        record_type(
            "TemplateLimits",
            vec![
                ("max_source_bytes", named("USize")),
                ("max_nodes", named("USize")),
                ("max_depth", named("USize")),
            ],
        ),
        record_type(
            "RenderOptions",
            vec![
                ("escape_html", primitive(PrimitiveType::Bool)),
                ("max_output_bytes", named("USize")),
            ],
        ),
        type_surface(
            "TemplateValue",
            TypeDeclarationKind::Sum {
                constructors: variants
                    .iter()
                    .map(|(variant, _)| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("TemplateValue::{variant}"),
                        )
                    })
                    .collect(),
            },
        ),
    ];
    surfaces.extend(
        variants
            .into_iter()
            .enumerate()
            .map(|(tag, (variant, payload))| {
                surface(
                    &format!("TemplateValue::{variant}"),
                    StdlibCategory::Constructor,
                    SurfaceDeclaration::Constructor(ConstructorDeclaration {
                        owner_type: SurfaceKey::from_category_path(
                            StdlibCategory::Type,
                            "TemplateValue",
                        ),
                        parameters: payload.into_iter().collect(),
                        tag_policy: ConstructorTagPolicy::Explicit,
                        explicit_tag: Some(tag as u32),
                    }),
                )
            }),
    );
    surfaces.extend(values().map(|path| {
        surface(
            path,
            StdlibCategory::Value,
            SurfaceDeclaration::ValueIdentity,
        )
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value {
                FrontendBinding::Generated
            } else {
                FrontendBinding::None
            },
            registration_phase: match surface.category {
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
                StdlibCategory::Value => RegistrationPhase::DependentValue,
                _ => RegistrationPhase::StdlibType,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_template".into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = values().map(execution).collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = OPERATIONS
        .iter()
        .map(|(path, symbol)| abi(path, symbol))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn signature(path: &str) -> Signature {
    let result = |ok| TypeExpr::named("Result", vec![ok, named("TemplateError")]);
    let source = || {
        vec![
            p("source", named("Str")),
            p("limits", named("TemplateLimits")),
        ]
    };
    let render = || {
        vec![
            p("template", named("Template")),
            p("values", value_map()),
            p("options", named("RenderOptions")),
        ]
    };
    let mut open_row = None;
    let (parameters, output) = match path {
        "std.text.template.compile" => (source(), result(named("Template"))),
        "std.text.template.compile_with_filters" => {
            let mut parameters = source();
            parameters.push(p("filters", named("TemplateFilters")));
            (parameters, result(named("Template")))
        }
        "std.text.template.filters.empty" => (Vec::new(), named("TemplateFilters")),
        TEMPLATE_REGISTER_PURE => (
            vec![
                p("registry", named("TemplateFilters")),
                p("name", named("Str")),
                p(
                    "filter",
                    TypeExpr::Function {
                        parameters: vec![
                            named("TemplateValue"),
                            TypeExpr::named("List", vec![named("TemplateValue")]),
                        ],
                        result: Box::new(result(named("TemplateValue"))),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            result(named("TemplateFilters")),
        ),
        "std.text.template.render" => (render(), result(named("Str"))),
        TEMPLATE_RENDER_TO_SINK => {
            let written = result(primitive(PrimitiveType::Unit));
            open_row = Some("sink_effects".to_string());
            let mut parameters = render();
            parameters.push(p(
                "sink",
                TypeExpr::Function {
                    parameters: vec![named("Str")],
                    result: Box::new(written.clone()),
                    effects: EffectSet {
                        effects: Vec::new(),
                        open_row: open_row.clone(),
                    },
                },
            ));
            (parameters, written)
        }
        "std.text.template.to_diagnostic" => (
            vec![p("error", named("TemplateError"))],
            named("Diagnostic"),
        ),
        _ => unreachable!("std.text.template の固定した操作"),
    };
    Signature {
        id: path.into(),
        type_parameters: Vec::new(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters,
        result: output,
        effects: EffectSet {
            effects: Vec::new(),
            open_row,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "ランタイムの実装または対象環境が変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let unchecked = "テンプレートの操作は LLVM AOT だけで確かめている";
    let wasm = "Wasm のランタイムに描画の実装がない";
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: abi_key(path),
        },
        availability: AvailabilityContract {
            engines: vec![
                engine(
                    Engine::Frontend,
                    Availability::Supported,
                    "契約から署名を登録する",
                    &["compiler/frontend/tests/typeck_std_text_template.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムがテンプレートを解析して描画する",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "実行ファイルの出力で確かめた",
                    &[FIXTURE],
                ),
                engine(Engine::Jit, Availability::NotAudited, unchecked, &[]),
                engine(
                    Engine::Interpreter,
                    Availability::NotAudited,
                    unchecked,
                    &[],
                ),
                engine(Engine::Wasm, Availability::Unsupported, wasm, &[]),
            ],
            targets: vec![
                TargetAvailability {
                    target: "aarch64-apple-darwin".into(),
                    availability: evidence(
                        Availability::Supported,
                        "macOS arm64 で確かめた",
                        &[FIXTURE],
                    ),
                },
                TargetAvailability {
                    target: "wasm32-*".into(),
                    availability: evidence(Availability::Unsupported, wasm, &[]),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), FIXTURE.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/text.rs".into(),
    }
}

fn abi_key(path: &str) -> AbiKey {
    AbiKey::new(format!("abi:std:text:value:{path}"))
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let value = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let parameters = signature(path)
        .parameters
        .into_iter()
        .map(|parameter| AbiParameter {
            name: parameter.name,
            ty: value(),
            ownership: Ownership::Borrowed,
        })
        .collect();
    ArtifactAbiContractV3 {
        abi_key: abi_key(path),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: value(),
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
            abi_variant: "std-text-template-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: RUNTIME.into(),
        },
    )
}
fn record_type(name: &str, fields: Vec<(&str, TypeExpr)>) -> SurfaceCatalogEntry {
    let fields = fields
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect();
    type_surface(name, TypeDeclarationKind::Record { fields })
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
        namespace: MODULE.into(),
        catalog_family: "text".into(),
        subfamily: Some("template".into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}
fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}
fn primitive(kind: PrimitiveType) -> TypeExpr {
    TypeExpr::primitive(kind)
}
fn value_map() -> TypeExpr {
    TypeExpr::named("Map", vec![named("Str"), named("TemplateValue")])
}
fn p(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_signature_and_an_abi() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        // 7 operations, 6 types, and 8 constructors.
        assert_eq!(contract.surfaces.len(), 21);
        assert_eq!(contract.execution.len(), OPERATIONS.len());
        for abi in &contract.artifact_abis {
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("{} の形が明示されていない", abi.logical_operation)
            };
            assert_eq!(
                parameters.len(),
                signature(&abi.logical_operation).parameters.len(),
                "{}",
                abi.logical_operation
            );
        }
    }
}
