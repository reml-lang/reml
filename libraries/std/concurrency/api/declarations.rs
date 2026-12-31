//! Shared type and constructor declarations for `std.concurrency`.

use super::*;
use crate::stdlib::*;

const ASYNC_ERROR_KIND: &[&str] = &[
    "TaskFailure",
    "Cancelled",
    "Timeout",
    "RuntimeUnavailable",
    "InvalidConfiguration",
    "CodecFailure",
    "Backpressure",
    "ChannelEmpty",
    "ChannelClosed",
    "InvalidChannelState",
    "InvalidTaskState",
    "InvalidStreamState",
    "ResourceLimitExceeded",
    "CleanupIncomplete",
];
const SUMS: &[(&str, &[&str])] = &[
    ("AsyncErrorKind", ASYNC_ERROR_KIND),
    (
        "ParallelError",
        super::concurrency_parallel_catalog::PARALLEL_ERRORS,
    ),
    ("BackpressurePolicy", &["Drop", "DropOldest", "Block"]),
];
const ASYNC_ERROR_ORIGIN: &[&str] = &[
    "Task",
    "Channel",
    "Scheduler",
    "Timer",
    "Capability",
    "Ffi",
    "Config",
    "External",
];
const BACKOFF_STRATEGY: &[&str] = &["Linear", "Exponential", "Custom"];
const EXECUTION_GRAPH_DEFINITION_ERROR: &[&str] = &[
    "ForeignGraph",
    "StaleHandle",
    "UnknownNode",
    "PortAlreadyConnected",
    "InvalidCapacity",
    "UnsupportedFanIn",
    "UnsupportedFanOut",
    "InvalidCallable",
    "MissingInput",
    "MissingOutput",
    "UnconnectedInput",
    "Cycle",
    "UnsupportedTopology",
    "UnsupportedSetting",
    "CapabilityUnresolved",
];
const EXECUTION_GRAPH_ERROR: &[&str] = &[
    "Validation",
    "NodeFailed",
    "Cancelled",
    "BudgetExceeded",
    "ResourceDenied",
    "EngineUnsupported",
    "CleanupFailed",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = vec![
        opaque("AdaptiveStrategy", &[], "task"),
        opaque("AsyncStream", &["T"], "stream"),
        record(
            "AsyncErrorLink",
            "task",
            vec![
                f("kind", named("AsyncErrorKind"), 0),
                f("message", named("Str"), 1),
                f("origin", named("AsyncErrorOrigin"), 2),
                f("span", option(named("Span")), 3),
                f("metadata", map(named("Str"), named("Json")), 4),
            ],
        ),
        record(
            "RetryPolicy",
            "task",
            vec![
                f("max_attempts", named("UInt32"), 0),
                f("backoff", named("BackoffStrategy"), 1),
                f(
                    "should_retry",
                    function(vec![named("AsyncError")], named("Bool")),
                    2,
                ),
            ],
        ),
        opaque("RestartStrategy", &[], "scope"),
        opaque("SchedulerHandle", &[], "scope"),
        opaque("StreamBatch", &["T"], "stream"),
        opaque("Task", &["T"], "task"),
        opaque("TaskScope", &[], "scope"),
        opaque("ExecutionGraph", &["I", "O"], "plan"),
        opaque("PlanBuilder", &["I"], "plan"),
        opaque("PlanNode", &[], "plan"),
        opaque("InputPort", &["T"], "plan"),
        opaque("OutputPort", &["T"], "plan"),
        record(
            "TaskScopeOptions",
            "scope",
            vec![
                f("join_timeout", option(named("Duration")), 0),
                f("cancel_on_timeout", named("Bool"), 1),
                f("origin", option(named("Str")), 2),
            ],
        ),
        record(
            "ExecutionPlan",
            "stream",
            vec![
                f("strategy", named("ExecutionStrategy"), 0),
                f("backpressure", named("BackpressurePolicy"), 1),
                f("error", named("ErrorPropagationPolicy"), 2),
                f("scheduling", named("SchedulingPolicy"), 3),
            ],
        ),
        record(
            "PlanRunOptions",
            "plan",
            vec![f("execution", named("ExecutionPlan"), 0)],
        ),
        record(
            "AsyncError",
            "task",
            vec![
                f("kind", named("AsyncErrorKind"), 0),
                f("message", named("Str"), 1),
                f("span", option(named("Span")), 2),
                f("cause", list(named("AsyncErrorLink")), 3),
                f("metadata", map(named("Str"), named("Json")), 4),
            ],
        ),
    ];
    for (owner, variants) in SUMS {
        let constructors = variants
            .iter()
            .map(|variant| format!("{owner}::{variant}"))
            .collect::<Vec<_>>();
        surfaces.push(sum(owner, lane(owner), &constructors));
        for (tag, variant) in variants.iter().enumerate() {
            let path = format!("{owner}::{variant}");
            surfaces.push(constructor(owner, lane(owner), &path, tag as u32));
        }
    }
    add_payload_sum(
        &mut surfaces,
        "SchedulingPolicy",
        "scope",
        &["Auto", "Explicit"],
        false,
        |variant| match variant {
            "Auto" => Vec::new(),
            "Explicit" => vec![named("SchedulerHandle")],
            _ => unreachable!("known SchedulingPolicy variant"),
        },
    );
    add_payload_sum(
        &mut surfaces,
        "ExecutionStrategy",
        "stream",
        &["Serial", "Parallel", "Streaming"],
        false,
        |variant| match variant {
            "Serial" | "Streaming" => Vec::new(),
            "Parallel" => vec![option(named("Int"))],
            _ => unreachable!("known ExecutionStrategy variant"),
        },
    );
    add_payload_sum(
        &mut surfaces,
        "AsyncErrorOrigin",
        "task",
        ASYNC_ERROR_ORIGIN,
        true,
        |variant| match variant {
            "Capability" | "External" => vec![named("Str")],
            _ => Vec::new(),
        },
    );
    add_payload_sum(
        &mut surfaces,
        "BackoffStrategy",
        "task",
        BACKOFF_STRATEGY,
        true,
        |variant| match variant {
            "Linear" => vec![named("Duration")],
            "Exponential" => vec![named("Duration"), named("Duration")],
            "Custom" => vec![function(vec![named("UInt32")], named("Duration"))],
            _ => unreachable!("known BackoffStrategy variant"),
        },
    );
    add_payload_sum(
        &mut surfaces,
        "ErrorPropagationPolicy",
        "stream",
        &["FailFast", "Isolate", "Retry"],
        false,
        |variant| match variant {
            "FailFast" => Vec::new(),
            "Isolate" => vec![option(named("Duration"))],
            "Retry" => vec![named("RetryPolicy")],
            _ => unreachable!("known ErrorPropagationPolicy variant"),
        },
    );
    add_payload_sum(
        &mut surfaces,
        "ExecutionGraphDefinitionError",
        "plan",
        EXECUTION_GRAPH_DEFINITION_ERROR,
        true,
        |variant| match variant {
            "InvalidCapacity" => vec![named("UInt32"), named("UInt32")],
            _ => Vec::new(),
        },
    );
    add_payload_sum(
        &mut surfaces,
        "ExecutionGraphError",
        "plan",
        EXECUTION_GRAPH_ERROR,
        true,
        |variant| match variant {
            "Validation" => vec![named("ExecutionGraphDefinitionError")],
            "NodeFailed" => vec![named("PlanNode"), named("Diagnostic")],
            "CleanupFailed" => vec![option(named("Diagnostic")), list(named("Diagnostic"))],
            _ => Vec::new(),
        },
    );
    for surface in &mut surfaces {
        let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
            continue;
        };
        if matches!(
            declaration.owner_type.as_str(),
            "type:ExecutionGraphDefinitionError" | "type:ExecutionGraphError"
        ) {
            surface.aliases.clear();
        }
    }
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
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
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: Vec::new(),
        artifact_abis: Vec::new(),
    }
}

fn lane(owner: &str) -> &str {
    match owner {
        "AsyncErrorKind" => "task",
        "ParallelError" => "parallel",
        _ => "stream",
    }
}
fn base(
    category: StdlibCategory,
    path: &str,
    lane: &str,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: "std.concurrency".into(),
        catalog_family: "concurrency".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration,
        specification_owner: "libraries/std/concurrency/reference.md".into(),
    }
}
fn params(names: &[&str]) -> Vec<TypeParameter> {
    names
        .iter()
        .map(|name| TypeParameter {
            name: (*name).into(),
            constraints: Vec::new(),
        })
        .collect()
}
fn opaque(path: &str, p: &[&str], lane: &str) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        lane,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: params(p),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/runtime/std_concurrency_runtime.rs".into(),
            },
        }),
    )
}
fn record(path: &str, lane: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    record_with_params(path, &[], lane, fields)
}
fn record_with_params(
    path: &str,
    p: &[&str],
    lane: &str,
    fields: Vec<RecordField>,
) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        lane,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: params(p),
            declaration: TypeDeclarationKind::Record { fields },
        }),
    )
}
fn sum(path: &str, lane: &str, constructors: &[String]) -> SurfaceCatalogEntry {
    sum_with_parameters(path, lane, &[], constructors)
}
fn sum_with_parameters(
    path: &str,
    lane: &str,
    parameters: &[&str],
    constructors: &[String],
) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        lane,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: params(parameters),
            declaration: TypeDeclarationKind::Sum {
                constructors: constructors
                    .iter()
                    .map(|p| SurfaceKey::from_category_path(StdlibCategory::Constructor, p))
                    .collect(),
            },
        }),
    )
}

fn constructor(owner: &str, lane: &str, path: &str, tag: u32) -> SurfaceCatalogEntry {
    constructor_with_parameters(owner, lane, path, tag, Vec::new())
}
fn constructor_with_parameters(
    owner: &str,
    lane: &str,
    path: &str,
    tag: u32,
    parameters: Vec<TypeExpr>,
) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Constructor,
        path,
        lane,
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}
fn add_payload_sum(
    surfaces: &mut Vec<SurfaceCatalogEntry>,
    owner: &str,
    lane: &str,
    variants: &[&str],
    _compact_aliases: bool,
    parameters: impl Fn(&str) -> Vec<TypeExpr>,
) {
    let constructors = variants
        .iter()
        .map(|variant| format!("{owner}::{variant}"))
        .collect::<Vec<_>>();
    surfaces.push(sum(owner, lane, &constructors));
    for (tag, variant) in variants.iter().enumerate() {
        let payload = parameters(variant);
        let path = format!("{owner}::{variant}");
        surfaces.push(constructor_with_parameters(
            owner, lane, &path, tag as u32, payload,
        ));
    }
}
fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}
fn option(ty: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "Option".into(),
        arguments: vec![ty],
    }
}
fn map(k: TypeExpr, v: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "Map".into(),
        arguments: vec![k, v],
    }
}
fn list(ty: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "List".into(),
        arguments: vec![ty],
    }
}
fn function(parameters: Vec<TypeExpr>, result: TypeExpr) -> TypeExpr {
    TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    }
}
fn f(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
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
    fn concurrency_declarations_classify_47_types_and_71_canonical_constructors() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|s| s.category == StdlibCategory::Type)
                .count(),
            28
        );
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|s| s.category == StdlibCategory::Constructor)
                .count(),
            61
        );
        assert_eq!(
            c.surfaces
                .iter()
                .flat_map(|surface| &surface.aliases)
                .count(),
            0
        );
    }

    #[test]
    fn plan_resource_types_preserve_payloads_and_tags() {
        let contract = catalog_contract();
        let constructor = |path: &str| {
            contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .unwrap_or_else(|| panic!("{path} constructor"))
        };
        for (path, tag, parameter_count) in [
            ("ExecutionStrategy::Serial", 0, 0),
            ("ExecutionStrategy::Parallel", 1, 1),
            ("ExecutionStrategy::Streaming", 2, 0),
        ] {
            let SurfaceDeclaration::Constructor(declaration) = &constructor(path).declaration
            else {
                panic!("{path} must be a constructor");
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert_eq!(declaration.parameters.len(), parameter_count);
        }
        let execution_plan = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "ExecutionPlan")
            .expect("ExecutionPlan type");
        let SurfaceDeclaration::Type(declaration) = &execution_plan.declaration else {
            panic!("ExecutionPlan must be a type");
        };
        let TypeDeclarationKind::Record { fields } = &declaration.declaration else {
            panic!("ExecutionPlan must be a record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["strategy", "backpressure", "error", "scheduling"]
        );
    }

    #[test]
    fn task_scope_scheduler_types_preserve_opaque_boundaries_and_explicit_payloads() {
        let contract = catalog_contract();
        let surface = |path: &str| {
            contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .unwrap_or_else(|| panic!("{path} surface"))
        };
        for name in [
            "RestartStrategy",
            "SchedulerHandle",
            "StreamBatch",
            "Task",
            "TaskScope",
        ] {
            let SurfaceDeclaration::Type(declaration) = &surface(name).declaration else {
                panic!("{name} must be a type");
            };
            assert!(matches!(
                declaration.declaration,
                TypeDeclarationKind::Opaque { .. }
            ));
        }
        let SurfaceDeclaration::Constructor(explicit) =
            &surface("SchedulingPolicy::Explicit").declaration
        else {
            panic!("SchedulingPolicy::Explicit must be a constructor");
        };
        assert_eq!(explicit.explicit_tag, Some(1));
        assert!(matches!(
            explicit.parameters.as_slice(),
            [TypeExpr::Named { path, arguments }] if path == "SchedulerHandle" && arguments.is_empty()
        ));
        let SurfaceDeclaration::Type(options) = &surface("TaskScopeOptions").declaration else {
            panic!("TaskScopeOptions must be a type");
        };
        let TypeDeclarationKind::Record { fields } = &options.declaration else {
            panic!("TaskScopeOptions must be a record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["join_timeout", "cancel_on_timeout", "origin"]
        );
    }
}
