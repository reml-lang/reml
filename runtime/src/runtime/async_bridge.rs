//! Connects DSL actor definitions to the `std.concurrency.actor` facade.
//!
//! Adapts [`crate::dsl::actor::ActorDefinition`] and [`crate::dsl::actor::MailboxBridge`]
//! to the `std.concurrency.actor` runtime bridge.
//! The internal runtime provides schedulers and mailboxes.
//! This module exposes the actor bridge's public entry point.

use std::sync::Arc;

use crate::dsl::actor::{
    ActorDefinition, ActorError, ActorErrorKind, MailboxBridge, SupervisionBridge,
};

type ActorSpawner<Message> = dyn Fn(ActorDefinition<Message>, Option<SupervisionBridge>) -> ActorResult<MailboxBridge<Message>>
    + Send
    + Sync;

/// Minimal actor system used by `std.concurrency.actor`.
///
/// Takes an [`ActorDefinition`] from the DSL
/// and builds the corresponding [`MailboxBridge`].
///
/// # Examples
///
/// ```
/// use reml_runtime::dsl::actor::{ActorDefinition, ActorResult};
/// use reml_runtime::runtime::async_bridge::ActorSystem;
/// use std::sync::Arc;
///
/// let system = ActorSystem::in_memory();
/// let def = ActorDefinition::new(
///     "echo",
///     Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
/// );
/// let mailbox = system.spawn(def, None).expect("spawn failed");
/// mailbox.send("ping".to_string()).expect("send failed");
/// let received = mailbox.receive().expect("receive failed");
/// assert_eq!(received, "ping");
/// ```
///
/// # Notes
///
/// - Cloned [`ActorSystem`] values share the internal spawner.
#[derive(Clone)]
pub struct ActorSystem<Message> {
    spawner: Arc<ActorSpawner<Message>>,
}

impl<Message> ActorSystem<Message> {
    /// Creates an actor system with a custom spawner.
    ///
    /// The `spawner` takes an [`ActorDefinition`] and a supervision bridge
    /// and returns a [`MailboxBridge`].
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::actor::{
    ///     ActorDefinition, ActorError, ActorErrorKind, MailboxBridge,
    /// };
    /// use reml_runtime::runtime::async_bridge::{ActorResult, ActorSystem};
    /// use std::sync::Arc;
    ///
    /// let spawner = Arc::new(
    ///     |_def: ActorDefinition<String>, _supervision| -> ActorResult<MailboxBridge<String>> {
    ///         Err(ActorError::new(ActorErrorKind::SpawnFailed, "not implemented"))
    ///     },
    /// );
    /// let _system = ActorSystem::new(spawner);
    /// ```
    pub fn new(spawner: Arc<ActorSpawner<Message>>) -> Self {
        Self { spawner }
    }

    /// Starts an actor and returns its mailbox.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::actor::{ActorDefinition, ActorResult};
    /// use reml_runtime::runtime::async_bridge::ActorSystem;
    /// use std::sync::Arc;
    ///
    /// let system = ActorSystem::in_memory();
    /// let def = ActorDefinition::new(
    ///     "echo",
    ///     Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
    /// );
    /// let mailbox = system.spawn(def, None).expect("spawn failed");
    /// mailbox.send("ping".to_string()).expect("send failed");
    /// let received = mailbox.receive().expect("receive failed");
    /// assert_eq!(received, "ping");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if spawning fails or the supervisor rejects the actor.
    pub fn spawn(
        &self,
        def: ActorDefinition<Message>,
        supervision: Option<SupervisionBridge>,
    ) -> ActorResult<MailboxBridge<Message>> {
        (self.spawner)(def, supervision)
    }
}

impl<Message> ActorSystem<Message>
where
    Message: Clone + Send + 'static,
{
    /// Minimal in-memory implementation.
    ///
    /// Uses `std::sync::mpsc` for messaging and runs the handler synchronously on send.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::dsl::actor::{ActorDefinition, ActorResult};
    /// use reml_runtime::runtime::async_bridge::ActorSystem;
    /// use std::sync::Arc;
    ///
    /// let system = ActorSystem::in_memory();
    /// let def = ActorDefinition::new(
    ///     "echo",
    ///     Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
    /// );
    /// let mailbox = system.spawn(def, None).expect("spawn failed");
    /// mailbox.send("ping".to_string()).expect("send failed");
    /// let received = mailbox.receive().expect("receive failed");
    /// assert_eq!(received, "ping");
    /// ```
    ///
    /// # Notes
    ///
    /// - `send` enqueues the message after invoking the handler.
    /// - `receive` blocks until a message arrives.
    pub fn in_memory() -> Self {
        Self::in_memory_with_capacity(1024)
    }

    /// Builds a bounded in-memory mailbox.
    ///
    /// Rounds capacity up to at least one. A send to a full mailbox
    /// returns [`ActorErrorKind::MailboxUnavailable`] without blocking.
    pub fn in_memory_with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        let spawner = Arc::new(
            move |def: ActorDefinition<Message>,
                  _supervision: Option<SupervisionBridge>|
                  -> ActorResult<MailboxBridge<Message>> {
                let (tx, rx) = std::sync::mpsc::sync_channel::<Message>(capacity);
                let def = Arc::new(def);
                let send_def = Arc::clone(&def);
                let send_fn = Arc::new(move |message: Message| -> ActorResult<()> {
                    let copy = message.clone();
                    send_def.handle(message)?;
                    tx.try_send(copy).map_err(|error| match error {
                        std::sync::mpsc::TrySendError::Full(_) => ActorError::new(
                            ActorErrorKind::MailboxUnavailable,
                            "actor mailbox capacity exceeded",
                        ),
                        std::sync::mpsc::TrySendError::Disconnected(_) => ActorError::new(
                            ActorErrorKind::MailboxUnavailable,
                            "actor mailbox unavailable",
                        ),
                    })
                });
                type ReceiveReply<T> = std::sync::mpsc::SyncSender<Result<T, ()>>;
                let (request_tx, request_rx) =
                    std::sync::mpsc::sync_channel::<ReceiveReply<Message>>(capacity);
                std::thread::Builder::new()
                    .name("reml-actor-mailbox".to_string())
                    .spawn(move || {
                        while let Ok(reply) = request_rx.recv() {
                            let message = rx.recv().map_err(|_| ());
                            let _ = reply.send(message);
                        }
                    })
                    .map_err(|error| {
                        ActorError::new(
                            ActorErrorKind::SpawnFailed,
                            format!("failed to spawn actor mailbox worker: {error}"),
                        )
                    })?;
                let recv_fn = Arc::new(move || -> ActorResult<Message> {
                    let (reply_tx, reply_rx) = std::sync::mpsc::sync_channel(1);
                    request_tx.send(reply_tx).map_err(|_| {
                        ActorError::new(
                            ActorErrorKind::MailboxUnavailable,
                            "actor mailbox unavailable",
                        )
                    })?;
                    reply_rx
                        .recv()
                        .map_err(|_| {
                            ActorError::new(
                                ActorErrorKind::MailboxUnavailable,
                                "actor mailbox unavailable",
                            )
                        })?
                        .map_err(|_| {
                            ActorError::new(
                                ActorErrorKind::MailboxUnavailable,
                                "actor mailbox unavailable",
                            )
                        })
                });
                Ok(MailboxBridge::new(send_fn, recv_fn))
            },
        );
        ActorSystem::new(spawner)
    }
}

/// Result type for actor execution.
///
/// Returns errors as [`ActorError`].
pub type ActorResult<T> = Result<T, ActorError>;
