use std::{ffi::c_void, num::NonZeroU64};

use reml_runtime::{
    capability::{
        CapabilityError, CapabilityHandle, CapabilityProvider, CapabilityRegistry,
        PublicCapabilityError, PublicCapabilityErrorKind, PublicCapabilityHandle,
        PublicCapabilityHandleError,
    },
    cli::{arg, build, builder, command, flag, parse},
    runtime::{
        api::{public_execution_metrics_scope, resource_limit_digest},
        std_concurrency_runtime::{
            BackpressurePolicy, CpuQuota, ErrorPropagationPolicy, ExecutionPlan, ExecutionStrategy,
            MemoryLimit, ResourceLimitSet, SchedulingPolicy,
        },
    },
    stage::{StageId, StageRequirement},
};

unsafe extern "C" {
    #[link_name = "reml_std_system_inspect_execution_metrics_registry"]
    fn metrics_registry(scope: *mut c_void) -> *mut c_void;
    #[link_name = "reml_std_system_inspect_metrics_registry_retain_v1"]
    fn metrics_registry_retain(value: *mut c_void);
    #[link_name = "reml_std_system_inspect_metrics_registry_release_v1"]
    fn metrics_registry_release(value: *mut c_void);
}

#[test]
fn cli_results_own_nested_values_independently_of_inputs_and_result_wrappers() {
    let child = build(arg(builder(), "path", "input"));
    let spec = build(command(
        flag(builder(), "verbose", "details"),
        "run",
        "run",
        child,
    ));
    let spec_copy = spec.clone();
    drop(spec);

    let values = parse(spec_copy.clone(), vec!["run".into(), "main.reml".into()]).unwrap();
    let values_copy = values.clone();
    drop(values);
    assert_eq!(values_copy.command.as_deref(), Some("run"));
    assert_eq!(
        values_copy.args.get("path").map(String::as_str),
        Some("main.reml")
    );

    let error = parse(spec_copy, vec!["--unknown".into()]).unwrap_err();
    let copied = error.clone();
    drop(error);
    assert!(!copied.message.is_empty());
    assert!(copied.hint.is_some());
}

#[test]
fn execution_scope_adapter_preserves_registry_plan_and_limits_owners() {
    let memory = MemoryLimit::hard(NonZeroU64::new(4096).unwrap());
    let cpu = CpuQuota::fraction(0.5).unwrap();
    let mut annotations = serde_json::Map::new();
    annotations.insert(
        "provider".into(),
        serde_json::json!({"name": "test", "rank": 7}),
    );
    let limits = ResourceLimitSet::with_annotations(Some(memory), Some(cpu), annotations);
    let digest = resource_limit_digest(&limits);
    let plan = ExecutionPlan {
        strategy: ExecutionStrategy::Serial,
        error: ErrorPropagationPolicy::FailFast,
        scheduling: SchedulingPolicy::Auto,
        backpressure: BackpressurePolicy::Block,
    };
    let scope = public_execution_metrics_scope(
        "execution-A",
        "pipeline-B",
        vec!["root".into(), "node".into()],
        Some(plan),
        digest,
    );
    let copied = scope.clone();
    drop(scope);

    assert_eq!(copied.execution_id, "execution-A");
    assert_eq!(copied.pipeline_id, "pipeline-B");
    assert_eq!(copied.node_path, ["root", "node"]);
    assert_eq!(copied.resolved_limits.memory, limits.memory);
    assert_eq!(copied.resolved_limits.cpu, limits.cpu);
    assert_eq!(copied.resolved_limits.annotations, limits.annotations);
    assert!(copied.execution_plan.is_some());
    assert!(copied.registry.descriptor_count() >= copied.registry.runtime_capability_count());
    assert!(copied.registry.owner_count() >= 1);
}

#[test]
fn metrics_registry_typed_arc_handles_null_and_intermediate_release() {
    let registry = unsafe { metrics_registry(std::ptr::null_mut()) };
    assert!(!registry.is_null());
    unsafe {
        metrics_registry_retain(registry);
        metrics_registry_release(registry);
        metrics_registry_release(registry);
        metrics_registry_retain(std::ptr::null_mut());
        metrics_registry_release(std::ptr::null_mut());
    }
}

#[test]
fn public_capability_descriptor_and_error_adapters_project_all_fields() {
    let descriptor = reml_runtime::capability::CapabilityDescriptor::new(
        "plugin.sample",
        StageId::Beta,
        ["runtime", "plugin"],
        CapabilityProvider::Plugin {
            package: "sample.pkg".into(),
            version: Some("not-normalized-v1".into()),
        },
    )
    .with_manifest_path("plugin.toml");
    let internal = CapabilityError::stage_violation(
        "plugin.sample",
        StageRequirement::AtLeast(StageId::Stable),
        StageId::Beta,
        Some(descriptor),
    );
    let public = PublicCapabilityError::from(&internal);
    let copied = public.clone();
    drop(public);

    assert_eq!(copied.kind, PublicCapabilityErrorKind::StageViolation);
    assert_eq!(copied.capability_id.as_deref(), Some("plugin.sample"));
    assert_eq!(
        copied.required_stage,
        Some(StageRequirement::AtLeast(StageId::Stable))
    );
    assert_eq!(copied.actual_stage, Some(StageId::Beta));
    let metadata = copied.capability_metadata.unwrap();
    assert_eq!(metadata.id, "plugin.sample");
    assert!(metadata.effect_scope.contains("plugin"));
    assert_eq!(
        metadata.manifest_path.unwrap().to_str(),
        Some("plugin.toml")
    );
    assert!(matches!(
        metadata.provider,
        CapabilityProvider::Plugin { version: Some(version), .. }
            if version == "not-normalized-v1"
    ));
    assert!(copied.message.is_some());
}

#[test]
fn capability_handle_adapter_preserves_public_tags_and_rejects_internal_cases() {
    let handles = CapabilityRegistry::registry().handles_all();
    let public_cases = [
        "Gc", "Io", "Async", "Fiber", "Actor", "Audit", "Metrics", "Plugin", "System", "Process",
        "Memory", "Signal", "Hardware", "RealTime", "Security",
    ];
    assert_eq!(
        public_cases
            .into_iter()
            .filter_map(PublicCapabilityHandle::tag_for_case)
            .collect::<Vec<_>>(),
        (0..15).collect::<Vec<_>>()
    );
    assert_eq!(PublicCapabilityHandle::tag_for_case("Collections"), None);
    assert_eq!(PublicCapabilityHandle::tag_for_case("Native"), None);

    for handle in handles.iter().cloned() {
        if let Ok(public) = PublicCapabilityHandle::try_from(handle) {
            assert!(public.tag() < 15);
        }
    }

    for internal_name in ["Collections", "Native"] {
        let internal = handles
            .iter()
            .find(|handle| {
                matches!(
                    (internal_name, handle),
                    ("Collections", CapabilityHandle::Collections(_))
                        | ("Native", CapabilityHandle::Native(_))
                )
            })
            .cloned()
            .expect("built-in internal capability");
        assert_eq!(
            PublicCapabilityHandle::try_from(internal).unwrap_err(),
            PublicCapabilityHandleError::InternalCase(internal_name)
        );
    }
}
