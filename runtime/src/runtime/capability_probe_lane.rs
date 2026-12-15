//! Capability probes for `std.system.runtime`.
//!
//! M-3 defines the runtime probes here and queries the existing
//! `CapabilityRegistry` for descriptors and handles.
//! Platform information and target metadata come from their own providers.

use super::*;
use crate::capability::registry::CapabilityRegistry;

/// One capability exposed by the `std.system.runtime` and `std.system.inspect` inspection APIs.
///
/// Describes a capability selected by the runtime facade
/// from the registry's descriptors and handles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeCapabilityView {
    /// Capability ID.
    pub id: String,
    /// Registered stage.
    pub stage: StageId,
    /// Handle kind.
    pub kind: CapabilityHandleKind,
}

/// Feeder capability view of the stream runtime facade.
pub type FeederCapability = RuntimeCapabilityView;
/// Flow capability view of the stream runtime facade.
pub type FlowCapability = RuntimeCapabilityView;
/// Checkpoint store capability view of the stream runtime facade.
pub type CheckpointCapability = RuntimeCapabilityView;

/// Minimal view for `std.system.runtime.stream_runtime()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRuntimeCapability {
    /// chunk feeder capability.
    pub feeder: Option<FeederCapability>,
    /// flow controller capability.
    pub flow: Option<FlowCapability>,
    /// checkpoint store capability.
    pub checkpoint_store: Option<CheckpointCapability>,
    /// Capability for diagnostic output.
    pub diagnostics: RuntimeCapabilityView,
    /// Capability for metric output.
    pub metrics: RuntimeCapabilityView,
}

/// 現在登録されているハンドルから、単一時点の独立した一覧を作る。
pub fn runtime_capabilities() -> Vec<RuntimeCapabilityView> {
    CapabilityRegistry::registry()
        .handles_all()
        .into_iter()
        .map(|handle| {
            let descriptor = handle.descriptor();
            RuntimeCapabilityView {
                id: descriptor.id.clone(),
                stage: descriptor.stage(),
                kind: handle.kind(),
            }
        })
        .collect()
}

fn capability_view(capability: &str) -> Option<RuntimeCapabilityView> {
    let handle = CapabilityRegistry::registry().get(capability).ok()?;
    let descriptor = handle.descriptor();
    Some(RuntimeCapabilityView {
        id: descriptor.id.clone(),
        stage: descriptor.stage(),
        kind: handle.kind(),
    })
}

fn first_available_capability(candidates: &[&str]) -> Option<RuntimeCapabilityView> {
    candidates
        .iter()
        .find_map(|capability| capability_view(capability))
}

/// Returns the capability view for the streaming runtime facade.
pub fn stream_runtime() -> Option<StreamRuntimeCapability> {
    let diagnostics = first_available_capability(&["audit.emit", "collections.audit"])?;
    let metrics = first_available_capability(&["metrics.emit"])?;
    Some(StreamRuntimeCapability {
        feeder: first_available_capability(&["runtime.stream.feeder", "runtime.async"]),
        flow: first_available_capability(&["runtime.stream.flow"]),
        checkpoint_store: first_available_capability(&["runtime.stream.checkpoint_store"]),
        diagnostics,
        metrics,
    })
}

/// Returns shared settings from `RunConfig.extensions["stream"]`.
pub fn stream_runtime_extension(run_config: &RunConfig) -> Option<StreamRunConfigExtension> {
    stream_extension(run_config)
}

/// Checks whether the requested capability is available as a runtime capability.
pub fn has_capability(capability: &str) -> bool {
    !capability.is_empty() && CapabilityRegistry::registry().get(capability).is_ok()
}
