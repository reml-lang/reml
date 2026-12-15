//! Handle and metadata for the actor capability.
//!
//! Models actor execution requirements, including scheduler kind, remote mailboxes, and capacity limits,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the actor capability.
///
/// Holds a [`CapabilityDescriptor`] and [`ActorCapabilityMetadata`]
/// to expose actor runtime characteristics.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     ActorCapability, ActorCapabilityMetadata, CapabilityDescriptor, CapabilityProvider,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "actor",
///     StageId::Stable,
///     ["actor.spawn"],
///     CapabilityProvider::Core,
/// );
/// let capability = ActorCapability::new(descriptor, ActorCapabilityMetadata::default());
/// assert!(capability.metadata().mailbox_capacity.is_some());
/// ```
///
/// # Notes
///
/// - The [`ActorCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct ActorCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for actor execution settings.
    metadata: ActorCapabilityMetadata,
}

impl ActorCapability {
    /// Builds a [`ActorCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     ActorCapability, ActorCapabilityMetadata, ActorSchedulerKind, CapabilityDescriptor,
    ///     CapabilityProvider,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "actor",
    ///     StageId::Stable,
    ///     ["actor.spawn"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = ActorCapability::new(
    ///     descriptor,
    ///     ActorCapabilityMetadata {
    ///         scheduler: ActorSchedulerKind::Distributed,
    ///         supports_remote_mailbox: true,
    ///         mailbox_capacity: Some(2048),
    ///     },
    /// );
    /// assert!(capability.metadata().supports_remote_mailbox);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: ActorCapabilityMetadata) -> Self {
        Self {
            descriptor,
            metadata,
        }
    }

    /// Returns the capability's [`CapabilityDescriptor`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    /// Returns a reference to the [`ActorCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &ActorCapabilityMetadata {
        &self.metadata
    }
}

/// Actor implementation metadata.
///
/// Records scheduler kind, remote mailbox support, and mailbox capacity.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{ActorCapabilityMetadata, ActorSchedulerKind};
///
/// let metadata = ActorCapabilityMetadata {
///     scheduler: ActorSchedulerKind::Local,
///     supports_remote_mailbox: false,
///     mailbox_capacity: Some(512),
/// };
/// assert_eq!(metadata.mailbox_capacity, Some(512));
/// ```
///
/// # Notes
///
/// - The [`ActorCapabilityMetadata`] owns each field.
/// - The `scheduler`'s `Custom` string reference borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActorCapabilityMetadata {
    /// Scheduler kind in use.
    pub scheduler: ActorSchedulerKind,
    /// Whether remote mailboxes are supported.
    pub supports_remote_mailbox: bool,
    /// Mailbox capacity limit.
    ///
    /// `None` leaves the capacity limit unspecified.
    pub mailbox_capacity: Option<u32>,
}

impl Default for ActorCapabilityMetadata {
    /// Returns standard defaults for local execution.
    ///
    /// Disables remote mailboxes and sets the capacity limit to `1024`.
    fn default() -> Self {
        Self {
            scheduler: ActorSchedulerKind::Local,
            supports_remote_mailbox: false,
            mailbox_capacity: Some(1024),
        }
    }
}

/// Actor scheduler kind.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::ActorSchedulerKind;
///
/// let scheduler = ActorSchedulerKind::Custom("mailbox_priority".to_string());
/// assert!(matches!(scheduler, ActorSchedulerKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActorSchedulerKind {
    /// Schedules actors within the local node.
    Local,
    /// Schedules actors across distributed nodes.
    Distributed,
    /// Implementation-specific scheduler name.
    Custom(String),
}
