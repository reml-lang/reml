use reml_runtime::capability::handle::CapabilityHandleKind;
use reml_runtime::run_config::RunConfig;
use reml_runtime::runtime::api::{
    execution_metrics_registry, execution_metrics_resolved_limits, execution_metrics_root_scope,
    execution_metrics_sub_scope, execution_scope_view, has_capability, platform_info,
    runtime_capabilities, stream_runtime, stream_runtime_extension,
};
use serde_json::json;

#[test]
fn runtime_capabilities_lists_runtime_async() {
    let entries = runtime_capabilities();
    assert!(
        entries.iter().any(|entry| entry.id == "runtime.async"),
        "runtime.async should appear in runtime capability list"
    );
}

#[test]
fn has_capability_matches_the_registry_snapshot() {
    assert!(
        has_capability("runtime.async"),
        "runtime.async should be detected as available runtime capability"
    );
    assert!(
        has_capability("net.http.client"),
        "net.http.client should be detected as available runtime capability"
    );
    // `has_capability` matches its open-vocabulary input against the same process registry as
    // `runtime_capabilities()`, so registered IDs outside the `runtime.` prefix are reported too.
    let registered = runtime_capabilities();
    for id in ["io.fs.read", "runtime.missing.capability", ""] {
        assert_eq!(
            has_capability(id),
            registered.iter().any(|entry| entry.id == id),
            "{id}"
        );
    }
    assert!(
        !has_capability("runtime.missing.capability"),
        "unknown runtime.* capability should be reported as unavailable"
    );
    assert!(!has_capability(""), "an empty ID must not match");
}

#[test]
fn runtime_capabilities_list_net_http_client() {
    let entries = runtime_capabilities();
    let http = entries
        .iter()
        .find(|entry| entry.id == "net.http.client")
        .expect("net.http.client should appear in runtime capability list");
    assert_eq!(
        http.kind,
        CapabilityHandleKind::Io,
        "net.http.client should map to IO capability"
    );
}

#[test]
fn runtime_capabilities_list_net_udp_receive() {
    let entries = runtime_capabilities();
    let udp_receive = entries
        .iter()
        .find(|entry| entry.id == "net.udp.receive")
        .expect("net.udp.receive should appear in runtime capability list");
    assert_eq!(
        udp_receive.kind,
        CapabilityHandleKind::Io,
        "net.udp.receive should map to IO capability"
    );
}

#[test]
fn runtime_capabilities_include_stage_and_kind_for_time_capability() {
    let entries = runtime_capabilities();
    let timezone_lookup = entries
        .iter()
        .find(|entry| entry.id == "time.timezone.lookup")
        .expect("time.timezone.lookup should appear in runtime capability list");
    assert_eq!(
        timezone_lookup.kind,
        CapabilityHandleKind::Realtime,
        "timezone lookup capability should map to Realtime handle kind"
    );
}

#[test]
fn platform_info_reports_current_target_fields() {
    let info = platform_info();
    assert!(info.os.is_some(), "platform info should expose os");
    assert!(info.arch.is_some(), "platform info should expose arch");
    assert!(info.family.is_some(), "platform info should expose family");
}

#[test]
fn execution_metrics_views_follow_runtime_facade_state() {
    let root = execution_metrics_root_scope();
    let nested = execution_metrics_sub_scope(Some(&root));
    let registry = execution_metrics_registry(&nested);
    let limits = execution_metrics_resolved_limits(&nested);

    assert_eq!(root.depth, 0, "root scope depth should start at 0");
    assert_eq!(nested.depth, 1, "sub scope should increment depth");
    assert!(nested.runtime_capability_count > 0);
    assert!(registry.descriptor_count >= registry.runtime_capability_count);
    assert_eq!(limits.scope_depth, 1);
    assert!(limits
        .digest
        .starts_with("inspect_abi:depth=1;runtime_caps="));
}

#[test]
fn execution_scope_view_reflects_runtime_input_presence() {
    let scope = execution_scope_view(true, true, true, false, true);
    let limits = execution_metrics_resolved_limits(&scope);

    assert_eq!(
        scope.depth, 1,
        "execution_scope with inputs should lift scope depth"
    );
    assert!(scope.has_execution_id);
    assert!(scope.has_pipeline_id);
    assert!(scope.has_node_path);
    assert!(!scope.has_plan);
    assert!(scope.has_limits);
    assert!(limits.digest.contains("execution=1"));
    assert!(limits.digest.contains("pipeline=1"));
    assert!(limits.digest.contains("node_path=1"));
    assert!(limits.digest.contains("plan=0"));
    assert!(limits.digest.contains("limits=1"));
}

#[test]
fn stream_runtime_exposes_diagnostics_and_metrics_capabilities() {
    let capability = stream_runtime().expect("stream runtime facade should be available");
    assert!(
        capability.diagnostics.id == "audit.emit"
            || capability.diagnostics.id == "collections.audit",
        "diagnostics capability should resolve to audit facade"
    );
    assert_eq!(capability.metrics.id, "metrics.emit");
    assert!(
        capability.feeder.is_some(),
        "runtime.async should back feeder facade"
    );
}

#[test]
fn stream_runtime_extension_reads_shared_stream_payload() {
    let config = RunConfig::default().with_extension("stream", |mut ext| {
        ext.insert("enabled".into(), json!(true));
        ext.insert("checkpoint".into(), json!("checkpoint-1"));
        ext.insert("resume_hint".into(), json!("more"));
        ext.insert("demand_min_bytes".into(), json!(128));
        ext.insert("chunk_size".into(), json!(256));
        ext.insert(
            "flow".into(),
            json!({
                "policy": "push",
                "backpressure": { "max_lag_bytes": 1024 },
                "resume_count": 3
            }),
        );
        ext
    });

    let stream = stream_runtime_extension(&config).expect("stream extension must exist");
    assert!(stream.enabled);
    assert_eq!(stream.checkpoint.as_deref(), Some("checkpoint-1"));
    assert_eq!(stream.resume_hint.as_deref(), Some("more"));
    assert_eq!(stream.demand_min_bytes, Some(128));
    assert_eq!(stream.chunk_size, Some(256));
    assert_eq!(
        stream.flow.as_ref().and_then(|flow| flow.policy.as_deref()),
        Some("push")
    );
    assert_eq!(
        stream.flow.as_ref().and_then(|flow| flow.max_lag_bytes),
        Some(1024)
    );
    assert_eq!(
        stream.flow.as_ref().and_then(|flow| flow.resume_count),
        Some(3)
    );
}
