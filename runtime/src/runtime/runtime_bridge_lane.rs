//! Runtime bridge for `std.system.runtime` and `std.system.inspect`.
//!
//! Combines the inspection and runtime metrics views.
//! It consumes `platform_info()` and `runtime_capabilities()` from their providers.
//! Those providers define the platform types and capability probes.

use super::{platform_info, runtime_capabilities, PlatformInfo};
use crate::{
    capability::registry::CapabilityRegistry,
    runtime::std_concurrency_runtime::{ExecutionPlanDigest, ResourceLimitSet},
};
use std::sync::Arc;

/// Shared observation handle that keeps the mutable process-wide registry private.
#[derive(Debug, Clone)]
pub struct MetricsRegistry(Arc<MetricsRegistrySnapshot>);

#[derive(Debug, PartialEq, Eq)]
struct MetricsRegistrySnapshot {
    descriptor_count: usize,
    runtime_capability_count: usize,
}

impl MetricsRegistry {
    fn current() -> Self {
        Self(Arc::new(MetricsRegistrySnapshot {
            descriptor_count: runtime_descriptor_count(),
            runtime_capability_count: runtime_capabilities().len(),
        }))
    }

    /// Descriptor count at the time of the snapshot.
    pub fn descriptor_count(&self) -> usize {
        self.0.descriptor_count
    }

    /// Runtime capability count at the time of the snapshot.
    pub fn runtime_capability_count(&self) -> usize {
        self.0.runtime_capability_count
    }

    /// Shared owner count for lifecycle tests.
    pub fn owner_count(&self) -> usize {
        Arc::strong_count(&self.0)
    }
}

/// Audit snapshot that preserves the resolved `ResourceLimitSet` in v1.
pub type ResourceLimitDigest = ResourceLimitSet;

/// Runtime owner of the public six-field `ExecutionMetricsScope`.
#[derive(Debug, Clone)]
pub struct ExecutionMetricsScope {
    pub registry: MetricsRegistry,
    pub execution_id: String,
    pub pipeline_id: String,
    pub node_path: Vec<String>,
    pub resolved_limits: ResourceLimitDigest,
    pub execution_plan: Option<ExecutionPlanDigest>,
}

/// Moves the complete input into the public scope without normalization or summarization.
pub fn public_execution_metrics_scope(
    execution_id: impl Into<String>,
    pipeline_id: impl Into<String>,
    node_path: Vec<String>,
    execution_plan: Option<ExecutionPlanDigest>,
    resolved_limits: ResourceLimitSet,
) -> ExecutionMetricsScope {
    ExecutionMetricsScope {
        registry: MetricsRegistry::current(),
        execution_id: execution_id.into(),
        pipeline_id: pipeline_id.into(),
        node_path,
        resolved_limits,
        execution_plan,
    }
}

/// Copies all three fields of a `ResourceLimitSet` without losing information.
pub fn resource_limit_digest(limits: &ResourceLimitSet) -> ResourceLimitDigest {
    limits.clone()
}

/// Returns a sub-scope with the added node path and preserves the public scope's identity and snapshot.
pub fn public_execution_metrics_sub_scope(
    scope: &ExecutionMetricsScope,
    path: impl IntoIterator<Item = String>,
) -> ExecutionMetricsScope {
    let mut nested = scope.clone();
    nested.node_path.extend(path);
    nested
}

/// Clones the scope's shared read-only registry owner.
pub fn public_execution_metrics_registry(scope: &ExecutionMetricsScope) -> MetricsRegistry {
    scope.registry.clone()
}

/// Clones the scope's three-field resource limit snapshot.
pub fn public_execution_metrics_resolved_limits(
    scope: &ExecutionMetricsScope,
) -> ResourceLimitDigest {
    resource_limit_digest(&scope.resolved_limits)
}

/// Minimal view for `std.system.inspect.ExecutionMetricsScope`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionMetricsScopeView {
    /// scope depth.
    pub depth: usize,
    /// Runtime capability count.
    pub runtime_capability_count: usize,
    /// Current platform information.
    pub platform: PlatformInfo,
    /// Whether an execution identity was supplied to `execution_scope`.
    pub has_execution_id: bool,
    /// Whether a pipeline was supplied to `execution_scope`.
    pub has_pipeline_id: bool,
    /// Whether a node path was supplied to `execution_scope`.
    pub has_node_path: bool,
    /// Whether a plan was supplied to `execution_scope`.
    pub has_plan: bool,
    /// Whether limits were supplied to `execution_scope`.
    pub has_limits: bool,
}

/// Minimal registry view for `std.system.inspect.execution_metrics_scope.registry`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionMetricsRegistryView {
    /// Number of registered descriptors.
    pub descriptor_count: usize,
    /// Runtime capability count.
    pub runtime_capability_count: usize,
}

impl From<&MetricsRegistry> for ExecutionMetricsRegistryView {
    fn from(registry: &MetricsRegistry) -> Self {
        Self {
            descriptor_count: registry.descriptor_count(),
            runtime_capability_count: registry.runtime_capability_count(),
        }
    }
}

/// Minimal view for `std.system.inspect.execution_metrics_scope.resolved_limits`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionMetricsResolvedLimitsView {
    /// Depth of the scope.
    pub scope_depth: usize,
    /// Runtime capability count.
    pub runtime_capability_count: usize,
    /// Minimal digest string.
    pub digest: String,
}

fn runtime_descriptor_count() -> usize {
    CapabilityRegistry::registry().describe_all().len()
}

/// Builds the inspection view for a root scope.
pub fn execution_metrics_root_scope() -> ExecutionMetricsScopeView {
    ExecutionMetricsScopeView {
        depth: 0,
        runtime_capability_count: runtime_capabilities().len(),
        platform: platform_info(),
        has_execution_id: false,
        has_pipeline_id: false,
        has_node_path: false,
        has_plan: false,
        has_limits: false,
    }
}

/// Builds the inspection view for a sub-scope.
pub fn execution_metrics_sub_scope(
    scope: Option<&ExecutionMetricsScopeView>,
) -> ExecutionMetricsScopeView {
    ExecutionMetricsScopeView {
        depth: scope.map(|value| value.depth + 1).unwrap_or(1),
        runtime_capability_count: runtime_capabilities().len(),
        platform: platform_info(),
        has_execution_id: scope.map(|value| value.has_execution_id).unwrap_or(false),
        has_pipeline_id: scope.map(|value| value.has_pipeline_id).unwrap_or(false),
        has_node_path: scope.map(|value| value.has_node_path).unwrap_or(false),
        has_plan: scope.map(|value| value.has_plan).unwrap_or(false),
        has_limits: scope.map(|value| value.has_limits).unwrap_or(false),
    }
}

/// Builds the inspection view returned by `std.system.runtime.execution_scope`.
///
/// Records which inputs were supplied without reading the data behind
/// their opaque pointers.
pub fn execution_scope_view(
    has_execution_id: bool,
    has_pipeline_id: bool,
    has_node_path: bool,
    has_plan: bool,
    has_limits: bool,
) -> ExecutionMetricsScopeView {
    let input_count = [
        has_execution_id,
        has_pipeline_id,
        has_node_path,
        has_plan,
        has_limits,
    ]
    .into_iter()
    .filter(|present| *present)
    .count();

    ExecutionMetricsScopeView {
        depth: usize::from(input_count > 0),
        runtime_capability_count: runtime_capabilities().len(),
        platform: platform_info(),
        has_execution_id,
        has_pipeline_id,
        has_node_path,
        has_plan,
        has_limits,
    }
}

/// Returns the registry inspection view.
pub fn execution_metrics_registry(
    _scope: &ExecutionMetricsScopeView,
) -> ExecutionMetricsRegistryView {
    ExecutionMetricsRegistryView::from(&MetricsRegistry::current())
}

/// Returns the resolved limits inspection view.
pub fn execution_metrics_resolved_limits(
    scope: &ExecutionMetricsScopeView,
) -> ExecutionMetricsResolvedLimitsView {
    let runtime_capability_count = runtime_capabilities().len();
    ExecutionMetricsResolvedLimitsView {
        scope_depth: scope.depth,
        runtime_capability_count,
        digest: format!(
            "inspect_abi:depth={};runtime_caps={};descriptors={};execution={};pipeline={};node_path={};plan={};limits={}",
            scope.depth,
            runtime_capability_count,
            runtime_descriptor_count(),
            usize::from(scope.has_execution_id),
            usize::from(scope.has_pipeline_id),
            usize::from(scope.has_node_path),
            usize::from(scope.has_plan),
            usize::from(scope.has_limits),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_inspect_accessors_preserve_scope_payload_and_shared_registry_lifecycle() {
        let mut limits = ResourceLimitSet::new(None, None);
        limits.annotations.insert("budget".into(), json!("strict"));
        let root = public_execution_metrics_scope(
            "execution.p30",
            "pipeline.p30",
            vec!["root".into()],
            None,
            limits.clone(),
        );

        assert_eq!(root.registry.owner_count(), 1);
        let registry = public_execution_metrics_registry(&root);
        assert_eq!(root.registry.owner_count(), 2);
        let nested =
            public_execution_metrics_sub_scope(&root, ["metrics".to_string(), "child".to_string()]);
        assert_eq!(root.node_path, ["root"]);
        assert_eq!(nested.node_path, ["root", "metrics", "child"]);
        assert_eq!(nested.execution_id, root.execution_id);
        assert_eq!(nested.pipeline_id, root.pipeline_id);
        assert_eq!(nested.resolved_limits, limits);
        assert_eq!(
            public_execution_metrics_resolved_limits(&nested),
            nested.resolved_limits
        );
        assert_eq!(root.registry.owner_count(), 3);
        drop(registry);
        drop(nested);
        assert_eq!(root.registry.owner_count(), 1);
    }
}
