//! Bridge for the `std.system.runtime` and `std.system.inspect` facades.
//!
//! Groups public runtime APIs behind one import path, including
//! [`CapabilityGuard`](crate::runtime::api::CapabilityGuard), `platform_info()`, and the probe and inspect views
//! from their providers. Phase M-3 defines this module as the facade for re-exporting
//! capability probes and the registry, platform and target information,
//! and inspect metrics. Their provider modules own the implementation
//! details and canonical types.
//!
//! `platform_info()` exposes [`PlatformInfo`](crate::system::env::PlatformInfo) through a bridge
//! that combines `system/platform_info_lane.rs` and
//! `platform/target_lane.rs`.

use std::ffi::CStr;
use std::os::raw::c_char;

use crate::{
    audit::{AuditEnvelope, AuditEvent, AuditEventKind},
    capability::{
        handle::CapabilityHandleKind,
        registry::{CapabilityError, CapabilityRegistry},
    },
    run_config::{stream_extension, RunConfig, StreamRunConfigExtension},
    stage::{StageId, StageRequirement},
    system::env::PlatformInfo,
};
use serde_json::{Map as JsonMap, Number, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::runtime::task_scope;

#[path = "capability_check_lane.rs"]
mod capability_check_lane;
#[path = "capability_probe_lane.rs"]
mod capability_probe_lane;
#[path = "runtime_bridge_lane.rs"]
mod runtime_bridge_lane;

pub(crate) use capability_check_lane::{
    check_capability_for_launch, check_registered_capability_for_launch, CapabilityCheckErrorKind,
    CapabilityCheckFailure, TCP_CONNECT_CAPABILITY,
};
pub use capability_probe_lane::{
    has_capability, runtime_capabilities, stream_runtime, stream_runtime_extension,
    CheckpointCapability, FeederCapability, FlowCapability, RuntimeCapabilityView,
    StreamRuntimeCapability,
};
pub use runtime_bridge_lane::{
    execution_metrics_registry, execution_metrics_resolved_limits, execution_metrics_root_scope,
    execution_metrics_sub_scope, execution_scope_view, public_execution_metrics_registry,
    public_execution_metrics_resolved_limits, public_execution_metrics_scope,
    public_execution_metrics_sub_scope, resource_limit_digest, ExecutionMetricsRegistryView,
    ExecutionMetricsResolvedLimitsView, ExecutionMetricsScope, ExecutionMetricsScopeView,
    MetricsRegistry, ResourceLimitDigest,
};

/// Platform information returned by `std.system.runtime.platform_info`.
pub fn platform_info() -> PlatformInfo {
    PlatformInfo::from_current()
}

/// Guard that records the result of a capability check.
///
/// Stores the conditions requested by the caller and the result from `CapabilityRegistry`.
/// Use [`CapabilityGuard::satisfies`] to check whether the requirement was met.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::api::guard_capability;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let guard = guard_capability(
///     "runtime.async",
///     StageRequirement::AtLeast(StageId::Stable),
///     &["io.async"],
/// )
/// .expect("capability denied");
/// assert!(guard.satisfies());
/// ```
///
/// # Notes
///
/// - The guard is `Copy` and needs no ownership management after acquisition.
/// - The guard has no mutable references and supports concurrent shared reads.
#[derive(Debug, Clone, Copy)]
pub struct CapabilityGuard {
    /// Capability ID that was checked.
    capability: &'static str,
    /// Stage requirement requested by the caller.
    requirement: StageRequirement,
    /// Stage that was accepted.
    actual_stage: StageId,
}

impl CapabilityGuard {
    /// Returns the capability ID that was checked.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::api::guard_capability;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let guard = guard_capability(
    ///     "runtime.async",
    ///     StageRequirement::AtLeast(StageId::Stable),
    ///     &["io.async"],
    /// )
    /// .expect("capability denied");
    /// assert_eq!(guard.capability(), "runtime.async");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string slice.
    pub fn capability(&self) -> &'static str {
        self.capability
    }

    /// Returns the requested stage requirement.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::api::guard_capability;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let guard = guard_capability(
    ///     "runtime.async",
    ///     StageRequirement::AtLeast(StageId::Stable),
    ///     &["io.async"],
    /// )
    /// .expect("capability denied");
    /// let _ = guard.requirement();
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a copy owned by the caller.
    pub fn requirement(&self) -> StageRequirement {
        self.requirement
    }

    /// Returns the stage that passed validation.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::api::guard_capability;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let guard = guard_capability(
    ///     "runtime.async",
    ///     StageRequirement::AtLeast(StageId::Stable),
    ///     &["io.async"],
    /// )
    /// .expect("capability denied");
    /// let _ = guard.actual_stage();
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a copy owned by the caller.
    pub fn actual_stage(&self) -> StageId {
        self.actual_stage
    }

    /// Checks whether the stage requirement was met.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_runtime::runtime::api::guard_capability;
    /// use reml_runtime::stage::{StageId, StageRequirement};
    ///
    /// let guard = guard_capability(
    ///     "runtime.async",
    ///     StageRequirement::AtLeast(StageId::Stable),
    ///     &["io.async"],
    /// )
    /// .expect("capability denied");
    /// let _ = guard.satisfies();
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows the guard for the check.
    pub fn satisfies(&self) -> bool {
        self.requirement.matches(self.actual_stage)
    }
}

/// Capability validation entry point for the `std.system.runtime` facade.
///
/// Checks the required stage and effect tags against the [`CapabilityRegistry`]
/// and returns the validation result as a [`CapabilityGuard`].
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::api::guard_capability;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let _ = guard_capability(
///     "runtime.async",
///     StageRequirement::AtLeast(StageId::Stable),
///     &["io.async"],
/// );
/// ```
///
/// # Errors
///
/// Returns a [`CapabilityError`] if the capability is unregistered
/// or if the stage requirement is unmet.
///
/// # Notes
///
/// - `required_effects` is borrowed only for the duration of the call.
/// - The runtime result depends on the state of the global registry.
pub fn guard_capability(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
) -> Result<CapabilityGuard, CapabilityError> {
    let effects = required_effects
        .iter()
        .map(|effect| effect.to_string())
        .collect::<Vec<_>>();
    guard_capability_inner(capability, requirement, effects)
}

/// Checks a capability against a dynamically constructed set of effect tags.
///
/// Use this helper when `required_effects` contains owned strings.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::api::guard_capability_with_owned_effects;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let effects = vec!["io.async".to_string()];
/// let _ = guard_capability_with_owned_effects(
///     "runtime.async",
///     StageRequirement::AtLeast(StageId::Stable),
///     &effects,
/// );
/// ```
///
/// # Errors
///
/// Returns a [`CapabilityError`] if the capability is unregistered
/// or if the stage requirement is unmet.
///
/// # Notes
///
/// - Clones `required_effects` without taking ownership from the caller.
pub fn guard_capability_with_owned_effects(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[String],
) -> Result<CapabilityGuard, CapabilityError> {
    guard_capability_inner(capability, requirement, required_effects.to_vec())
}

/// Validates the capability used by the I/O facade.
///
/// Wraps `guard_capability` for I/O APIs.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::api::guard_io_capability;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let _ = guard_io_capability(
///     "runtime.io",
///     StageRequirement::AtLeast(StageId::Stable),
///     &["io.file"],
/// );
/// ```
///
/// # Errors
///
/// Returns a [`CapabilityError`] if the capability is unregistered
/// or if the stage requirement is unmet.
///
/// # Notes
///
/// - `required_effects` is borrowed only for the duration of the call.
pub fn guard_io_capability(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
) -> Result<CapabilityGuard, CapabilityError> {
    guard_capability(capability, requirement, required_effects)
}

/// Validates the capability used by the time facade.
///
/// Wraps `guard_capability` for time APIs.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::api::guard_time_capability;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let _ = guard_time_capability(
///     "runtime.time",
///     StageRequirement::AtLeast(StageId::Stable),
///     &["time.clock"],
/// );
/// ```
///
/// # Errors
///
/// Returns a [`CapabilityError`] if the capability is unregistered
/// or if the stage requirement is unmet.
///
/// # Notes
///
/// - `required_effects` is borrowed only for the duration of the call.
pub fn guard_time_capability(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
) -> Result<CapabilityGuard, CapabilityError> {
    guard_capability(capability, requirement, required_effects)
}

/// Validates the capability used by the `std.concurrency.task` facade.
///
/// Wraps `guard_capability` for async execution APIs.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::runtime::api::guard_async_capability;
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let _ = guard_async_capability(
///     "runtime.async",
///     StageRequirement::AtLeast(StageId::Stable),
///     &["io.async"],
/// );
/// ```
///
/// # Errors
///
/// Returns a [`CapabilityError`] if the capability is unregistered
/// or if the stage requirement is unmet.
///
/// # Notes
///
/// - `required_effects` is borrowed only for the duration of the call.
pub fn guard_async_capability(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
) -> Result<CapabilityGuard, CapabilityError> {
    guard_capability(capability, requirement, required_effects)
}

/// Validates the capability used by the `std.net` facade.
pub fn guard_net_capability(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
) -> Result<CapabilityGuard, CapabilityError> {
    guard_capability(capability, requirement, required_effects)
}

/// Queries the capability registry and converts the result to a guard.
fn guard_capability_inner(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: Vec<String>,
) -> Result<CapabilityGuard, CapabilityError> {
    let registry = CapabilityRegistry::registry();
    registry
        .verify_capability_stage(capability, requirement, &required_effects)
        .map(|actual_stage| CapabilityGuard {
            capability,
            requirement,
            actual_stage,
        })
}

/// Effect tags eligible for parallel resumption.
const PARALLEL_RESUME_ALLOWED_EFFECTS: [&str; 1] = ["effect.async.await"];
/// Effect tags eligible for thread resumption.
const THREAD_RESUME_ALLOWED_EFFECTS: [&str; 2] = ["Thread::yield", "Thread::join"];

/// Records the reentrant resumption decision in the audit log.
fn record_parallel_resume_audit(
    effect: &str,
    allowed: bool,
    guard: &'static str,
    requirement: StageRequirement,
    required_effects: &[String],
    outcome: Option<Result<(), &CapabilityError>>,
    reason: Option<&'static str>,
) {
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(
            AuditEventKind::Custom("effects.resume.parallel".into())
                .as_str()
                .into_owned(),
        ),
    );
    metadata.insert(
        "event.domain".into(),
        Value::String("runtime.effects".into()),
    );
    metadata.insert("effect.name".into(), Value::String(effect.to_string()));
    metadata.insert(
        "effect.parallel_resume.allowed".into(),
        Value::Bool(allowed),
    );
    metadata.insert(
        "effect.parallel_resume.guard".into(),
        Value::String(guard.into()),
    );
    if let Some(reason) = reason {
        metadata.insert(
            "effect.parallel_resume.reason".into(),
            Value::String(reason.into()),
        );
    }
    metadata.insert(
        "effect.parallel_resume.stage.required".into(),
        Value::String(match requirement {
            StageRequirement::Exact(stage) => stage.as_str().into(),
            StageRequirement::AtLeast(stage) => format!("at_least {}", stage.as_str()),
        }),
    );
    metadata.insert(
        "effect.parallel_resume.required_effects".into(),
        Value::Array(
            required_effects
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    let scope_id = task_scope::current();
    if scope_id != 0 {
        metadata.insert(
            "task.scope_id".into(),
            Value::Number(Number::from(scope_id)),
        );
    }
    metadata.insert("capability.id".into(), Value::String(guard.into()));
    match outcome {
        Some(Ok(())) => {
            metadata.insert("capability.result".into(), Value::String("success".into()));
        }
        Some(Err(error)) => {
            metadata.insert("capability.result".into(), Value::String("error".into()));
            metadata.insert(
                "capability.error.code".into(),
                Value::String(error.code().into()),
            );
            metadata.insert(
                "capability.error.message".into(),
                Value::String(error.detail().into()),
            );
        }
        None => {
            metadata.insert("capability.result".into(), Value::String("skipped".into()));
        }
    }
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some(guard.into()));
    let event = AuditEvent::new(timestamp, envelope);
    CapabilityRegistry::registry().record_audit_event(event);
}

/// Checks whether the effect supports reentrant resumption.
///
/// Returns 1 if the effect tag is allowed and passes capability validation.
/// Returns 0 otherwise and records the decision in the audit log.
///
/// # Examples
///
/// ```no_run
/// use std::ffi::CString;
///
/// let effect = CString::new("effect.async.await").expect("nul byte");
/// let allowed = unsafe {
///     reml_runtime::runtime::api::reml_runtime_capability_reentrant_resume_allowed(effect.as_ptr())
/// };
/// let _ = allowed;
/// ```
///
/// # Notes
///
/// - Borrows `effect` only for the duration of the call.
/// - A non-null `effect` must point to a valid NUL-terminated C string.
/// - The registry supports concurrent calls.
///
/// Audit events use the `runtime.effects` domain.
#[export_name = "reml_std_system_runtime_capability_reentrant_resume_allowed"]
///
/// # Safety
///
/// - `effect` must be null or point to a valid NUL-terminated C string.
pub unsafe extern "C" fn reml_runtime_capability_reentrant_resume_allowed(
    effect: *const c_char,
) -> i32 {
    if effect.is_null() {
        return 0;
    }
    let effect = unsafe { CStr::from_ptr(effect) };
    let effect = match effect.to_str() {
        Ok(value) => value,
        Err(_) => return 0,
    };
    if PARALLEL_RESUME_ALLOWED_EFFECTS
        .iter()
        .any(|allowed| allowed == &effect)
    {
        let registry = CapabilityRegistry::registry();
        let required_effects = vec!["io.async".to_string()];
        match registry.verify_capability_stage(
            "runtime.async",
            StageRequirement::AtLeast(StageId::Stable),
            &required_effects,
        ) {
            Ok(_) => {
                record_parallel_resume_audit(
                    effect,
                    true,
                    "runtime.async",
                    StageRequirement::AtLeast(StageId::Stable),
                    &required_effects,
                    Some(Ok(())),
                    None,
                );
                return 1;
            }
            Err(err) => {
                record_parallel_resume_audit(
                    effect,
                    false,
                    "runtime.async",
                    StageRequirement::AtLeast(StageId::Stable),
                    &required_effects,
                    Some(Err(&err)),
                    Some("capability_denied"),
                );
                return 0;
            }
        }
    }

    if THREAD_RESUME_ALLOWED_EFFECTS
        .iter()
        .any(|allowed| allowed == &effect)
    {
        let registry = CapabilityRegistry::registry();
        let required_effects = vec!["fiber".to_string(), "runtime".to_string()];
        match registry.verify_capability_stage(
            "runtime.fiber",
            StageRequirement::AtLeast(StageId::Experimental),
            &required_effects,
        ) {
            Ok(_) => {
                record_parallel_resume_audit(
                    effect,
                    true,
                    "runtime.fiber",
                    StageRequirement::AtLeast(StageId::Experimental),
                    &required_effects,
                    Some(Ok(())),
                    None,
                );
                return 1;
            }
            Err(err) => {
                record_parallel_resume_audit(
                    effect,
                    false,
                    "runtime.fiber",
                    StageRequirement::AtLeast(StageId::Experimental),
                    &required_effects,
                    Some(Err(&err)),
                    Some("capability_denied"),
                );
                return 0;
            }
        }
    }

    record_parallel_resume_audit(
        effect,
        false,
        "runtime.async",
        StageRequirement::AtLeast(StageId::Stable),
        &[],
        None,
        Some("effect_not_allowed"),
    );
    0
}
