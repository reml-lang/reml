//! Registry for registering, looking up, and validating runtime capability contracts.
//!
//! This module manages the capability singleton, validates requirement sets,
//! and records audit events for runtime permission checks.
//! Obtain the registry through [`CapabilityRegistry::registry`] and call
//! [`CapabilityRegistry::verify_capability`] or [`CapabilityRegistry::verify_requirement_set`]
//! to verify capabilities.
//!
//! During the source-level rename, this module is the source of truth for
//! `CapabilityRegistry`, including registration, descriptions, verification, and
//! contract checks. The runtime capability probe and plugin manager have
//! their own owners. M-3 connects the runtime probe and inspect bridge through
//! a narrow query interface and keeps registry ownership here, separate from
//! `runtime/api.rs` and the individual runtime lanes.

#[cfg(feature = "native-hooks")]
use std::ffi::c_int;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs::OpenOptions,
    io::Write,
    ops::{Deref, DerefMut},
    path::PathBuf,
    sync::{RwLock, RwLockReadGuard},
};

use once_cell::sync::Lazy;
use reml_contracts::native_embedding::{
    native_embedding_stable_target, NATIVE_EMBEDDING_CAPABILITIES,
};
use serde_json::{Map as JsonMap, Number, Value};
use thiserror::Error;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

use super::{
    async_runtime::{AsyncCapability, AsyncCapabilityMetadata},
    audit::{AuditCapability, AuditCapabilityMetadata},
    collections::{CollectionsCapability, CollectionsCapabilityMetadata},
    contract::{CapabilityContractSpan, CapabilityRequirement, CapabilityRequirementSet},
    descriptor::{
        CapabilityDescriptor, CapabilityId, CapabilityProvider, CapabilityTimestamp, EffectTag,
    },
    fiber_runtime::{FiberCapability, FiberCapabilityMetadata},
    handle::CapabilityHandle,
    io::{IoAdapterKind, IoCapability, IoCapabilityMetadata, IoOperationKind},
    memory::{MemoryCapability, MemoryCapabilityMetadata},
    metrics::{MetricsCapability, MetricsCapabilityMetadata, MetricsExporterKind},
    native::{NativeCapability, NativeCapabilityMetadata},
    plugin::{PluginCapability, PluginCapabilityMetadata},
    process::{ProcessCapability, ProcessCapabilityMetadata},
    realtime::{RealtimeCapability, RealtimeCapabilityMetadata, RealtimeClockSource},
    security::{SecurityCapability, SecurityCapabilityMetadata, SecurityPolicyKind},
    signal::{SignalCapability, SignalCapabilityMetadata},
    system::{SystemCapability, SystemCapabilityMetadata},
};
use crate::{
    audit::{AuditEnvelope, AuditEvent, AuditEventKind},
    config::manifest::{load_manifest, ManifestCapabilities, ManifestCapabilityError, ProjectKind},
    stage::{StageId, StageRequirement},
};

#[path = "registry_builtin_lane.rs"]
mod registry_builtin_lane;
#[path = "verification_lane.rs"]
mod verification_lane;

/// Process-wide cache for the capability registry.
static REGISTRY: Lazy<RwLock<Option<&'static CapabilityRegistry>>> =
    Lazy::new(|| RwLock::new(None));
/// Lock that serializes test resets with ordinary registry access.
static REGISTRY_TEST_LOCK: Lazy<RwLock<()>> = Lazy::new(|| RwLock::new(()));
/// Schema version used by capability audit metadata.
const CAPABILITY_SCHEMA_VERSION: &str = "3.0.0-alpha";

/// Number of recent audit events kept for inspection.
///
/// Events are written to the effect log as they happen, so the history only needs to cover
/// recent activity. Without a limit, a long-running program would keep every event.
pub const AUDIT_HISTORY_LIMIT: usize = 256;

/// The most recent audit events, together with the number recorded so far.
#[derive(Debug, Default)]
struct AuditHistory {
    events: VecDeque<AuditEvent>,
    recorded: usize,
}

impl AuditHistory {
    /// Adds an event and returns the one it displaces, if any.
    fn push(&mut self, event: AuditEvent) -> Option<AuditEvent> {
        let displaced = (self.events.len() >= AUDIT_HISTORY_LIMIT)
            .then(|| self.events.pop_front())
            .flatten();
        self.events.push_back(event);
        self.recorded += 1;
        displaced
    }

    fn since(&self, recorded: usize) -> Vec<AuditEvent> {
        let discarded = self.recorded - self.events.len();
        self.events
            .iter()
            .skip(recorded.saturating_sub(discarded))
            .cloned()
            .collect()
    }
}

/// Registry for validating capabilities.
#[derive(Debug)]
pub struct CapabilityRegistry {
    entries: RwLock<CapabilityEntries>,
    audit_history: RwLock<AuditHistory>,
}

impl CapabilityRegistry {
    /// Stage validation helper for `std.io` adapters.
    pub fn verify_stage_for_io(
        &self,
        capability: &'static str,
        requirement: StageRequirement,
    ) -> Result<StageId, CapabilityError> {
        self.verify_capability_stage(capability, requirement, &[])
    }

    /// Returns the recent audit events, oldest first, up to [`AUDIT_HISTORY_LIMIT`].
    pub fn capability_checks(&self) -> Vec<AuditEvent> {
        self.capability_checks_since(0)
    }

    /// Returns the number of audit events recorded so far, including discarded ones.
    pub fn recorded_capability_checks(&self) -> usize {
        self.audit_history.read().unwrap().recorded
    }

    /// Returns the retained audit events recorded after the first `recorded` events.
    pub fn capability_checks_since(&self, recorded: usize) -> Vec<AuditEvent> {
        self.audit_history.read().unwrap().since(recorded)
    }

    /// Records an audit event.
    pub fn record_audit_event(&self, event: impl Into<AuditEvent>) {
        self.record_event(event.into(), true);
    }

    /// 権限判定を保持し、効果ログが指定されていれば同じ判定を出力する。
    pub fn record_capability_audit_event(&self, event: AuditEvent) {
        self.record_event(event, false);
    }

    fn record_event(&self, event: AuditEvent, use_default_sink: bool) {
        let event = event.retain_unregistered_header("runtime.capability");
        write_effect_log_audit_event(&event, use_default_sink);
        // The displaced event is dropped after the lock is released.
        let _displaced = self.audit_history.write().unwrap().push(event);
    }
}

impl crate::capability_gate::CapabilityGate for CapabilityRegistry {
    fn verify_capability(
        &self,
        check: crate::capability_gate::CapabilityCheck<'_>,
    ) -> Result<StageId, crate::capability_gate::CapabilityGateFailure> {
        self.verify_capability_stage(check.id, check.stage, check.required_effects)
            .map_err(|error| {
                crate::capability_gate::CapabilityGateFailure::new(check.id, error.to_string())
            })
    }
}

/// Appends an audit event to the effect log, falling back to standard error on failure.
fn write_effect_log_audit_event(event: &AuditEvent, use_default_sink: bool) {
    let path = std::env::var("REML_EFFECT_LOG_PATH").unwrap_or_default();
    if path.trim().is_empty() && !use_default_sink {
        return;
    }
    let kind = event.event_kind().unwrap_or("(unknown)");
    let payload = serde_json::to_string(event).unwrap_or_else(|_| "{}".into());
    let line = format!("[audit] {kind} {payload}\n");
    if path.trim().is_empty() {
        eprint!("{line}");
        return;
    }
    let file = OpenOptions::new().create(true).append(true).open(path);
    let mut file = match file {
        Ok(file) => file,
        Err(_) => {
            eprint!("{line}");
            return;
        }
    };
    let _ = file.write_all(line.as_bytes());
}

/// Internal store of registered capabilities and their registration order.
#[derive(Debug, Default)]
struct CapabilityEntries {
    /// Index mapping capability IDs to registry entries.
    entries: HashMap<CapabilityId, CapabilityEntry>,
    /// Capability IDs in registration order.
    ordered_keys: Vec<CapabilityId>,
    plugin_definitions: HashMap<(PathBuf, PluginDefinitionKind, String), PluginDefinition>,
}

/// プラグインから公開できる定義の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginDefinitionKind {
    Parser,
    Schema,
    Diagnostic,
}

impl PluginDefinitionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parser => "parser",
            Self::Schema => "schema",
            Self::Diagnostic => "diagnostic",
        }
    }
}

/// 審査と照合を終え、プラグインバンドルと一緒に公開する定義。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PluginDefinition {
    pub project_root: PathBuf,
    pub plugin_id: String,
    pub kind: PluginDefinitionKind,
    pub name: String,
    pub definition: serde_json::Value,
}

/// Descriptor and handle for a registered capability.
#[derive(Debug, Clone)]
struct CapabilityEntry {
    /// Currently active capability descriptor.
    descriptor: CapabilityDescriptor,
    /// Handle for accessing the capability instance.
    handle: CapabilityHandle,
}

/// Result of enumerating capability descriptors.
#[derive(Debug, Clone, Default)]
pub struct CapabilityDescriptorList {
    descriptors: Vec<CapabilityDescriptor>,
}

impl CapabilityDescriptorList {
    /// Builds a list from capability descriptors.
    pub fn new(descriptors: Vec<CapabilityDescriptor>) -> Self {
        Self { descriptors }
    }

    /// Returns whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }

    /// Returns the number of descriptors.
    pub fn len(&self) -> usize {
        self.descriptors.len()
    }

    /// Returns an iterator over descriptors.
    pub fn iter(&self) -> std::slice::Iter<'_, CapabilityDescriptor> {
        self.descriptors.iter()
    }
}

impl IntoIterator for CapabilityDescriptorList {
    type Item = CapabilityDescriptor;
    type IntoIter = std::vec::IntoIter<CapabilityDescriptor>;

    fn into_iter(self) -> Self::IntoIter {
        self.descriptors.into_iter()
    }
}

impl<'a> IntoIterator for &'a CapabilityDescriptorList {
    type Item = &'a CapabilityDescriptor;
    type IntoIter = std::slice::Iter<'a, CapabilityDescriptor>;

    fn into_iter(self) -> Self::IntoIter {
        self.descriptors.iter()
    }
}

impl Deref for CapabilityDescriptorList {
    type Target = [CapabilityDescriptor];

    fn deref(&self) -> &Self::Target {
        &self.descriptors
    }
}

impl DerefMut for CapabilityDescriptorList {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.descriptors
    }
}

/// Builds the built-in capabilities registered automatically at runtime startup.
fn builtin_capabilities() -> Vec<CapabilityHandle> {
    let mut handles = vec![
        io_capability(
            "io.fs.read",
            StageId::Stable,
            &["io", "fs.read"],
            vec![IoAdapterKind::FileSystem],
            vec![IoOperationKind::Read],
            false,
        ),
        io_capability(
            "io.fs.write",
            StageId::Stable,
            &["io", "fs.write", "mem"],
            vec![IoAdapterKind::FileSystem],
            vec![IoOperationKind::Write],
            false,
        ),
        io_capability(
            "fs.permissions.read",
            StageId::Stable,
            &["io", "security"],
            vec![IoAdapterKind::FileSystem],
            vec![IoOperationKind::Metadata],
            false,
        ),
        io_capability(
            "fs.permissions.modify",
            StageId::Stable,
            &["io", "security"],
            vec![IoAdapterKind::FileSystem],
            vec![IoOperationKind::Metadata],
            false,
        ),
        io_capability(
            "fs.symlink.query",
            StageId::Stable,
            &["io", "fs.symlink"],
            vec![IoAdapterKind::FileSystem],
            vec![IoOperationKind::Symlink],
            false,
        ),
        io_capability(
            "fs.symlink.modify",
            StageId::Stable,
            &["io", "fs.symlink", "security"],
            vec![IoAdapterKind::FileSystem],
            vec![IoOperationKind::Symlink],
            false,
        ),
        io_capability(
            "fs.watcher.native",
            StageId::Stable,
            &["io", "watcher"],
            vec![IoAdapterKind::Watcher],
            vec![IoOperationKind::Watcher],
            true,
        ),
        io_capability(
            "fs.watcher.recursive",
            StageId::Stable,
            &["io", "watcher"],
            vec![IoAdapterKind::Watcher],
            vec![IoOperationKind::Watcher],
            true,
        ),
        io_capability(
            "watcher.resource_limits",
            StageId::Stable,
            &["io", "watcher"],
            vec![IoAdapterKind::Watcher],
            vec![IoOperationKind::Watcher],
            true,
        ),
        io_capability(
            "net.http.client",
            StageId::Stable,
            &["net", "http", "audit"],
            vec![IoAdapterKind::Network],
            vec![
                IoOperationKind::Read,
                IoOperationKind::Write,
                IoOperationKind::Metadata,
            ],
            true,
        ),
        io_capability(
            "net.tcp.connect",
            StageId::Stable,
            &["net", "tcp.connect", "audit"],
            vec![IoAdapterKind::Network],
            vec![IoOperationKind::Read, IoOperationKind::Write],
            true,
        ),
        io_capability(
            "net.tcp.listen",
            StageId::Stable,
            &["net", "tcp.listen", "audit"],
            vec![IoAdapterKind::Network],
            vec![
                IoOperationKind::Read,
                IoOperationKind::Write,
                IoOperationKind::Metadata,
            ],
            true,
        ),
        io_capability(
            "net.udp.bind",
            StageId::Stable,
            &["net", "udp.bind", "audit"],
            vec![IoAdapterKind::Network],
            vec![IoOperationKind::Metadata],
            false,
        ),
        io_capability(
            "net.udp.send",
            StageId::Stable,
            &["net", "udp.send", "audit"],
            vec![IoAdapterKind::Network],
            vec![IoOperationKind::Write],
            false,
        ),
        io_capability(
            "net.udp.receive",
            StageId::Stable,
            &["net", "udp.receive", "audit"],
            vec![IoAdapterKind::Network],
            vec![IoOperationKind::Read],
            false,
        ),
        memory_capability("memory.buffered_io", StageId::Stable, &["mem"]),
        security_capability("security.fs.policy", StageId::Stable, &["security"]),
        async_capability(
            "runtime.async",
            StageId::Stable,
            &["io.async", "runtime", "async"],
        ),
        process_capability(
            "process",
            StageId::Experimental,
            &[
                "process",
                "thread",
                "io.blocking",
                "signal",
                "hardware",
                "security",
            ],
            ProcessCapabilityMetadata::default(),
        ),
        signal_capability(
            "signal",
            StageId::Experimental,
            &[
                "signal",
                "process",
                "unsafe",
                "audit",
                "security",
                "io.blocking",
            ],
            SignalCapabilityMetadata::default(),
        ),
        system_capability(
            "platform.system",
            StageId::Experimental,
            &["syscall", "unsafe", "audit", "security", "memory"],
            SystemCapabilityMetadata::default(),
        ),
        native_capability(
            "platform.posix.libc.read",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.posix.libc.write",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.posix.process.spawn",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.posix.process.wait",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.posix.process.kill",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.posix.signal.send",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.windows.kernel32.file.open",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.windows.kernel32.file.close",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.windows.kernel32.process.spawn",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        native_capability(
            "platform.mac.darwin.process.id",
            StageId::Experimental,
            &["native", "ffi", "syscall", "unsafe", "audit"],
        ),
        realtime_capability("time.timezone.lookup", StageId::Beta, &["time"]),
        realtime_capability("time.timezone.local", StageId::Beta, &["time"]),
        collections_ref_capability(),
        audit_capability("collections.audit", StageId::Stable, &["audit", "mem"]),
        metrics_capability("metrics.emit", StageId::Stable, &["audit"]),
    ];
    let embedding_stage =
        if native_embedding_stable_target(std::env::consts::OS, std::env::consts::ARCH) {
            StageId::Stable
        } else {
            StageId::Experimental
        };
    handles.extend(NATIVE_EMBEDDING_CAPABILITIES.iter().map(|contract| {
        debug_assert_eq!(contract.stage, "experimental");
        native_capability(contract.id, embedding_stage, contract.runtime_effect_scope)
    }));
    let tls_enabled = target_supports_thread_local_storage();
    if tls_enabled {
        handles.push(fiber_capability(
            "runtime.fiber",
            StageId::Experimental,
            &["fiber", "runtime"],
            tls_enabled,
        ));
        set_native_fiber_tls_enabled(true);
    } else {
        set_native_fiber_tls_enabled(false);
    }
    handles
}

/// Converts the current time to a `CapabilityTimestamp`.
fn now_capability_timestamp() -> CapabilityTimestamp {
    let now = OffsetDateTime::now_utc();
    CapabilityTimestamp::new(now.unix_timestamp(), now.nanosecond() as i32)
}

/// Checks whether the target supports thread-local storage.
fn target_supports_thread_local_storage() -> bool {
    let raw = match std::env::var("REML_TARGET_CAPABILITIES") {
        Ok(value) => value,
        Err(_) => return true,
    };
    raw.split([',', ';', ' ', '\t', '\n'])
        .filter(|value| !value.is_empty())
        .any(|value| value.trim() == "thread.local")
}

#[cfg(feature = "native-hooks")]
fn set_native_fiber_tls_enabled(enabled: bool) {
    unsafe { reml_fiber_set_tls_enabled(i32::from(enabled)) }
}

#[cfg(not(feature = "native-hooks"))]
fn set_native_fiber_tls_enabled(_enabled: bool) {}

// `native-hooks` は機能の統合により、ネイティブ実装をリンクしないバイナリでも有効になる。
// MSVC は未解決の参照を残せないため、実装がない場合だけ使う代替を指定する。
#[cfg(all(feature = "native-hooks", target_env = "msvc"))]
#[no_mangle]
extern "C" fn reml_runtime_core_fiber_tls_fallback(_enabled: c_int) {}

#[cfg(all(feature = "native-hooks", target_env = "msvc"))]
std::arch::global_asm!(
    ".section .drectve,\"yn\"",
    ".ascii \" /alternatename:reml_fiber_set_tls_enabled=reml_runtime_core_fiber_tls_fallback \"",
);

#[cfg(feature = "native-hooks")]
extern "C" {
    /// FFI entry point for communicating TLS availability to the fiber implementation.
    fn reml_fiber_set_tls_enabled(enabled: c_int);
}

/// Builds a descriptor for the core provider.
fn descriptor(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityDescriptor {
    CapabilityDescriptor::new(id, stage, effects.iter().copied(), CapabilityProvider::Core)
}

/// Builds a registration handle for the I/O capability.
fn io_capability(
    id: &'static str,
    stage: StageId,
    effects: &[&str],
    adapters: Vec<IoAdapterKind>,
    operations: Vec<IoOperationKind>,
    supports_async: bool,
) -> CapabilityHandle {
    CapabilityHandle::Io(IoCapability::new(
        descriptor(id, stage, effects),
        IoCapabilityMetadata {
            adapters,
            operations,
            supports_async,
        },
    ))
}

/// Builds a registration handle for the memory capability.
fn memory_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Memory(MemoryCapability::new(
        descriptor(id, stage, effects),
        MemoryCapabilityMetadata::default(),
    ))
}

/// Builds a registration handle for the security capability.
fn security_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Security(SecurityCapability::new(
        descriptor(id, stage, effects),
        SecurityCapabilityMetadata {
            policies: vec![
                SecurityPolicyKind::FsSandbox,
                SecurityPolicyKind::ManifestContract,
            ],
            enforces_path_sandbox: true,
            tracks_manifest: true,
        },
    ))
}

/// Builds a registration handle for the async runtime capability.
fn async_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Async(AsyncCapability::new(
        descriptor(id, stage, effects),
        AsyncCapabilityMetadata::default(),
    ))
}

/// Builds a registration handle for the fiber runtime capability.
fn fiber_capability(
    id: &'static str,
    stage: StageId,
    effects: &[&str],
    tls_enabled: bool,
) -> CapabilityHandle {
    CapabilityHandle::Fiber(FiberCapability::new(
        descriptor(id, stage, effects),
        FiberCapabilityMetadata {
            tls_enabled,
            ..FiberCapabilityMetadata::default()
        },
    ))
}

/// Builds a registration handle for the process capability.
fn process_capability(
    id: &'static str,
    stage: StageId,
    effects: &[&str],
    metadata: ProcessCapabilityMetadata,
) -> CapabilityHandle {
    CapabilityHandle::Process(ProcessCapability::new(
        descriptor(id, stage, effects),
        metadata,
    ))
}

/// Builds a registration handle for the signal capability.
fn signal_capability(
    id: &'static str,
    stage: StageId,
    effects: &[&str],
    metadata: SignalCapabilityMetadata,
) -> CapabilityHandle {
    CapabilityHandle::Signal(SignalCapability::new(
        descriptor(id, stage, effects),
        metadata,
    ))
}

/// Builds a registration handle for the system capability.
fn system_capability(
    id: &'static str,
    stage: StageId,
    effects: &[&str],
    metadata: SystemCapabilityMetadata,
) -> CapabilityHandle {
    CapabilityHandle::System(SystemCapability::new(
        descriptor(id, stage, effects),
        metadata,
    ))
}

/// Builds a registration handle for the real-time capability.
fn realtime_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Realtime(RealtimeCapability::new(
        descriptor(id, stage, effects),
        RealtimeCapabilityMetadata {
            latency_budget_ns: Some(1_000_000),
            supports_deadlines: true,
            clock_source: RealtimeClockSource::Monotonic,
        },
    ))
}

/// Builds a registration handle for the audit capability.
fn audit_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Audit(AuditCapability::new(
        descriptor(id, stage, effects),
        AuditCapabilityMetadata::default(),
    ))
}

/// Builds a registration handle for the metrics capability.
fn metrics_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Metrics(MetricsCapability::new(
        descriptor(id, stage, effects),
        MetricsCapabilityMetadata {
            exporters: vec![
                MetricsExporterKind::Json,
                MetricsExporterKind::Prometheus,
                MetricsExporterKind::Otel,
            ],
            supports_histogram: true,
            supports_sampling: true,
        },
    ))
}

/// Builds a registration handle for the native capability.
fn native_capability(id: &'static str, stage: StageId, effects: &[&str]) -> CapabilityHandle {
    CapabilityHandle::Native(NativeCapability::new(
        descriptor(id, stage, effects),
        NativeCapabilityMetadata::default(),
    ))
}

/// Builds a registration handle for the collection capability for reference types.
fn collections_ref_capability() -> CapabilityHandle {
    CapabilityHandle::Collections(CollectionsCapability::new(
        descriptor("collections.ref", StageId::Stable, &["mem", "write", "rc"]),
        CollectionsCapabilityMetadata {
            collector_effects: vec!["collector.effect.rc".into(), "collector.effect.mut".into()],
            tracks_mutation: true,
            tracks_reference_count: true,
        },
    ))
}

/// Returns the provider kind label used in audit metadata.
fn provider_kind(provider: &CapabilityProvider) -> &'static str {
    match provider {
        CapabilityProvider::Core => "core",
        CapabilityProvider::Plugin { .. } => "plugin",
        CapabilityProvider::ExternalBridge { .. } => "bridge",
        CapabilityProvider::RuntimeComponent { .. } => "runtime",
    }
}

/// Formats provider information for audit log display.
fn format_provider(provider: &CapabilityProvider) -> String {
    match provider {
        CapabilityProvider::Core => "core".to_string(),
        CapabilityProvider::Plugin { package, version } => match version {
            Some(version) => format!("plugin:{package}@{version}"),
            None => format!("plugin:{package}"),
        },
        CapabilityProvider::ExternalBridge { name, version } => match version {
            Some(version) => format!("bridge:{name}@{version}"),
            None => format!("bridge:{name}"),
        },
        CapabilityProvider::RuntimeComponent { name } => format!("runtime:{name}"),
    }
}

/// Error returned when capability verification fails.
#[derive(Debug, Clone, Error)]
pub enum CapabilityError {
    /// The same capability ID is already registered.
    #[error("{message}")]
    AlreadyRegistered {
        capability_id: CapabilityId,
        message: String,
    },
    /// The requested capability ID is not registered.
    #[error("{message}")]
    NotRegistered {
        capability_id: CapabilityId,
        message: String,
    },
    /// The required stage and actual stage do not match.
    #[error("{message}")]
    StageViolation {
        capability_id: CapabilityId,
        required: StageRequirement,
        actual: StageId,
        descriptor: Option<Box<CapabilityDescriptor>>,
        message: String,
    },
    /// The capability's effect scope lacks a required effect.
    #[error("{message}")]
    EffectScopeMismatch {
        capability_id: CapabilityId,
        required_stage: StageRequirement,
        actual_stage: StageId,
        descriptor: Option<Box<CapabilityDescriptor>>,
        required_effects: Box<[String]>,
        missing_effects: Box<[String]>,
        message: String,
    },
    /// The contract requirement and manifest declaration are inconsistent.
    #[error("{message}")]
    ContractViolation {
        capability_id: CapabilityId,
        manifest_path: Option<Box<PathBuf>>,
        source_span: Option<Box<CapabilityContractSpan>>,
        descriptor: Option<Box<CapabilityDescriptor>>,
        message: String,
    },
    /// Verification cannot continue because the manifest could not be read.
    #[error("{message}")]
    ManifestLoadFailure {
        manifest_path: Option<Box<PathBuf>>,
        #[source]
        source: Box<ManifestCapabilityError>,
        message: String,
    },
}

impl CapabilityError {
    /// Constructs a duplicate registration error.
    fn already_registered(capability_id: impl Into<String>) -> Self {
        let capability_id = capability_id.into();
        let message = format!("capability '{capability_id}' is already registered");
        CapabilityError::AlreadyRegistered {
            capability_id,
            message,
        }
    }

    /// Constructs an unregistered capability error.
    fn not_registered(capability_id: impl Into<String>) -> Self {
        let capability_id = capability_id.into();
        let message = format!("capability '{capability_id}' is not registered");
        CapabilityError::NotRegistered {
            capability_id,
            message,
        }
    }

    /// Constructs a stage mismatch error.
    pub fn stage_violation(
        capability_id: impl Into<String>,
        required: StageRequirement,
        actual: StageId,
        descriptor: Option<CapabilityDescriptor>,
    ) -> Self {
        let capability_id = capability_id.into();
        let message = format!(
            "capability '{capability_id}' requires {} but runtime is {}",
            requirement_description(required),
            actual.as_str()
        );
        CapabilityError::StageViolation {
            capability_id,
            required,
            actual,
            descriptor: descriptor.map(Box::new),
            message,
        }
    }

    /// Constructs a missing effect scope error.
    pub fn effect_scope_mismatch(
        capability_id: impl Into<String>,
        required_stage: StageRequirement,
        actual_stage: StageId,
        descriptor: Option<CapabilityDescriptor>,
        required_effects: Vec<String>,
        missing_effects: Vec<String>,
    ) -> Self {
        let capability_id = capability_id.into();
        let message = format!(
            "capability '{capability_id}' is missing required effects: {}",
            missing_effects.join(", ")
        );
        CapabilityError::EffectScopeMismatch {
            capability_id,
            required_stage,
            actual_stage,
            descriptor: descriptor.map(Box::new),
            required_effects: required_effects.into_boxed_slice(),
            missing_effects: missing_effects.into_boxed_slice(),
            message,
        }
    }

    /// Constructs a contract violation error.
    fn contract_violation(
        capability_id: impl Into<String>,
        manifest_path: Option<PathBuf>,
        source_span: Option<CapabilityContractSpan>,
        descriptor: Option<CapabilityDescriptor>,
        message: impl Into<String>,
    ) -> Self {
        CapabilityError::ContractViolation {
            capability_id: capability_id.into(),
            manifest_path: manifest_path.map(Box::new),
            source_span: source_span.map(Box::new),
            descriptor: descriptor.map(Box::new),
            message: message.into(),
        }
    }

    /// Constructs a manifest read error.
    fn manifest_load_failure(
        manifest_path: Option<PathBuf>,
        source: ManifestCapabilityError,
    ) -> Self {
        let message = format!("unable to load manifest capabilities: {source}");
        CapabilityError::ManifestLoadFailure {
            manifest_path: manifest_path.map(Box::new),
            source: Box::new(source),
            message,
        }
    }

    /// Returns the diagnostic code.
    pub fn code(&self) -> &'static str {
        match self {
            CapabilityError::AlreadyRegistered { .. } => "runtime.capability.already_registered",
            CapabilityError::NotRegistered { .. } => "runtime.capability.unknown",
            CapabilityError::StageViolation { .. } => "capability.stage.mismatch",
            CapabilityError::EffectScopeMismatch { .. } => "capability.effect_scope.mismatch",
            CapabilityError::ContractViolation { .. } => "config.manifest.capability_contract",
            CapabilityError::ManifestLoadFailure { .. } => "config.manifest.capability_contract",
        }
    }

    /// Returns the detailed display message.
    pub fn detail(&self) -> &str {
        match self {
            CapabilityError::AlreadyRegistered { message, .. } => message,
            CapabilityError::NotRegistered { message, .. } => message,
            CapabilityError::StageViolation { message, .. } => message,
            CapabilityError::EffectScopeMismatch { message, .. } => message,
            CapabilityError::ContractViolation { message, .. } => message,
            CapabilityError::ManifestLoadFailure { message, .. } => message,
        }
    }

    /// Returns the observed stage.
    pub fn actual_stage(&self) -> Option<StageId> {
        match self {
            CapabilityError::StageViolation { actual, .. } => Some(*actual),
            CapabilityError::EffectScopeMismatch { actual_stage, .. } => Some(*actual_stage),
            _ => None,
        }
    }

    /// Returns the associated capability descriptor.
    pub fn descriptor(&self) -> Option<&CapabilityDescriptor> {
        match self {
            // Copy capability information into `effects.contract.stage_mismatch` from Core Diagnostics section 3-6.
            CapabilityError::StageViolation { descriptor, .. } => descriptor.as_deref(),
            CapabilityError::EffectScopeMismatch { descriptor, .. } => descriptor.as_deref(),
            CapabilityError::ContractViolation { descriptor, .. } => descriptor.as_deref(),
            _ => None,
        }
    }

    /// Returns the missing effects.
    pub fn missing_effects(&self) -> Option<&[String]> {
        match self {
            CapabilityError::EffectScopeMismatch {
                missing_effects, ..
            } => Some(missing_effects),
            _ => None,
        }
    }

    /// Returns the required effects.
    pub fn required_effects(&self) -> Option<&[String]> {
        match self {
            CapabilityError::EffectScopeMismatch {
                required_effects, ..
            } => Some(required_effects),
            _ => None,
        }
    }
}

/// Formats the stage requirement for human readers.
fn requirement_description(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) => format!("exact {}", stage.as_str()),
        StageRequirement::AtLeast(stage) => format!("at least {}", stage.as_str()),
    }
}

/// Converts the stage requirement into an audit metadata label.
fn stage_requirement_label(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) => stage.as_str().into(),
        StageRequirement::AtLeast(stage) => format!("at_least {}", stage.as_str()),
    }
}

/// Extracts required effects missing from the actual scope.
fn missing_effects<I>(required: &[String], actual_scope: I) -> Option<Vec<String>>
where
    I: IntoIterator<Item = EffectTag>,
{
    if required.is_empty() {
        return None;
    }
    let actual: HashSet<_> = actual_scope.into_iter().collect();
    let missing: Vec<String> = required
        .iter()
        .filter(|effect| !actual.contains(*effect))
        .cloned()
        .collect();
    if missing.is_empty() {
        None
    } else {
        Some(missing)
    }
}

/// Resets the singleton state for testing.
pub fn reset_for_tests() {
    let _test_guard = REGISTRY_TEST_LOCK.write().unwrap();
    reset_for_tests_inner();
}

/// Clears the singleton without freeing the instance, which other tests may still reference.
fn reset_for_tests_inner() {
    REGISTRY.write().unwrap().take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_history_keeps_only_recent_events() {
        let registry = CapabilityRegistry::new();
        let record = |index: usize| {
            let envelope = AuditEnvelope::from_parts(JsonMap::new(), None, None, None);
            registry.record_capability_audit_event(AuditEvent::new(index.to_string(), envelope));
        };
        let timestamps = |events: Vec<AuditEvent>| {
            events
                .into_iter()
                .map(|event| event.timestamp.parse::<usize>().unwrap())
                .collect::<Vec<_>>()
        };
        let total = AUDIT_HISTORY_LIMIT + 10;

        (0..AUDIT_HISTORY_LIMIT).for_each(record);
        assert_eq!(registry.capability_checks().len(), AUDIT_HISTORY_LIMIT);
        assert_eq!(timestamps(registry.capability_checks())[0], 0);

        (AUDIT_HISTORY_LIMIT..total).for_each(record);
        assert_eq!(registry.recorded_capability_checks(), total);
        assert_eq!(
            timestamps(registry.capability_checks()),
            (10..total).collect::<Vec<_>>()
        );
        // A position that has been discarded yields every retained event.
        assert_eq!(
            timestamps(registry.capability_checks_since(3)),
            (10..total).collect::<Vec<_>>()
        );
        assert_eq!(
            timestamps(registry.capability_checks_since(total - 2)),
            [total - 2, total - 1]
        );
        assert!(registry.capability_checks_since(total).is_empty());
    }

    #[test]
    fn registry_returns_same_instance() {
        let _test_guard = REGISTRY_TEST_LOCK.read().unwrap();
        let first = CapabilityRegistry::registry_without_test_lock() as *const CapabilityRegistry;
        let second = CapabilityRegistry::registry_without_test_lock() as *const CapabilityRegistry;
        assert_eq!(first, second);
    }

    #[test]
    fn reset_for_tests_clears_instance() {
        let first = CapabilityRegistry::registry();
        let baseline = first.handles_all().len();
        first
            .register(memory_capability(
                "test.reset-temp",
                StageId::Beta,
                &["ffi"],
            ))
            .expect("temporary capability registration should succeed");
        assert_eq!(first.handles_all().len(), baseline + 1);

        {
            let _test_guard = REGISTRY_TEST_LOCK.write().unwrap();
            reset_for_tests_inner();
        }
        let second = CapabilityRegistry::registry();
        assert_eq!(second.handles_all().len(), baseline);
        assert!(second.get("test.reset-temp").is_err());
    }

    #[test]
    fn native_embedding_capabilities_include_security_audit_and_unsafe() {
        let handles = builtin_capabilities();
        for id in ["native.asm", "native.llvm_ir"] {
            let descriptor = handles
                .iter()
                .map(CapabilityHandle::descriptor)
                .find(|descriptor| descriptor.id == id)
                .unwrap_or_else(|| panic!("missing builtin capability: {id}"));
            let expected_stage = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                StageId::Stable
            } else {
                StageId::Experimental
            };
            assert_eq!(descriptor.stage(), expected_stage);
            for effect in ["unsafe", "security", "audit"] {
                assert!(
                    descriptor.effect_scope().contains(effect),
                    "{id} must include {effect}: {:?}",
                    descriptor.effect_scope()
                );
            }
        }
    }
}
