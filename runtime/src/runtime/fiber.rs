//! Connects runtime fiber execution to auditing.
//!
//! Records fiber state and scheduler information in audit logs and exposes the
//! current context and effect stack to FFI.

use serde_json::{Map as JsonMap, Value};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::audit::{AuditEnvelope, AuditEvent, AuditEventKind};
use crate::capability::registry::CapabilityRegistry;
use crate::stage::{StageId, StageRequirement};
use std::os::raw::c_int;

/// Fiber execution state.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiberStatus {
    /// Running.
    Running = 0,
    /// Suspended and waiting to resume.
    Suspended = 1,
    /// Finished.
    Done = 2,
}

/// Shared fiber context.
#[repr(C)]
#[derive(Debug)]
pub struct FiberContext {
    /// Fiber ID.
    pub fiber_id: u64,
    /// Pointer to the effect stack.
    pub effect_stack: *mut c_void,
    /// Execution state.
    pub status: FiberStatus,
}

/// Identifier for a null result.
const RESULT_KIND_NULL: u32 = 0;
/// Identifier for a result with a value.
const RESULT_KIND_VALUE: u32 = 1;

/// Shared registry of fiber start times by fiber ID.
static FIBER_START_TIMES: OnceLock<Mutex<HashMap<u64, Instant>>> = OnceLock::new();

/// Initializes and returns the fiber start-time registry.
fn fiber_start_times() -> &'static Mutex<HashMap<u64, Instant>> {
    FIBER_START_TIMES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Records when a fiber starts.
fn record_fiber_start(fiber_id: u64) {
    if fiber_id == 0 {
        return;
    }
    let mut map = fiber_start_times()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    map.insert(fiber_id, Instant::now());
}

/// Gets the elapsed time in milliseconds and removes the record.
fn take_fiber_elapsed_ms(fiber_id: u64) -> u64 {
    if fiber_id == 0 {
        return 0;
    }
    let mut map = fiber_start_times()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let Some(start) = map.remove(&fiber_id) else {
        return 0;
    };
    let elapsed = start.elapsed().as_millis();
    if elapsed > u128::from(u64::MAX) {
        u64::MAX
    } else {
        elapsed as u64
    }
}

/// Returns the audit label for the fiber state.
fn status_label(status: FiberStatus) -> &'static str {
    match status {
        FiberStatus::Running => "running",
        FiberStatus::Suspended => "suspended",
        FiberStatus::Done => "done",
    }
}

/// Returns the label for the fiber result kind.
fn result_kind_label(kind: u32) -> &'static str {
    match kind {
        RESULT_KIND_VALUE => "value",
        RESULT_KIND_NULL => "null",
        _ => "unknown",
    }
}

extern "C" {
    /// Gets the context of the currently running fiber.
    fn reml_fiber_current() -> *mut FiberContext;
    /// Switches execution to the specified fiber.
    fn reml_fiber_switch(next: *mut FiberContext) -> *mut FiberContext;
    /// Gets the current effect stack.
    fn reml_effect_stack_current() -> *mut c_void;
    /// Enables or disables fiber thread-local storage.
    fn reml_fiber_set_tls_enabled(enabled: c_int);
    /// Destroys the fiber handle associated with the thread.
    fn reml_thread_fiber_drop(fiber_handle: *mut c_void);
}

/// Gets the currently running fiber.
///
/// Looks up the fiber context in runtime-managed thread-local state.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::current_fiber;
/// let fiber = current_fiber();
/// # let _ = fiber;
/// ```
///
/// # Notes
///
/// - The returned pointer is borrowed.
/// - The result is tied to the runtime's thread-local state.
pub fn current_fiber() -> *mut FiberContext {
    unsafe { reml_fiber_current() }
}

/// Switches to the specified fiber.
///
/// Transfers execution to the supplied fiber context and returns the previous fiber.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::{current_fiber, switch_fiber};
/// let current = current_fiber();
/// let previous = switch_fiber(current);
/// # let _ = previous;
/// ```
///
/// # Notes
///
/// - The input and returned pointers are borrowed.
/// - The target fiber must have a valid context.
///
/// # Safety
///
/// - `next` must point to a live runtime-managed [`FiberContext`].
pub unsafe fn switch_fiber(next: *mut FiberContext) -> *mut FiberContext {
    unsafe { reml_fiber_switch(next) }
}

/// Gets the current effect stack.
///
/// Returns a pointer to the effect stack held by the runtime.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::current_effect_stack;
/// let stack = current_effect_stack();
/// # let _ = stack;
/// ```
///
/// # Notes
///
/// - The returned pointer is borrowed.
/// - The result is tied to the running fiber.
pub fn current_effect_stack() -> *mut c_void {
    unsafe { reml_effect_stack_current() }
}

/// Enables or disables fiber thread-local storage.
///
/// Controls whether fiber execution state is stored in thread-local storage.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::set_tls_enabled;
/// set_tls_enabled(true);
/// ```
///
/// # Notes
///
/// - The setting applies to the current thread.
pub fn set_tls_enabled(enabled: bool) {
    unsafe {
        reml_fiber_set_tls_enabled(if enabled { 1 } else { 0 });
    }
}

/// Destroys a fiber handle.
///
/// Releases the fiber resources held by the runtime.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::drop_fiber;
/// # let handle = std::ptr::null_mut();
/// drop_fiber(handle);
/// ```
///
/// # Notes
///
/// - The runtime must already own the supplied handle.
///
/// # Safety
///
/// - `handle` must be a live fiber handle created by the runtime.
pub unsafe fn drop_fiber(handle: *mut c_void) {
    unsafe {
        reml_thread_fiber_drop(handle);
    }
}

#[no_mangle]
/// Records the fiber's start time.
///
/// Stores the start time by fiber ID for elapsed-time audit metrics.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_mark_started;
/// reml_fiber_mark_started(1);
/// ```
///
/// # Notes
///
/// - Skips fiber ID 0.
pub extern "C" fn reml_fiber_mark_started(fiber_id: u64) {
    record_fiber_start(fiber_id);
}

#[export_name = "reml_std_system_audit_fiber_queue_depth"]
/// Audits the fiber scheduler queue depth.
///
/// Sends the scheduler state to the audit log for observability.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_audit_queue_depth;
/// reml_fiber_audit_queue_depth(3, 0);
/// ```
///
/// # Notes
///
/// - Omits scheduler ID 0 from the audit metadata.
pub extern "C" fn reml_fiber_audit_queue_depth(depth: usize, scheduler_id: u64) {
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(
            AuditEventKind::Custom("fiber.queue_depth".into())
                .as_str()
                .into_owned(),
        ),
    );
    metadata.insert("event.domain".into(), Value::String("runtime.fiber".into()));
    metadata.insert(
        "fiber.queue_depth".into(),
        Value::Number(serde_json::Number::from(depth as u64)),
    );
    if scheduler_id != 0 {
        metadata.insert(
            "fiber.scheduler".into(),
            Value::Number(serde_json::Number::from(scheduler_id)),
        );
    }
    metadata.insert(
        "capability.id".into(),
        Value::String("runtime.fiber".into()),
    );
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("runtime.fiber".into()));
    let event = AuditEvent::new(timestamp, envelope);
    CapabilityRegistry::registry().record_audit_event(event);
}

#[no_mangle]
/// Records a fiber stage mismatch.
///
/// Emits an audit event if the capability's stage does not meet the requirement.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_runtime_emit_fiber_stage_mismatch;
/// let _ = reml_runtime_emit_fiber_stage_mismatch();
/// ```
///
/// # Notes
///
/// - Returns 0 when validation succeeds.
/// - Returns 1 and records an audit event when a mismatch is detected.
pub extern "C" fn reml_runtime_emit_fiber_stage_mismatch() -> i32 {
    let capability = "runtime.fiber";
    let requirement = StageRequirement::AtLeast(StageId::Experimental);
    let required_effects = vec!["fiber".to_string(), "runtime".to_string()];
    let registry = CapabilityRegistry::registry();
    let error = match registry.verify_capability_stage(capability, requirement, &required_effects) {
        Ok(_) => return 0,
        Err(err) => err,
    };
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(
            AuditEventKind::Custom("effects.contract.stage_mismatch".into())
                .as_str()
                .into_owned(),
        ),
    );
    metadata.insert("event.domain".into(), Value::String("runtime.fiber".into()));
    metadata.insert("effect.capability".into(), Value::String(capability.into()));
    metadata.insert(
        "effect.stage.required".into(),
        Value::String(stage_requirement_label(requirement)),
    );
    match error.actual_stage() {
        Some(actual) => {
            metadata.insert(
                "effect.stage.actual".into(),
                Value::String(actual.as_str().into()),
            );
            metadata.insert(
                "effect.actual_capabilities".into(),
                Value::Array(vec![Value::String(capability.into())]),
            );
        }
        None => {
            metadata.insert(
                "effect.stage.actual".into(),
                Value::String("unknown".into()),
            );
            metadata.insert(
                "effect.actual_capabilities".into(),
                Value::Array(Vec::new()),
            );
        }
    }
    metadata.insert(
        "effect.required_capabilities".into(),
        Value::Array(vec![Value::String(capability.into())]),
    );
    if !required_effects.is_empty() {
        metadata.insert(
            "effect.required_effects".into(),
            Value::Array(
                required_effects
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
    }
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("runtime.fiber".into()));
    let event = AuditEvent::new(timestamp, envelope);
    CapabilityRegistry::registry().record_audit_event(event);
    1
}

/// Converts a stage requirement into an audit label.
fn stage_requirement_label(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) => stage.as_str().into(),
        StageRequirement::AtLeast(stage) => format!("at_least {}", stage.as_str()),
    }
}

/// Builds and emits shared fiber audit event metadata.
#[derive(Debug, Clone, Default)]
struct FiberEventContext {
    parent_id: Option<u64>,
    scheduler_id: u64,
    resume_id: u64,
    join_target_id: u64,
    effect_stack: Option<u64>,
    status: Option<FiberStatus>,
    result_kind: Option<u32>,
    elapsed_ms: Option<u64>,
    queue_depth: Option<usize>,
}

fn record_fiber_event(kind: &str, fiber_id: u64, ctx: FiberEventContext) {
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(AuditEventKind::Custom(kind.into()).as_str().into_owned()),
    );
    metadata.insert("event.domain".into(), Value::String("runtime.fiber".into()));
    metadata.insert(
        "fiber.id".into(),
        Value::Number(serde_json::Number::from(fiber_id)),
    );
    if let Some(parent) = ctx.parent_id {
        metadata.insert(
            "fiber.parent".into(),
            Value::Number(serde_json::Number::from(parent)),
        );
    }
    if ctx.scheduler_id != 0 {
        metadata.insert(
            "fiber.scheduler".into(),
            Value::Number(serde_json::Number::from(ctx.scheduler_id)),
        );
    }
    if ctx.resume_id != 0 {
        metadata.insert(
            "fiber.resume_id".into(),
            Value::Number(serde_json::Number::from(ctx.resume_id)),
        );
    }
    if ctx.join_target_id != 0 {
        metadata.insert(
            "fiber.join.target".into(),
            Value::Number(serde_json::Number::from(ctx.join_target_id)),
        );
    }
    if let Some(stack) = ctx.effect_stack {
        if stack != 0 {
            metadata.insert(
                "fiber.effect_stack".into(),
                Value::String(format!("0x{stack:x}")),
            );
        }
    }
    if let Some(status) = ctx.status {
        metadata.insert(
            "fiber.status".into(),
            Value::String(status_label(status).into()),
        );
    }
    if let Some(kind) = ctx.result_kind {
        metadata.insert(
            "fiber.result_kind".into(),
            Value::String(result_kind_label(kind).into()),
        );
    }
    if let Some(elapsed) = ctx.elapsed_ms {
        metadata.insert(
            "fiber.elapsed_ms".into(),
            Value::Number(serde_json::Number::from(elapsed)),
        );
    }
    if let Some(depth) = ctx.queue_depth {
        metadata.insert(
            "fiber.queue_depth".into(),
            Value::Number(serde_json::Number::from(depth as u64)),
        );
    }
    metadata.insert(
        "capability.id".into(),
        Value::String("runtime.fiber".into()),
    );
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("runtime.fiber".into()));
    let event = AuditEvent::new(timestamp, envelope);
    CapabilityRegistry::registry().record_audit_event(event);
}

#[export_name = "reml_std_system_audit_fiber_spawned"]
/// Records a fiber creation audit event.
///
/// Preserves the spawn ID and scheduler information in the audit metadata.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_audit_spawned;
/// reml_fiber_audit_spawned(1, 0, 0, 0, 0);
/// ```
///
/// # Notes
///
/// - Includes `parent_id` even when there is no parent fiber.
pub extern "C" fn reml_fiber_audit_spawned(
    fiber_id: u64,
    parent_id: u64,
    scheduler_id: u64,
    resume_id: u64,
    effect_stack: u64,
) {
    record_fiber_event(
        "fiber.spawned",
        fiber_id,
        FiberEventContext {
            parent_id: Some(parent_id),
            scheduler_id,
            resume_id,
            effect_stack: Some(effect_stack),
            ..FiberEventContext::default()
        },
    );
}

#[export_name = "reml_std_system_audit_fiber_yielded"]
/// Records a fiber yield audit event.
///
/// Reports the queue depth and resumption ID at the time of yield.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_audit_yielded;
/// reml_fiber_audit_yielded(1, 0, 0, 2);
/// ```
///
/// # Notes
///
/// - Use the queue depth observed by the scheduler.
pub extern "C" fn reml_fiber_audit_yielded(
    fiber_id: u64,
    scheduler_id: u64,
    resume_id: u64,
    queue_depth: usize,
) {
    record_fiber_event(
        "fiber.yielded",
        fiber_id,
        FiberEventContext {
            scheduler_id,
            resume_id,
            queue_depth: Some(queue_depth),
            ..FiberEventContext::default()
        },
    );
}

#[export_name = "reml_std_system_audit_fiber_completed"]
/// Records a fiber completion audit event.
///
/// Records the final state, result kind, and execution time.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::{reml_fiber_audit_completed, FiberStatus};
/// reml_fiber_audit_completed(1, 0, 0, FiberStatus::Done, 0);
/// ```
///
/// # Notes
///
/// - Elapsed time is measured from the start recorded by [`reml_fiber_mark_started`].
pub extern "C" fn reml_fiber_audit_completed(
    fiber_id: u64,
    scheduler_id: u64,
    resume_id: u64,
    status: FiberStatus,
    result_kind: u32,
) {
    let elapsed_ms = Some(take_fiber_elapsed_ms(fiber_id));
    record_fiber_event(
        "fiber.completed",
        fiber_id,
        FiberEventContext {
            scheduler_id,
            resume_id,
            status: Some(status),
            result_kind: Some(result_kind),
            elapsed_ms,
            ..FiberEventContext::default()
        },
    );
}

#[export_name = "reml_std_system_audit_fiber_parked"]
/// Records a fiber park audit event.
///
/// Includes the join target and queue depth.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_audit_parked;
/// reml_fiber_audit_parked(1, 0, 0, 0, 1);
/// ```
///
/// # Notes
///
/// - Omits join target ID 0 from the audit metadata.
pub extern "C" fn reml_fiber_audit_parked(
    fiber_id: u64,
    scheduler_id: u64,
    resume_id: u64,
    join_target_id: u64,
    queue_depth: usize,
) {
    record_fiber_event(
        "fiber.parked",
        fiber_id,
        FiberEventContext {
            scheduler_id,
            resume_id,
            join_target_id,
            queue_depth: Some(queue_depth),
            ..FiberEventContext::default()
        },
    );
}

#[export_name = "reml_std_system_audit_fiber_woken"]
/// Records a fiber wake audit event.
///
/// Reports the join target and queue depth at the time of resumption.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_audit_woken;
/// reml_fiber_audit_woken(1, 0, 0, 0, 1);
/// ```
///
/// # Notes
///
/// - Omits join target ID 0 from the audit metadata.
pub extern "C" fn reml_fiber_audit_woken(
    fiber_id: u64,
    scheduler_id: u64,
    resume_id: u64,
    join_target_id: u64,
    queue_depth: usize,
) {
    record_fiber_event(
        "fiber.woken",
        fiber_id,
        FiberEventContext {
            scheduler_id,
            resume_id,
            join_target_id,
            queue_depth: Some(queue_depth),
            ..FiberEventContext::default()
        },
    );
}

#[export_name = "reml_std_system_audit_fiber_dropped"]
/// Records a fiber drop audit event.
///
/// Reports that the scheduler discarded the fiber.
///
/// # Examples
///
/// ```ignore
/// # use reml_runtime::runtime::fiber::reml_fiber_audit_dropped;
/// reml_fiber_audit_dropped(1, 0, 0, 0);
/// ```
///
/// # Notes
///
/// - Pass a result kind identifier, such as `RESULT_KIND_NULL`.
pub extern "C" fn reml_fiber_audit_dropped(
    fiber_id: u64,
    scheduler_id: u64,
    resume_id: u64,
    result_kind: u32,
) {
    record_fiber_event(
        "fiber.dropped",
        fiber_id,
        FiberEventContext {
            scheduler_id,
            resume_id,
            result_kind: Some(result_kind),
            ..FiberEventContext::default()
        },
    );
}
