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
    "ActorStopped",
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
    "Actor",
    "Scheduler",
    "Timer",
    "Capability",
    "Ffi",
    "Config",
    "External",
];
const BACKOFF_STRATEGY: &[&str] = &["Linear", "Exponential", "Custom"];
const RESOURCE_LIMIT_ERROR: &[&str] = &[
    "ZeroOrNegative",
    "PercentageOutOfRange",
    "MissingBaseline",
    "ExceedsPhysicalMemory",
    "SchedulingOverflow",
];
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
        opaque("ActorContext", &[], "actor"),
        opaque("ActorRef", &["T"], "actor"),
        opaque("ReplyTo", &["Reply"], "actor"),
        opaque("ActorSystem", &[], "actor"),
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
        opaque("ChannelMetricsHandle", &[], "actor"),
        opaque("CpuQuota", &[], "resource"),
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
        opaque("Future", &["T"], "task"),
        opaque("MemoryLimit", &[], "resource"),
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
        opaque("DslSender", &["T"], "actor"),
        opaque("DslReceiver", &["T"], "actor"),
        alias_with_params("Codec", &["S", "R"], "actor", named("Str")),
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
        alias("ExecutionPlanDigest", "stream", named("ExecutionPlan")),
        record(
            "ResourceLimitSet",
            "resource",
            vec![
                f("memory", option(named("MemoryLimit")), 0),
                f("cpu", option(named("CpuQuota")), 1),
                f("annotations", map(named("Str"), named("Json")), 2),
            ],
        ),
        record(
            "PlanRunOptions",
            "plan",
            vec![
                f("execution", named("ExecutionPlan"), 0),
                f("resources", named("ResourceLimitSet"), 1),
            ],
        ),
        record(
            "MemoryLimitResolved",
            "resource",
            vec![
                f("declaration", named("MemoryLimit"), 0),
                f("hard_bytes", named("Int"), 1),
                f("soft_bytes", option(named("Int")), 2),
            ],
        ),
        record(
            "CpuQuotaNormalized",
            "resource",
            vec![
                f("declaration", named("CpuQuota"), 0),
                f("scheduler_slots", named("Int"), 1),
                f("share", named("Float"), 2),
            ],
        ),
        alias("ChannelId", "actor", named("Str")),
        record(
            "ChannelMetricOptions",
            "actor",
            vec![
                f("collect_dropped_messages", named("Bool"), 0),
                f("collect_producer_latency", named("Bool"), 1),
                f("collect_consumer_latency", named("Bool"), 2),
                f("collect_throughput", named("Bool"), 3),
            ],
        ),
        record(
            "ChannelMetricsSample",
            "actor",
            vec![
                f("queue_depth", named("Int"), 0),
                f("dropped_messages", measurement("Int"), 1),
                f("producer_latency_p95", measurement("Duration"), 2),
                f("consumer_latency_p95", measurement("Duration"), 3),
                f("throughput_per_sec", measurement("Float"), 4),
                f("observed_at", named("Timestamp"), 5),
            ],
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
    let measurement =
        ["Measured", "Disabled", "NoSamples"].map(|variant| format!("Measurement::{variant}"));
    surfaces.push(sum_with_parameters(
        "Measurement",
        "actor",
        &["T"],
        &measurement,
    ));
    for (path, tag, payload) in [
        (
            &measurement[0],
            crate::channel_metrics::MEASURED_TAG,
            vec![TypeExpr::variable("T")],
        ),
        (
            &measurement[1],
            crate::channel_metrics::DISABLED_TAG,
            Vec::new(),
        ),
        (
            &measurement[2],
            crate::channel_metrics::NO_SAMPLES_TAG,
            Vec::new(),
        ),
    ] {
        surfaces.push(constructor_with_parameters(
            "Measurement",
            "actor",
            path,
            tag as u32,
            payload,
        ));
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
        "ResourceLimitError",
        "resource",
        RESOURCE_LIMIT_ERROR,
        true,
        |variant| match variant {
            "ZeroOrNegative" | "MissingBaseline" => Vec::new(),
            "PercentageOutOfRange" => vec![named("Float"), named("Float")],
            "ExceedsPhysicalMemory" => vec![named("UInt64"), named("UInt64")],
            "SchedulingOverflow" => vec![named("UInt16"), named("UInt16")],
            _ => unreachable!("known ResourceLimitError variant"),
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
fn alias(path: &str, lane: &str, target: TypeExpr) -> SurfaceCatalogEntry {
    alias_with_params(path, &[], lane, target)
}
fn alias_with_params(path: &str, p: &[&str], lane: &str, target: TypeExpr) -> SurfaceCatalogEntry {
    base(
        StdlibCategory::Type,
        path,
        lane,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: params(p),
            declaration: TypeDeclarationKind::Alias { target },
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

fn measurement(value_type: &str) -> TypeExpr {
    TypeExpr::named("Measurement", vec![named(value_type)])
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
    fn concurrency_declarations_classify_48_types_and_71_canonical_constructors() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|s| s.category == StdlibCategory::Type)
                .count(),
            48
        );
        assert_eq!(
            c.surfaces
                .iter()
                .filter(|s| s.category == StdlibCategory::Constructor)
                .count(),
            71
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
            ("ResourceLimitError::ZeroOrNegative", 0, 0),
            ("ResourceLimitError::PercentageOutOfRange", 1, 2),
            ("ResourceLimitError::MissingBaseline", 2, 0),
            ("ResourceLimitError::ExceedsPhysicalMemory", 3, 2),
            ("ResourceLimitError::SchedulingOverflow", 4, 2),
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

    #[test]
    fn core_actor_types_are_stable_opaque_declarations_with_fixed_type_arity() {
        let contract = catalog_contract();
        for (name, parameter_count) in [("ActorContext", 0), ("ActorRef", 1), ("ActorSystem", 0)] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("actor core type declaration");
            assert_eq!(surface.category, StdlibCategory::Type);
            assert_eq!(surface.stability, Stability::Stable);
            assert_eq!(surface.subfamily.as_deref(), Some("actor"));
            let SurfaceDeclaration::Type(declaration) = &surface.declaration else {
                panic!("actor core declaration must be a type");
            };
            assert_eq!(declaration.type_parameters.len(), parameter_count);
            assert!(matches!(
                declaration.declaration,
                TypeDeclarationKind::Opaque { .. }
            ));
        }
    }

    #[test]
    fn channel_metrics_split_into_label_options_unique_handle_and_snapshot_types() {
        let contract = catalog_contract();
        let declaration = |name: &str| {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("channel metrics type declaration");
            assert_eq!(surface.stability, Stability::Stable);
            assert_eq!(surface.subfamily.as_deref(), Some("actor"));
            let SurfaceDeclaration::Type(declaration) = &surface.declaration else {
                panic!("channel metrics declaration must be a type");
            };
            declaration
        };

        assert!(matches!(
            &declaration("ChannelId").declaration,
            TypeDeclarationKind::Alias {
                target: TypeExpr::Named { path, arguments }
            } if path == "Str" && arguments.is_empty()
        ));
        assert!(matches!(
            declaration("ChannelMetricsHandle").declaration,
            TypeDeclarationKind::Opaque { .. }
        ));
        let TypeDeclarationKind::Record { fields } =
            &declaration("ChannelMetricOptions").declaration
        else {
            panic!("ChannelMetricOptions must be a record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            [
                "collect_dropped_messages",
                "collect_producer_latency",
                "collect_consumer_latency",
                "collect_throughput"
            ]
        );
        let TypeDeclarationKind::Record { fields } =
            &declaration("ChannelMetricsSample").declaration
        else {
            panic!("ChannelMetricsSample must be a record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            [
                "queue_depth",
                "dropped_messages",
                "producer_latency_p95",
                "consumer_latency_p95",
                "throughput_per_sec",
                "observed_at"
            ]
        );
    }

    #[test]
    fn channel_codec_and_endpoint_keep_type_parameters_and_only_endpoint_is_opaque() {
        let contract = catalog_contract();
        let declaration = |name: &str| {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("channel endpoint type declaration");
            let SurfaceDeclaration::Type(declaration) = &surface.declaration else {
                panic!("channel endpoint declaration must be a type");
            };
            declaration
        };
        let codec = declaration("Codec");
        assert_eq!(codec.type_parameters.len(), 2);
        assert!(matches!(
            &codec.declaration,
            TypeDeclarationKind::Alias {
                target: TypeExpr::Named { path, arguments }
            } if path == "Str" && arguments.is_empty()
        ));
        for name in ["DslSender", "DslReceiver"] {
            let endpoint = declaration(name);
            assert_eq!(endpoint.type_parameters.len(), 1);
            assert!(matches!(
                endpoint.declaration,
                TypeDeclarationKind::Opaque { .. }
            ));
        }
    }
}
