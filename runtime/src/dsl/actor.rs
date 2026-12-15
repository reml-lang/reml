//! Minimal DSL actor definitions and mailbox integration.
//!
//! Passes actor definitions from `@dsl_export` to the runtime bridge and configures
//! the mailbox and supervision used by the `std.concurrency.actor` facade.
//! [`ActorSystem`] runs the actors. This module defines their interfaces, bridges, and errors.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use crate::runtime::async_bridge::ActorSystem;
use serde_json::Map as JsonMap;

use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};

/// Supplies an actor's name and message handler from the DSL.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::{ActorDefinition, ActorResult};
/// use std::sync::Arc;
///
/// let def = ActorDefinition::new(
///     "echo",
///     Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
/// );
/// assert_eq!(def.name, "echo");
/// ```
///
/// # Notes
///
/// - Clones share the `on_message` handler through an `Arc`.
#[derive(Clone)]
pub struct ActorDefinition<Message> {
    /// Actor name.
    pub name: String,
    /// Message handler callback.
    pub on_message: Arc<dyn Fn(Message) -> ActorResult<()> + Send + Sync>,
}

impl<Message> ActorDefinition<Message> {
    /// Creates an actor definition.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::actor::{ActorDefinition, ActorResult};
    /// use std::sync::Arc;
    ///
    /// let def = ActorDefinition::new(
    ///     "echo",
    ///     Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
    /// );
    /// assert_eq!(def.name, "echo");
    /// ```
    ///
    /// # Notes
    ///
    /// - Cloned actor definitions share `on_message` through an `Arc`.
    pub fn new(
        name: impl Into<String>,
        on_message: Arc<dyn Fn(Message) -> ActorResult<()> + Send + Sync>,
    ) -> Self {
        Self {
            name: name.into(),
            on_message,
        }
    }

    /// Invokes the message handler.
    ///
    /// # Errors
    ///
    /// - Propagates errors returned by the handler.
    /// - Returns `RuntimeFailure` if the handler panics.
    ///
    /// # Notes
    ///
    /// - The handler takes ownership of `message`.
    pub fn handle(&self, message: Message) -> ActorResult<()> {
        catch_unwind(AssertUnwindSafe(|| (self.on_message)(message))).unwrap_or_else(|_| {
            Err(ActorError::callback_panic(
                format!("actor.on_message:{}", self.name),
                "actor handler panicked",
            ))
        })
    }
}

/// Mailbox bridge for the DSL.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::{ActorResult, MailboxBridge};
/// use std::sync::Arc;
///
/// let send_fn = Arc::new(|_msg: String| -> ActorResult<()> { Ok(()) });
/// let recv_fn = Arc::new(|| -> ActorResult<String> { Ok("pong".to_string()) });
/// let mailbox = MailboxBridge::new(send_fn, recv_fn);
/// mailbox.send("ping".to_string()).expect("send failed");
/// let received = mailbox.receive().expect("receive failed");
/// assert_eq!(received, "pong");
/// ```
#[derive(Clone)]
pub struct MailboxBridge<Message> {
    /// Message send function.
    send_fn: Arc<dyn Fn(Message) -> ActorResult<()> + Send + Sync>,
    /// Message receive function.
    recv_fn: Arc<dyn Fn() -> ActorResult<Message> + Send + Sync>,
}

impl<Message> MailboxBridge<Message> {
    /// Creates a mailbox from its send and receive functions.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::actor::{ActorResult, MailboxBridge};
    /// use std::sync::Arc;
    ///
    /// let send_fn = Arc::new(|_msg: String| -> ActorResult<()> { Ok(()) });
    /// let recv_fn = Arc::new(|| -> ActorResult<String> { Ok("pong".to_string()) });
    /// let mailbox = MailboxBridge::new(send_fn, recv_fn);
    /// let _ = mailbox;
    /// ```
    ///
    /// # Notes
    ///
    /// - Clones share `send_fn` and `recv_fn` through `Arc`.
    pub fn new(
        send_fn: Arc<dyn Fn(Message) -> ActorResult<()> + Send + Sync>,
        recv_fn: Arc<dyn Fn() -> ActorResult<Message> + Send + Sync>,
    ) -> Self {
        Self { send_fn, recv_fn }
    }

    /// Sends a message.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the send function fails.
    pub fn send(&self, message: Message) -> ActorResult<()> {
        catch_unwind(AssertUnwindSafe(|| (self.send_fn)(message))).unwrap_or_else(|_| {
            Err(ActorError::callback_panic(
                "actor.mailbox.send",
                "mailbox send callback panicked",
            ))
        })
    }

    /// Receives a message.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the receive function fails.
    pub fn receive(&self) -> ActorResult<Message> {
        catch_unwind(AssertUnwindSafe(|| (self.recv_fn)())).unwrap_or_else(|_| {
            Err(ActorError::callback_panic(
                "actor.mailbox.receive",
                "mailbox receive callback panicked",
            ))
        })
    }
}

/// Supervision specification.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::SupervisorSpec;
///
/// let spec = SupervisorSpec::new("default", 3);
/// assert_eq!(spec.max_restarts, 3);
/// ```
#[derive(Debug, Clone)]
pub struct SupervisorSpec {
    /// Supervisor label.
    pub label: String,
    /// Maximum number of restarts permitted by the supervisor.
    pub max_restarts: u32,
}

impl SupervisorSpec {
    /// Creates a supervision specification.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::actor::SupervisorSpec;
    ///
    /// let spec = SupervisorSpec::new("default", 3);
    /// assert_eq!(spec.label, "default");
    /// ```
    pub fn new(label: impl Into<String>, max_restarts: u32) -> Self {
        Self {
            label: label.into(),
            max_restarts,
        }
    }
}

/// Exposes supervision settings to the DSL.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::{SupervisionBridge, SupervisorSpec};
///
/// let spec = SupervisorSpec::new("default", 3);
/// let bridge = SupervisionBridge { spec };
/// assert_eq!(bridge.spec.max_restarts, 3);
/// ```
#[derive(Debug, Clone)]
pub struct SupervisionBridge {
    /// Supervision specification.
    pub spec: SupervisorSpec,
}

/// Actor error.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::{ActorError, ActorErrorKind};
///
/// let err = ActorError::new(ActorErrorKind::SpawnFailed, "spawn failed");
/// assert_eq!(err.kind, ActorErrorKind::SpawnFailed);
/// ```
#[derive(Debug, Clone)]
pub struct ActorError {
    /// Error kind.
    pub kind: ActorErrorKind,
    /// User-facing explanation.
    pub message: String,
    /// Identity of the callback that failed.
    pub callback_identity: Option<String>,
    /// Policy applied after a panic.
    pub callback_policy: Option<String>,
}

impl ActorError {
    /// Creates an actor error from its kind and message.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::actor::{ActorError, ActorErrorKind};
    ///
    /// let err = ActorError::new(ActorErrorKind::RuntimeFailure, "handler failed");
    /// assert_eq!(err.message, "handler failed");
    /// ```
    pub fn new(kind: ActorErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            callback_identity: None,
            callback_policy: None,
        }
    }

    fn callback_panic(identity: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: ActorErrorKind::RuntimeFailure,
            message: message.into(),
            callback_identity: Some(identity.into()),
            callback_policy: Some("abort-operation".into()),
        }
    }
}

/// Actor error kind.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::ActorErrorKind;
///
/// let kind = ActorErrorKind::MailboxUnavailable;
/// assert!(matches!(kind, ActorErrorKind::MailboxUnavailable));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorErrorKind {
    /// The actor failed to start.
    SpawnFailed,
    /// The mailbox is unavailable.
    MailboxUnavailable,
    /// An execution failure occurred.
    RuntimeFailure,
}

/// Result type for actor operations.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::ActorResult;
///
/// fn work() -> ActorResult<()> {
///     Ok(())
/// }
/// let _ = work();
/// ```
///
/// # Notes
///
/// - Returns an [`ActorError`] on failure.
pub type ActorResult<T> = Result<T, ActorError>;

/// Namespace for the minimal `std.concurrency.actor` API.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::actor::{Actor, ActorDefinition, ActorResult};
/// use reml_runtime::dsl::ActorSystem;
/// use std::sync::Arc;
///
/// let system = ActorSystem::in_memory();
/// let def = ActorDefinition::new(
///     "echo",
///     Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
/// );
/// let mailbox = Actor::spawn(&system, def, None).expect("spawn failed");
/// mailbox.send("ping".to_string()).expect("send failed");
/// ```
pub struct Actor;

impl Actor {
    /// Starts an actor and returns its mailbox.
    ///
    /// # Errors
    ///
    /// Returns `Err` if startup fails or the supervisor rejects it.
    ///
    /// # Notes
    ///
    /// - Passes `supervision` settings to the underlying implementation.
    pub fn spawn<Message>(
        system: &ActorSystem<Message>,
        def: ActorDefinition<Message>,
        supervision: Option<SupervisionBridge>,
    ) -> ActorResult<MailboxBridge<Message>> {
        system.spawn(def, supervision)
    }
}

impl IntoDiagnostic for ActorError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let code = match self.kind {
            ActorErrorKind::SpawnFailed => "dsl.actor.spawn_failed",
            ActorErrorKind::MailboxUnavailable => "dsl.actor.mailbox_unavailable",
            ActorErrorKind::RuntimeFailure => "dsl.actor.runtime_failure",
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
                    extensions.insert(
                        "callback.identity".into(),
                        serde_json::Value::String(identity),
                    );
                }
                if let Some(policy) = self.callback_policy {
                    extensions.insert("callback.policy".into(), serde_json::Value::String(policy));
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
    fn mailbox_callback_panics_abort_operation_with_identity() {
        let mailbox = MailboxBridge::new(
            Arc::new(|_: String| panic!("send fixture")),
            Arc::new(|| panic!("receive fixture")),
        );
        let send = mailbox.send("message".into()).unwrap_err();
        assert_eq!(send.kind, ActorErrorKind::RuntimeFailure);
        assert_eq!(
            send.callback_identity.as_deref(),
            Some("actor.mailbox.send")
        );
        assert_eq!(send.callback_policy.as_deref(), Some("abort-operation"));

        let receive = mailbox.receive().unwrap_err();
        assert_eq!(
            receive.callback_identity.as_deref(),
            Some("actor.mailbox.receive")
        );

        let healthy = MailboxBridge::new(
            Arc::new(|_: String| Ok(())),
            Arc::new(|| Ok("next".to_string())),
        );
        assert!(healthy.send("message".into()).is_ok());
        assert_eq!(healthy.receive().unwrap(), "next");
    }
}
