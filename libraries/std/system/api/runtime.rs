//! `std.system.runtime` bounded migration unit.

use super::*;
use crate::stdlib::*;

const WITH_SCHEDULER: &str = "std.system.runtime.realtime.with_scheduler";

const VALUES: &[&str] = &[
    "std.system.runtime.realtime.sleep_precise",
    "std.system.runtime.realtime.create_timer",
    "std.system.runtime.realtime.cancel_timer",
    "std.system.runtime.realtime.wait_timer",
    "std.system.runtime.realtime.release_timer",
    WITH_SCHEDULER,
    "std.system.runtime.plugin.invoke",
    "std.system.runtime.acquire_bridge",
    "std.system.runtime.capability_name",
    "std.system.runtime.check_capability",
    "std.system.runtime.describe",
    "std.system.runtime.describe_bridge",
    "std.system.runtime.execution_scope",
    "std.system.runtime.family_tag",
    "std.system.runtime.get_capability_registry",
    "std.system.runtime.get_default_scheduler",
    "std.system.runtime.has_capability",
    "std.system.runtime.has_target_capability",
    "std.system.runtime.platform_capabilities",
    "std.system.runtime.platform_features",
    "std.system.runtime.platform_info",
    "std.system.runtime.platform_variant",
    "std.system.runtime.register_bridge",
    "std.system.runtime.runtime_capabilities",
    "std.system.runtime.target_capabilities",
    "std.system.runtime.verify_capability",
    "std.system.runtime.verify_capability_stage",
    "std.system.runtime.verify_requirement_set",
];

const REALTIME: &[(&str, &str)] = &[
    (
        "std.system.runtime.realtime.sleep_precise",
        "reml_std_system_realtime_sleep_precise_v1",
    ),
    (
        "std.system.runtime.realtime.create_timer",
        "reml_std_system_realtime_create_timer_v1",
    ),
    (
        "std.system.runtime.realtime.cancel_timer",
        "reml_std_system_realtime_cancel_timer_v1",
    ),
    (
        "std.system.runtime.realtime.wait_timer",
        "reml_std_system_realtime_wait_timer_v1",
    ),
    (
        "std.system.runtime.realtime.release_timer",
        "reml_std_system_realtime_release_timer_v1",
    ),
    (WITH_SCHEDULER, "reml_std_system_realtime_with_scheduler_v1"),
];

const REALTIME_ERRORS: &[&str] = &[
    "Unsupported",
    "PermissionDenied",
    "InvalidPolicy",
    "TimerOverflow",
    "DeadlineMissed",
    "SelfWait",
    "ClockFailed",
    "WorkerFailed",
    "HandlerFailed",
    "UnknownTimer",
    "InvalidHandler",
    "SchedulerFailed",
];

const OPAQUE_TYPES: &[(&str, &str)] = &[
    (
        "PlatformInfo",
        "runtime/src/system/platform_info_lane.rs::PlatformInfo",
    ),
    (
        "RuntimeBridgeReloadSpec",
        "runtime/src/runtime/bridge.rs::RuntimeBridgeReloadSpec (provider未接続)",
    ),
    (
        "RuntimeBridgeReloadHandle",
        "runtime/src/runtime/bridge.rs::RuntimeBridgeReloadHandle (provider未接続)",
    ),
];
const STRING_ALIASES: &[&str] = &[
    "RuntimeCapability",
    "TargetCapability",
    "RuntimeBridgeId",
    "CapabilityId",
];
const CONSTRUCTORS: &[(&str, u32)] = &[
    ("StageRequirement::Exact", 0),
    ("StageRequirement::AtLeast", 1),
];
const CANONICAL_STAGE_REQUIREMENT_CONSTRUCTORS: &[&str] =
    &["StageRequirement::Exact", "StageRequirement::AtLeast"];

const CAPABILITY_HANDLE_CONSTRUCTORS: &[(&str, &str)] = &[
    ("Gc", "GcCapability"),
    ("Io", "IoCapability"),
    ("Async", "AsyncCapability"),
    ("Fiber", "FiberCapability"),
    ("Actor", "ActorRuntimeCapability"),
    ("Audit", "AuditCapability"),
    ("Metrics", "MetricsCapability"),
    ("Plugin", "PluginCapability"),
    ("System", "SyscallCapability"),
    ("Process", "ProcessCapability"),
    ("Memory", "MemoryCapability"),
    ("Signal", "SignalCapability"),
    ("Hardware", "HardwareCapability"),
    ("RealTime", "RealTimeCapability"),
    ("Security", "SecurityCapability"),
];

const CAPABILITY_ERROR_KIND_CONSTRUCTORS: &[&str] = &[
    "NotFound",
    "AlreadyRegistered",
    "InvalidHandle",
    "SecurityViolation",
    "UnsafeViolation",
    "StageViolation",
];

const CAPABILITY_CHECK_ERROR_KIND_CONSTRUCTORS: &[&str] = &[
    "NotRegistered",
    "PermissionDenied",
    "StageInsufficient",
    "TargetUnsupported",
    "ProviderUnavailable",
    "Indeterminate",
];
const CAPABILITY_STATUS_CONSTRUCTORS: &[&str] =
    &["Granted", "Denied", "Unsupported", "Unavailable"];

const CAPABILITY_PROVIDER_CONSTRUCTORS: &[&str] =
    &["Core", "Plugin", "ExternalBridge", "RuntimeComponent"];

const RUNTIME_BRIDGE_ERROR_CONSTRUCTORS: &[&str] = &[
    "RegistryUnavailable",
    "AlreadyRegistered",
    "NotFound",
    "CapabilityViolation",
    "TargetMismatch",
    "StageViolation",
    "ReloadUnsupported",
    "ReloadFailure",
];

const CUSTOM: &[(&str, &str, &str)] = &[
    (
        "std.system.runtime.platform_info",
        "std-system-runtime-platform-info.lowering-v1",
        "reml_std_platform_system_env_platform_info",
    ),
    (
        "std.system.runtime.has_capability",
        "std-system-runtime-has-capability.lowering-v1",
        "reml_std_system_runtime_has_capability",
    ),
    (
        "std.system.runtime.plugin.invoke",
        "std-system-runtime-plugin-invoke.lowering-v1",
        "reml_std_system_runtime_plugin_invoke",
    ),
    (
        "std.system.runtime.execution_scope",
        "std-system-runtime-execution-scope.lowering-v1",
        "reml_std_system_inspect_execution_scope",
    ),
    (
        "std.system.runtime.verify_capability",
        "std-system-runtime-verify-capability.lowering-v1",
        "reml_std_system_runtime_verify_capability",
    ),
    (
        "std.system.runtime.verify_capability_stage",
        "std-system-runtime-verify-capability-stage.lowering-v1",
        "reml_std_system_runtime_verify_capability_stage",
    ),
    (
        "std.system.runtime.verify_requirement_set",
        "std-system-runtime-verify-requirement-set.lowering-v1",
        "reml_std_system_runtime_verify_requirement_set",
    ),
    (
        "std.system.runtime.register_bridge",
        "std-system-runtime-register-bridge.lowering-v1",
        "reml_std_system_runtime_register_bridge",
    ),
    (
        "std.system.runtime.describe_bridge",
        "std-system-runtime-describe-bridge.lowering-v1",
        "reml_std_system_runtime_describe_bridge",
    ),
    (
        "std.system.runtime.acquire_bridge",
        "std-system-runtime-acquire-bridge.lowering-v1",
        "reml_std_system_runtime_acquire_bridge",
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    add_realtime_declarations(&mut surfaces);
    surfaces.extend(OPAQUE_TYPES.iter().map(|(path, layout_owner)| {
        type_surface(
            path,
            TypeDeclarationKind::Opaque {
                layout_owner: (*layout_owner).into(),
            },
        )
    }));
    surfaces.extend(STRING_ALIASES.iter().map(|path| {
        type_surface(
            path,
            TypeDeclarationKind::Alias {
                target: named("Str"),
            },
        )
    }));
    surfaces.push(type_surface(
        "RuntimeBridgeDescriptor",
        TypeDeclarationKind::Record {
            fields: vec![
                field("id", named("RuntimeBridgeId"), 0),
                field("stage", named("StageId"), 1),
                field(
                    "required_capabilities",
                    app("Set", vec![named("CapabilityId")]),
                    2,
                ),
                field("required_effects", app("Set", vec![named("EffectTag")]), 3),
                field("target_profiles", app("Set", vec![named("Str")]), 4),
                field(
                    "reload",
                    app("Option", vec![named("RuntimeBridgeReloadSpec")]),
                    5,
                ),
                field("audit", named("RuntimeBridgeAuditSpec"), 6),
                field("manifest_path", app("Option", vec![named("Path")]), 7),
            ],
        },
    ));
    surfaces.push(type_surface(
        "RuntimeBridgeAuditSpec",
        TypeDeclarationKind::Record {
            fields: vec![
                field("audit_domain", named("Str"), 0),
                field("mandatory_events", app("Set", vec![named("Str")]), 1),
                field("requires_audit_effect", named("Bool"), 2),
                field("rollout_checklist", app("List", vec![named("Str")]), 3),
            ],
        },
    ));
    surfaces.push(type_surface(
        "PluginInvokeError",
        TypeDeclarationKind::Record {
            fields: vec![
                field("code", named("Str"), 0),
                field("message", named("Str"), 1),
            ],
        },
    ));
    surfaces.push(type_surface(
        "RuntimeBridgeHandle",
        TypeDeclarationKind::Record {
            fields: vec![
                field("id", named("RuntimeBridgeId"), 0),
                field("stage", named("StageId"), 1),
                field(
                    "reload",
                    app("Option", vec![named("RuntimeBridgeReloadHandle")]),
                    2,
                ),
            ],
        },
    ));
    surfaces.push(type_surface(
        "RuntimeBridgeError",
        TypeDeclarationKind::Sum {
            constructors: RUNTIME_BRIDGE_ERROR_CONSTRUCTORS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("RuntimeBridgeError::{variant}"),
                    )
                })
                .collect(),
        },
    ));
    surfaces.extend(
        RUNTIME_BRIDGE_ERROR_CONSTRUCTORS
            .iter()
            .enumerate()
            .map(|(tag, variant)| runtime_bridge_error_constructor_surface(variant, tag as u32)),
    );
    surfaces.push(type_surface(
        "CapabilityRequirement",
        TypeDeclarationKind::Record {
            fields: vec![
                field("id", named("CapabilityId"), 0),
                field("stage", named("StageRequirement"), 1),
                field("declared_effects", app("Set", vec![named("EffectTag")]), 2),
                field("source_span", named("SourceSpan"), 3),
            ],
        },
    ));
    surfaces.push(type_surface(
        "CapabilityRequirementSet",
        TypeDeclarationKind::Record {
            fields: vec![
                field(
                    "requirements",
                    app("List", vec![named("CapabilityRequirement")]),
                    0,
                ),
                field("manifest_path", app("Option", vec![named("Path")]), 1),
            ],
        },
    ));
    surfaces.push(type_surface(
        "StageRequirement",
        TypeDeclarationKind::Sum {
            constructors: CANONICAL_STAGE_REQUIREMENT_CONSTRUCTORS
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    ));
    surfaces.extend(
        CONSTRUCTORS
            .iter()
            .map(|(path, tag)| constructor_surface(path, *tag)),
    );
    surfaces.push(type_surface(
        "CapabilityHandle",
        TypeDeclarationKind::Sum {
            constructors: CAPABILITY_HANDLE_CONSTRUCTORS
                .iter()
                .map(|(variant, _)| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("CapabilityHandle::{variant}"),
                    )
                })
                .collect(),
        },
    ));
    surfaces.extend(CAPABILITY_HANDLE_CONSTRUCTORS.iter().enumerate().map(
        |(tag, (variant, payload))| {
            typed_constructor_surface(
                "CapabilityHandle",
                variant,
                tag as u32,
                vec![named(payload)],
            )
        },
    ));
    surfaces.push(type_surface(
        "CapabilityError",
        TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("CapabilityErrorKind"), 0),
                field(
                    "capability_id",
                    app("Option", vec![named("CapabilityId")]),
                    1,
                ),
                field(
                    "required_stage",
                    app("Option", vec![named("StageRequirement")]),
                    2,
                ),
                field("actual_stage", app("Option", vec![named("StageId")]), 3),
                field(
                    "capability_metadata",
                    app("Option", vec![named("CapabilityDescriptor")]),
                    4,
                ),
                field("message", app("Option", vec![named("Str")]), 5),
            ],
        },
    ));
    surfaces.push(type_surface(
        "CapabilityDescriptor",
        TypeDeclarationKind::Record {
            fields: vec![
                field("id", named("CapabilityId"), 0),
                field("stage", named("StageId"), 1),
                field("effect_scope", app("Set", vec![named("EffectTag")]), 2),
                field("provider", named("CapabilityProvider"), 3),
                field("manifest_path", app("Option", vec![named("Path")]), 4),
                field(
                    "last_verified_at",
                    app("Option", vec![named("Timestamp")]),
                    5,
                ),
            ],
        },
    ));
    surfaces.push(type_surface(
        "CapabilityProvider",
        TypeDeclarationKind::Sum {
            constructors: CAPABILITY_PROVIDER_CONSTRUCTORS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("CapabilityProvider::{variant}"),
                    )
                })
                .collect(),
        },
    ));
    surfaces.extend(
        CAPABILITY_PROVIDER_CONSTRUCTORS
            .iter()
            .enumerate()
            .map(|(tag, variant)| capability_provider_constructor_surface(variant, tag as u32)),
    );
    surfaces.push(type_surface(
        "CapabilityErrorKind",
        TypeDeclarationKind::Sum {
            constructors: CAPABILITY_ERROR_KIND_CONSTRUCTORS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("CapabilityErrorKind::{variant}"),
                    )
                })
                .collect(),
        },
    ));
    surfaces.extend(
        CAPABILITY_ERROR_KIND_CONSTRUCTORS
            .iter()
            .enumerate()
            .map(|(tag, variant)| {
                typed_constructor_surface("CapabilityErrorKind", variant, tag as u32, Vec::new())
            }),
    );
    surfaces.push(type_surface(
        "CapabilityCheckError",
        TypeDeclarationKind::Record {
            fields: vec![
                field("id", named("CapabilityId"), 0),
                field("kind", named("CapabilityCheckErrorKind"), 1),
                field("required_stage", app("Option", vec![named("StageId")]), 2),
                field("actual_stage", app("Option", vec![named("StageId")]), 3),
                field("target", named("Str"), 4),
            ],
        },
    ));
    surfaces.push(type_surface(
        "CapabilityCheckErrorKind",
        TypeDeclarationKind::Sum {
            constructors: CAPABILITY_CHECK_ERROR_KIND_CONSTRUCTORS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("CapabilityCheckErrorKind::{variant}"),
                    )
                })
                .collect(),
        },
    ));
    surfaces.extend(
        CAPABILITY_CHECK_ERROR_KIND_CONSTRUCTORS
            .iter()
            .enumerate()
            .map(|(tag, variant)| {
                typed_constructor_surface(
                    "CapabilityCheckErrorKind",
                    variant,
                    tag as u32,
                    Vec::new(),
                )
            }),
    );
    surfaces.push(type_surface(
        "CapabilityStatus",
        TypeDeclarationKind::Sum {
            constructors: CAPABILITY_STATUS_CONSTRUCTORS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("CapabilityStatus::{variant}"),
                    )
                })
                .collect(),
        },
    ));
    surfaces.extend(
        CAPABILITY_STATUS_CONSTRUCTORS
            .iter()
            .enumerate()
            .map(|(tag, variant)| {
                typed_constructor_surface("CapabilityStatus", variant, tag as u32, Vec::new())
            }),
    );
    surfaces.push(type_surface(
        "CapabilityStatusDetail",
        TypeDeclarationKind::Record {
            fields: vec![
                field("error", app("Option", vec![named("AvailabilityError")]), 0),
                field("id", named("CapabilityId"), 1),
                field("status", named("CapabilityStatus"), 2),
                field("target", named("Str"), 3),
            ],
        },
    ));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = VALUES
        .iter()
        .map(|path| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(
        surfaces
            .iter()
            .filter(|surface| surface.category != StdlibCategory::Value)
            .map(declaration_frontend),
    );
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let execution = VALUES.iter().map(|path| execution(path)).collect();
    let artifact_abis = CUSTOM
        .iter()
        .filter(|(path, _, _)| *path != "std.system.runtime.platform_info")
        .map(|(path, _, symbol)| abi(path, symbol))
        .chain(REALTIME.iter().map(|(path, symbol)| abi(path, symbol)))
        .chain(std::iter::once(abi(
            "std.system.runtime.runtime_capabilities",
            "reml_std_system_runtime_capabilities",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.target_capabilities",
            "reml_std_system_runtime_target_capabilities",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.capability_name",
            "reml_std_system_runtime_capability_name",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.describe",
            "reml_std_system_runtime_describe_v1",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.check_capability",
            "reml_std_system_runtime_check_capability_v1",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.has_target_capability",
            "reml_std_system_runtime_has_target_capability",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.platform_capabilities",
            "reml_std_system_runtime_platform_capabilities",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.platform_features",
            "reml_std_system_runtime_platform_features",
        )))
        .chain(std::iter::once(abi(
            "std.system.runtime.platform_variant",
            "reml_std_system_runtime_platform_variant",
        )))
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn add_realtime_declarations(surfaces: &mut Vec<SurfaceCatalogEntry>) {
    let constructor = |variant: &str| format!("RealTimeErrorKind::{variant}");
    let mut declarations = vec![
        type_surface(
            "TimerHandle",
            TypeDeclarationKind::Alias {
                target: named("UInt64"),
            },
        ),
        type_surface(
            "TimerHandler",
            TypeDeclarationKind::Alias {
                target: realtime_handler_type(),
            },
        ),
        type_surface(
            "TimerEvent",
            TypeDeclarationKind::Record {
                fields: vec![
                    field("fired_at", named("Instant"), 0),
                    field("scheduled", named("Instant"), 1),
                    field("timer_handle", named("TimerHandle"), 2),
                ],
            },
        ),
        type_surface(
            "RealTimeError",
            TypeDeclarationKind::Record {
                fields: vec![
                    field("kind", named("RealTimeErrorKind"), 0),
                    field("message", named("Str"), 1),
                ],
            },
        ),
        type_surface(
            "RealTimeErrorKind",
            TypeDeclarationKind::Sum {
                constructors: REALTIME_ERRORS
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &constructor(variant),
                        )
                    })
                    .collect(),
            },
        ),
    ];
    declarations.extend(REALTIME_ERRORS.iter().enumerate().map(|(tag, variant)| {
        typed_constructor_surface("RealTimeErrorKind", variant, tag as u32, Vec::new())
    }));
    let policy = "RealTimeSchedulingPolicy";
    let scope_error = "RealTimeScopeError";
    let mut policies = vec![
        typed_constructor_surface(
            policy,
            "Normal",
            crate::realtime_plugin::SCHED_NORMAL,
            Vec::new(),
        ),
        typed_constructor_surface(
            policy,
            "Fifo",
            crate::realtime_plugin::SCHED_FIFO,
            Vec::new(),
        ),
        typed_constructor_surface(
            policy,
            "RoundRobin",
            crate::realtime_plugin::SCHED_ROUND_ROBIN,
            Vec::new(),
        ),
    ];
    let mut failures = vec![
        typed_constructor_surface(scope_error, "Setup", 0, vec![named("RealTimeError")]),
        typed_constructor_surface(scope_error, "Body", 1, vec![TypeExpr::variable("E")]),
        typed_constructor_surface(scope_error, "Restore", 2, vec![named("RealTimeError")]),
        typed_constructor_surface(
            scope_error,
            "BodyAndRestore",
            3,
            vec![TypeExpr::variable("E"), named("RealTimeError")],
        ),
    ];
    declarations.push(type_surface(
        policy,
        TypeDeclarationKind::Sum {
            constructors: policies.iter().map(|entry| entry.key.clone()).collect(),
        },
    ));
    let mut scope = type_surface(
        scope_error,
        TypeDeclarationKind::Sum {
            constructors: failures.iter().map(|entry| entry.key.clone()).collect(),
        },
    );
    let SurfaceDeclaration::Type(declaration) = &mut scope.declaration else {
        unreachable!("scheduler scope error is a type");
    };
    declaration.type_parameters.push(TypeParameter {
        name: "E".into(),
        constraints: Vec::new(),
    });
    declarations.push(scope);
    declarations.append(&mut policies);
    declarations.append(&mut failures);
    for entry in &mut declarations {
        entry.namespace = "std.system.runtime.realtime".into();
        entry.specification_owner = "libraries/plugins/realtime/reference.md".into();
    }
    surfaces.extend(declarations);
}

fn realtime_handler_type() -> TypeExpr {
    TypeExpr::Function {
        parameters: vec![named("TimerEvent")],
        result: Box::new(TypeExpr::primitive(PrimitiveType::Unit)),
        effects: EffectSet::default(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("runtime path").0.into(),
        catalog_family: "system".into(),
        subfamily: Some("runtime".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn type_surface(path: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.system.runtime".into(),
        catalog_family: "system".into(),
        subfamily: Some("runtime".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn constructor_surface(path: &str, tag: u32) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: "StageRequirement".into(),
        catalog_family: "system".into(),
        subfamily: Some("runtime".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "StageRequirement"),
            parameters: vec![named("StageId")],
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn typed_constructor_surface(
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
        stability: Stability::Stable,
        namespace: format!("std.system.runtime.{owner}"),
        catalog_family: "system".into(),
        subfamily: Some("runtime".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn capability_provider_constructor_surface(variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let parameters = match variant {
        "Plugin" | "ExternalBridge" => vec![named("Str"), app("Option", vec![named("Str")])],
        "RuntimeComponent" => vec![named("Str")],
        _ => Vec::new(),
    };
    let path = format!("CapabilityProvider::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: "std.system.runtime.CapabilityProvider".into(),
        catalog_family: "system".into(),
        subfamily: Some("runtime".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "CapabilityProvider"),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn runtime_bridge_error_constructor_surface(variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let parameters = match variant {
        "RegistryUnavailable" => Vec::new(),
        "AlreadyRegistered" | "NotFound" | "ReloadUnsupported" => {
            vec![named("RuntimeBridgeId")]
        }
        "CapabilityViolation" => vec![
            named("RuntimeBridgeId"),
            named("CapabilityId"),
            named("StageRequirement"),
            app("Option", vec![named("StageId")]),
            named("Str"),
            named("Str"),
        ],
        "TargetMismatch" => vec![named("RuntimeBridgeId"), named("Str"), named("Str")],
        "StageViolation" => vec![
            named("RuntimeBridgeId"),
            named("StageRequirement"),
            named("StageId"),
        ],
        "ReloadFailure" => vec![named("RuntimeBridgeId"), app("Option", vec![named("Str")])],
        _ => unreachable!("checked RuntimeBridgeError variant"),
    };
    let path = format!("RuntimeBridgeError::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: "std.system.runtime.RuntimeBridgeError".into(),
        catalog_family: "system".into(),
        subfamily: Some("runtime".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "RuntimeBridgeError"),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}
fn app(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments,
    }
}
fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics { surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path), signature: capability_query_signature(path).or_else(|| realtime_signature(path)),
        binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.system.runtime-family-schemes-v1:{path}")) },
        registration_phase: RegistrationPhase::DependentValue, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_system_runtime".into() }
}

fn realtime_signature(path: &str) -> Option<Signature> {
    if path == WITH_SCHEDULER {
        return Some(Signature {
            id: format!("{}-v1", path.replace('.', "-")),
            type_parameters: ["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            parameters: vec![
                Parameter {
                    name: "policy".into(),
                    ty: named("RealTimeSchedulingPolicy"),
                },
                Parameter {
                    name: "priority".into(),
                    ty: named("Int32"),
                },
                Parameter {
                    name: "body".into(),
                    ty: TypeExpr::Function {
                        parameters: Vec::new(),
                        result: Box::new(app(
                            "Result",
                            vec![TypeExpr::variable("T"), TypeExpr::variable("E")],
                        )),
                        effects: EffectSet::default(),
                    },
                },
            ],
            result: app(
                "Result",
                vec![
                    TypeExpr::variable("T"),
                    app("RealTimeScopeError", vec![TypeExpr::variable("E")]),
                ],
            ),
            effects: EffectSet {
                effects: vec!["realtime".into(), "thread".into()],
                open_row: None,
            },
            ownership: OwnershipContract {
                parameters: vec![Ownership::Borrowed; 3],
                result: Ownership::Owned,
            },
        });
    }
    let duration = || ("duration", named("Duration"));
    let (parameters, result) = match path {
        "std.system.runtime.realtime.sleep_precise" => (vec![duration()], named("Duration")),
        "std.system.runtime.realtime.create_timer" => (
            vec![duration(), ("callback", realtime_handler_type())],
            named("TimerHandle"),
        ),
        "std.system.runtime.realtime.cancel_timer"
        | "std.system.runtime.realtime.wait_timer"
        | "std.system.runtime.realtime.release_timer" => (
            vec![("handle", named("TimerHandle"))],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        _ => return None,
    };
    let ownership = vec![Ownership::Borrowed; parameters.len()];
    let mut effects = vec!["io.timer".into(), "realtime".into()];
    if matches!(
        path,
        "std.system.runtime.realtime.sleep_precise"
            | "std.system.runtime.realtime.wait_timer"
            | "std.system.runtime.realtime.release_timer"
    ) {
        effects.push("io.blocking".into());
    }
    Some(Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: app("Result", vec![result, named("RealTimeError")]),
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

fn capability_query_signature(path: &str) -> Option<Signature> {
    let id = ("id", named("CapabilityId"));
    let (parameters, result) = match path {
        "std.system.runtime.describe" => {
            (vec![id], app("Option", vec![named("CapabilityDescriptor")]))
        }
        "std.system.runtime.check_capability" => (
            vec![
                id,
                ("required_stage", named("StageId")),
                ("target", named("Str")),
            ],
            app(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("CapabilityCheckError"),
                ],
            ),
        ),
        _ => return None,
    };
    let ownership = vec![Ownership::Borrowed; parameters.len()];
    Some(Signature {
        id: format!("{}-v1", path.replace('.', "-")),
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
            effects: vec!["runtime".into()],
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    })
}

fn declaration_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let (registration_phase, depends_on) = match &surface.declaration {
        SurfaceDeclaration::Constructor(declaration) => (
            RegistrationPhase::Constructor,
            vec![RegistrationDependency::Surface {
                key: declaration.owner_type.clone(),
            }],
        ),
        _ => (RegistrationPhase::StdlibType, Vec::new()),
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase,
        depends_on,
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let custom = CUSTOM.iter().find(|(candidate, _, _)| candidate == &path);
    let route = if path.starts_with("std.system.runtime.realtime.")
        || matches!(
            path,
            "std.system.runtime.runtime_capabilities"
                | "std.system.runtime.check_capability"
                | "std.system.runtime.describe"
                | "std.system.runtime.target_capabilities"
                | "std.system.runtime.capability_name"
                | "std.system.runtime.has_target_capability"
                | "std.system.runtime.platform_capabilities"
                | "std.system.runtime.platform_features"
                | "std.system.runtime.platform_variant"
        ) {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else if let Some((_, hook, _)) = custom {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId((*hook).into()),
            abi_keys: if path == "std.system.runtime.platform_info" {
                // The canonical `std.platform.system.env.platform_info` owns the ABI.
                // The system alias owns only lowering and does not redeclare the symbol.
                Vec::new()
            } else {
                vec![AbiKey::new(format!("abi:value:{path}"))]
            },
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: "current LLVM/native routeを確認できない".into(),
            owner: "SIC2-W9-system-runtime-FG3".into(),
            reopen_condition: "typed loweringまたはexact providerが追加される".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: availability(path),
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                "runtime/src/runtime".into(),
                "runtime/src/runtime_bridge_abi.rs".into(),
            ],
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-runtime-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/codegen.rs".into(),
    }
}

fn availability(path: &str) -> AvailabilityContract {
    let realtime = path.starts_with("std.system.runtime.realtime.");
    let supported = realtime
        || CUSTOM.iter().any(|(candidate, _, _)| candidate == &path)
        || matches!(
            path,
            "std.system.runtime.runtime_capabilities"
                | "std.system.runtime.check_capability"
                | "std.system.runtime.describe"
                | "std.system.runtime.target_capabilities"
                | "std.system.runtime.capability_name"
                | "std.system.runtime.has_target_capability"
                | "std.system.runtime.platform_capabilities"
                | "std.system.runtime.platform_features"
                | "std.system.runtime.platform_variant"
        );
    let ev = |status| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current typed route/providerを確認".into()
        } else {
            "current route未確認".into()
        },
        owner: "SIC2-W9-system-runtime-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| "runtime".into())
            .into_iter()
            .collect(),
        reopen_condition: "route/provider evidenceが変化する".into(),
    };
    let status = if supported {
        Availability::Supported
    } else {
        Availability::Unsupported
    };
    AvailabilityContract {
        engines: vec![
            EngineAvailability {
                engine: Engine::Frontend,
                availability: ev(Availability::Supported),
            },
            EngineAvailability {
                engine: Engine::LlvmAot,
                availability: ev(status),
            },
            EngineAvailability {
                engine: Engine::DirectRuntime,
                availability: ev(status),
            },
        ],
        targets: (if realtime {
            &[
                "aarch64-macos",
                "aarch64-unknown-linux-gnu",
                "x86_64-unknown-linux-gnu",
            ][..]
        } else {
            &["native"][..]
        })
        .iter()
        .map(|target| TargetAvailability {
            target: (*target).into(),
            availability: ev(status),
        })
        .collect(),
        required_features: Vec::new(),
    }
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let ptr = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let arity = match path {
        "std.system.runtime.runtime_capabilities"
        | "std.system.runtime.target_capabilities"
        | "std.system.runtime.platform_capabilities"
        | "std.system.runtime.platform_features"
        | "std.system.runtime.platform_info"
        | "std.system.runtime.platform_variant" => 0,
        "std.system.runtime.plugin.invoke" | WITH_SCHEDULER => 3,
        "std.system.runtime.realtime.create_timer" => 2,
        "std.system.runtime.check_capability" => 3,
        "std.system.runtime.execution_scope" => 5,
        "std.system.runtime.verify_capability_stage" => 2,
        _ => 1,
    };
    let mut parameters = (0..arity)
        .map(|index| ptr(&format!("arg{index}")))
        .collect::<Vec<_>>();
    if path == WITH_SCHEDULER {
        parameters[1] = AbiParameter {
            name: "priority".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::I32,
            },
            ownership: Ownership::Copy,
        };
    }
    if path == "std.system.runtime.check_capability" {
        parameters.push(AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        });
    }
    let (result, ownership) = if matches!(
        path,
        "std.system.runtime.has_capability" | "std.system.runtime.has_target_capability"
    ) {
        (
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        )
    } else {
        (
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        )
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
            result,
            result_ownership: ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-system-runtime-v1".into(),
            source_owner: "runtime".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/runtime".into(),
        native_owner: "runtime".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_runtime_contract_classifies_runtime_and_realtime_routes() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 123);
        assert_eq!(contract.execution.len(), 28);
        assert_eq!(contract.artifact_abis.len(), 24);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            10
        );
        let capability_name = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.system.runtime.capability_name")
            .expect("capability_name route");
        assert!(matches!(
            capability_name.route,
            ExecutionRouteV3::DirectNative { .. }
        ));
        let abi = contract
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.system.runtime.capability_name")
            .expect("capability_name ABI");
        assert_eq!(
            abi.providers[0].symbol,
            "reml_std_system_runtime_capability_name"
        );
    }

    #[test]
    fn plugin_invoke_canonical_path_has_no_aliases() {
        let contract = catalog_contract();
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "std.system.runtime.plugin.invoke")
            .expect("plugin.invoke canonical surface");
        assert!(surface.aliases.is_empty());
    }
}
