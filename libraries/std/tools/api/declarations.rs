use super::*;

pub(super) fn contract() -> StdlibContractV3 {
    let spec = "libraries/std/tools/reference.md";
    let mut surfaces = vec![
        base(
            "tools",
            spec,
            StdlibCategory::Type,
            "ContextBridge",
            SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: Vec::new(),
                declaration: TypeDeclarationKind::Opaque {
                    layout_owner: "libraries/std/parse/src/embedded.rs".into(),
                },
            }),
        ),
        base(
            "tools",
            spec,
            StdlibCategory::Type,
            "DslExportSignature",
            SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: vec![TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                }],
                declaration: TypeDeclarationKind::Record {
                    fields: vec![
                        field("name", named("Str"), 0),
                        field("category", option(named("Str")), 1),
                        field(
                            "allows_effects",
                            applied("Set", vec![named("EffectTag")]),
                            2,
                        ),
                        field(
                            "requires_capabilities",
                            applied("List", vec![named("CapabilityId")]),
                            3,
                        ),
                        field("stage_bounds", option(named("DslStageBounds")), 4),
                        field(
                            "extra",
                            applied("Map", vec![named("Str"), TypeExpr::variable("T")]),
                            5,
                        ),
                    ],
                },
            }),
        ),
        record(
            "tools",
            spec,
            "DslStageBounds",
            vec![
                field("minimum", option(named("Stage")), 0),
                field("maximum", option(named("Stage")), 1),
                field("current", option(named("Stage")), 2),
            ],
        ),
    ];
    surfaces.extend(sum_canonical(
        "tools",
        spec,
        "OutputFormat",
        &["Json", "Markdown", "Human"],
    ));
    let mut contract = finalize(surfaces);
    let path = "std.tools.ContextBridge::inherit";
    let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
    contract.surfaces.push(SurfaceCatalogEntry {
        key: key.clone(),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.tools".into(),
        catalog_family: "tools".into(),
        subfamily: Some("declarations".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: spec.into(),
    });
    contract.frontend.push(FrontendSemantics {
        surface_key: key.clone(),
        signature: None,
        binding: FrontendBinding::Custom {
            id: CustomSchemeId("std.tools.family-schemes-v1:std.tools.ContextBridge::inherit".into()),
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/tools.rs::apply_std_tools_and_embedded".into(),
    });
    let unsupported = AvailabilityEvidence {
        status: Availability::Unsupported,
        reason: "ContextBridgeはfrontend/parser-library identityでnative ABI provider未実装".into(),
        owner: "P13-035-tools".into(),
        evidence: vec!["compiler/analysis/src/typeck/driver/stdlib_surface/values/tools.rs".into()],
        reopen_condition: "owned ContextBridge providerとbackend loweringを追加する".into(),
    };
    contract.execution.push(ExecutionContractV3 {
        surface_key: key,
        route: ExecutionRouteV3::Unsupported {
            reason: "canonical native provider未実装".into(),
            owner: "P13-035-tools".into(),
            reopen_condition: "owned ContextBridge providerとbackend loweringを追加する".into(),
        },
        availability: AvailabilityContract {
            engines: vec![EngineAvailability {
                engine: Engine::Frontend,
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "frontend bindingを確認".into(),
                    owner: "P13-035-tools".into(),
                    evidence: vec![
                        "compiler/analysis/src/typeck/driver/stdlib_surface/values/tools.rs".into(),
                    ],
                    reopen_condition: "binding変更".into(),
                },
            }],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: unsupported,
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["compiler/frontend/tests".into()],
            required_engines: vec![Engine::Frontend],
            owner: "P13-035-tools".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "P13-035-tools".into(),
    });
    contract
        .surfaces
        .sort_by(|left, right| left.key.cmp(&right.key));
    contract
        .frontend
        .sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    contract
        .execution
        .sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    contract
}
