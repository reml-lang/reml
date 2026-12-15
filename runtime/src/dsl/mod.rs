//! Minimal runtime API for `std.dsl.*`.
//!
//! Provides the objects, actors, garbage collection, and virtual machine used by Reml DSLs,
//! along with shared errors, audit interfaces, and type aliases.
//! Entry points include [`Object`](crate::dsl::Object), [`Actor`](crate::dsl::Actor), and [`Vm`](crate::dsl::Vm).
//! Register an audit hook with [`set_dsl_audit_hook`](crate::dsl::set_dsl_audit_hook).
//!
//! See `docs/spec/3-10-core-dsl-foundation.md` for the original DSL foundation design.

/// Minimal actor execution API.
pub mod actor;
/// Minimal garbage collection and root management API.
pub mod gc;
/// Object model and dispatch API.
pub mod object;
/// Minimal virtual machine and bytecode API.
pub mod vm;

use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};
pub use crate::runtime::async_bridge::ActorSystem;
pub use actor::{
    Actor, ActorDefinition, ActorError, ActorErrorKind, MailboxBridge, SupervisionBridge,
    SupervisorSpec,
};
pub use gc::{Gc, GcError, GcErrorKind, GcHeap, GcRef, GcStrategy, RootScope};
pub use object::{
    ClassBuilder, DispatchError, DispatchErrorKind, DispatchKind, DispatchTable, MethodCache,
    MethodCacheKey, MethodEntry, MethodId, Object, ObjectHandle, PrototypeBuilder,
};
pub use vm::{
    Bytecode, BytecodeBuilder, CallFrame, Vm, VmCore, VmError, VmErrorKind, VmState, VmTraceEvent,
};

/// Common result type for the DSL runtime.
pub type DslResult<T> = std::result::Result<T, DslError>;

/// Common DSL runtime error.
///
/// Normalizes internal errors to a kind and message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DslError {
    /// Error kind.
    pub kind: DslErrorKind,
    /// User-facing explanation.
    pub message: String,
    /// Stable identity of the failing callback.
    pub callback_identity: Option<String>,
    /// Deterministic policy applied after a callback panic.
    pub callback_policy: Option<String>,
}

impl DslError {
    /// Creates a `DslError` from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::{DslError, DslErrorKind};
    /// let err = DslError::new(DslErrorKind::InvalidArgument, "bad input");
    /// assert_eq!(err.kind, DslErrorKind::InvalidArgument);
    /// ```
    pub fn new(kind: DslErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            callback_identity: None,
            callback_policy: None,
        }
    }

    /// Attaches the callback identity and panic policy.
    pub fn with_callback(mut self, identity: impl Into<String>, policy: impl Into<String>) -> Self {
        self.callback_identity = Some(identity.into());
        self.callback_policy = Some(policy.into());
        self
    }
}

/// DSL runtime error kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DslErrorKind {
    /// The feature is unimplemented.
    NotImplemented,
    /// The argument format or value is invalid.
    InvalidArgument,
    /// A runtime failure occurred.
    RuntimeFailure,
}

/// DSL runtime audit payload.
///
/// Stores an audit event name and additional metadata.
#[derive(Debug, Clone)]
pub struct AuditPayload {
    /// Audit event name.
    pub event: String,
    /// JSON metadata associated with the event.
    pub metadata: JsonMap<String, Value>,
}

impl AuditPayload {
    /// Creates an audit payload from its event name.
    ///
    /// Automatically adds the `event.kind` metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::dsl::AuditPayload;
    /// let payload = AuditPayload::new("dsl.object.dispatch");
    /// assert_eq!(payload.event, "dsl.object.dispatch");
    /// ```
    pub fn new(event: impl Into<String>) -> Self {
        let event = event.into();
        let mut metadata = JsonMap::new();
        metadata.insert("event.kind".into(), Value::String(event.clone()));
        Self { event, metadata }
    }

    /// Adds metadata.
    ///
    /// Replaces the existing value if the key is already present.
    pub fn insert(&mut self, key: impl Into<String>, value: Value) {
        self.metadata.insert(key.into(), value);
    }
}

/// Minimal set of audit event names.
/// Audit event name for object dispatch.
pub const AUDIT_DSL_OBJECT_DISPATCH: &str = "dsl.object.dispatch";
/// Audit event name for GC allocation.
pub const AUDIT_DSL_GC_ALLOC: &str = "dsl.gc.alloc";
/// Audit event name for GC root registration.
pub const AUDIT_DSL_GC_ROOT: &str = "dsl.gc.root";
/// Audit event name for GC root removal.
pub const AUDIT_DSL_GC_RELEASE: &str = "dsl.gc.release";
/// Audit event name for actor mailbox operations.
pub const AUDIT_DSL_ACTOR_MAILBOX: &str = "dsl.actor.mailbox";
/// Audit event name for VM execution.
pub const AUDIT_DSL_VM_EXECUTE: &str = "dsl.vm.execute";

/// DSL audit hook.
///
/// Callback receiving audit event payloads.
pub type DslAuditHook = Arc<dyn Fn(AuditPayload) + Send + Sync>;

/// Registered DSL audit hook.
static DSL_AUDIT_HOOK: OnceCell<DslAuditHook> = OnceCell::new();
/// Disables the audit hook for later operations after it panics.
static DSL_AUDIT_HOOK_DISABLED: AtomicBool = AtomicBool::new(false);

/// Registers the DSL audit hook once.
///
/// # Examples
///
/// ```
/// # use reml_runtime::dsl::{set_dsl_audit_hook, AuditPayload, DslResult};
/// # fn main() -> DslResult<()> {
/// set_dsl_audit_hook(std::sync::Arc::new(|_payload: AuditPayload| {
///     // Write the audit event to the log.
/// }))?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns `Err` if a hook is already registered.
///
/// # Notes
///
/// - Stores the hook in an `Arc`. DSL execution may call it from multiple threads.
pub fn set_dsl_audit_hook(hook: DslAuditHook) -> DslResult<()> {
    DSL_AUDIT_HOOK
        .set(hook)
        .map_err(|_| DslError::new(DslErrorKind::InvalidArgument, "dsl audit hook already set"))
}

/// Sends the payload to the registered audit hook.
pub(crate) fn emit_audit(payload: AuditPayload) -> DslResult<()> {
    if let Some(hook) = DSL_AUDIT_HOOK.get() {
        return invoke_dsl_audit_hook(hook, payload, &DSL_AUDIT_HOOK_DISABLED);
    }
    Ok(())
}

fn invoke_dsl_audit_hook(
    hook: &DslAuditHook,
    payload: AuditPayload,
    disabled: &AtomicBool,
) -> DslResult<()> {
    if disabled.load(Ordering::Acquire) {
        return Ok(());
    }
    catch_unwind(AssertUnwindSafe(|| hook(payload))).map_err(|payload| {
        disabled.store(true, Ordering::Release);
        DslError::new(DslErrorKind::RuntimeFailure, "dsl audit hook panicked")
            .with_callback("dsl.audit", "disable-hook")
            .with_panic_payload(payload.as_ref())
    })
}

impl DslError {
    fn with_panic_payload(mut self, payload: &(dyn std::any::Any + Send)) -> Self {
        let message = if let Some(message) = payload.downcast_ref::<String>() {
            message.clone()
        } else if let Some(message) = payload.downcast_ref::<&str>() {
            (*message).to_string()
        } else {
            "non-string panic payload".to_string()
        };
        self.message = format!("{}: {message}", self.message);
        self
    }
}

impl IntoDiagnostic for DslError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let code = match self.kind {
            DslErrorKind::NotImplemented => "dsl.not_implemented",
            DslErrorKind::InvalidArgument => "dsl.invalid_argument",
            DslErrorKind::RuntimeFailure => "dsl.runtime_failure",
        };
        GuardDiagnostic {
            code,
            domain: "dsl",
            severity: DiagnosticSeverity::Error,
            message: self.message,
            notes: Vec::new(),
            extensions: {
                let mut extensions = JsonMap::new();
                if let Some(identity) = self.callback_identity {
                    extensions.insert("callback.identity".into(), Value::String(identity));
                }
                if let Some(policy) = self.callback_policy {
                    extensions.insert("callback.policy".into(), Value::String(policy));
                }
                extensions
            },
            audit_metadata: JsonMap::new(),
        }
    }
}

#[cfg(test)]
mod callback_tests {
    use super::*;

    #[test]
    fn audit_hook_panic_is_typed_and_does_not_escape() {
        let hook: DslAuditHook = Arc::new(|_| panic!("audit hook fixture"));
        let disabled = AtomicBool::new(false);
        let error = invoke_dsl_audit_hook(&hook, AuditPayload::new("fixture"), &disabled)
            .expect_err("audit hook panic must become DslError");
        assert_eq!(error.kind, DslErrorKind::RuntimeFailure);
        assert_eq!(error.callback_identity.as_deref(), Some("dsl.audit"));
        assert_eq!(error.callback_policy.as_deref(), Some("disable-hook"));
        assert!(error.message.contains("audit hook fixture"));

        assert!(disabled.load(Ordering::Acquire));
        assert!(
            invoke_dsl_audit_hook(&hook, AuditPayload::new("after-panic"), &disabled).is_ok(),
            "disabled hook must be skipped deterministically"
        );
    }
}
