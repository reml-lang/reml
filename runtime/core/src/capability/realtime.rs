//! Handle and metadata for the real-time capability.
//!
//! Models scheduling requirements, including latency budgets, deadlines, and clock sources,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the real-time capability.
///
/// Holds a [`CapabilityDescriptor`] and [`RealtimeCapabilityMetadata`]
/// to expose runtime real-time control requirements.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, RealtimeCapability, RealtimeCapabilityMetadata,
///     RealtimeClockSource,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "realtime",
///     StageId::Stable,
///     ["runtime.realtime"],
///     CapabilityProvider::Core,
/// );
/// let capability = RealtimeCapability::new(descriptor, RealtimeCapabilityMetadata::default());
/// assert!(matches!(
///     capability.metadata().clock_source,
///     RealtimeClockSource::Monotonic
/// ));
/// ```
///
/// # Notes
///
/// - The [`RealtimeCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct RealtimeCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for real-time controls.
    metadata: RealtimeCapabilityMetadata,
}

impl RealtimeCapability {
    /// Builds a [`RealtimeCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, RealtimeCapability, RealtimeCapabilityMetadata,
    ///     RealtimeClockSource,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "realtime",
    ///     StageId::Stable,
    ///     ["runtime.realtime"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = RealtimeCapability::new(
    ///     descriptor,
    ///     RealtimeCapabilityMetadata {
    ///         latency_budget_ns: Some(1_000_000),
    ///         supports_deadlines: true,
    ///         clock_source: RealtimeClockSource::Monotonic,
    ///     },
    /// );
    /// assert_eq!(capability.metadata().latency_budget_ns, Some(1_000_000));
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: RealtimeCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`RealtimeCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &RealtimeCapabilityMetadata {
        &self.metadata
    }
}

/// Real-time scheduling metadata.
///
/// Records the latency budget, whether deadlines are supported, and the clock source.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{RealtimeCapabilityMetadata, RealtimeClockSource};
///
/// let metadata = RealtimeCapabilityMetadata {
///     latency_budget_ns: Some(500_000),
///     supports_deadlines: true,
///     clock_source: RealtimeClockSource::ExternalPps,
/// };
/// assert!(metadata.supports_deadlines);
/// ```
///
/// # Notes
///
/// - The [`RealtimeCapabilityMetadata`] owns each field.
/// - The string reference in `clock_source` borrows from the enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RealtimeCapabilityMetadata {
    /// Latency budget in nanoseconds.
    ///
    /// `None` leaves the budget unspecified.
    pub latency_budget_ns: Option<u64>,
    /// Whether deadline scheduling is supported.
    pub supports_deadlines: bool,
    /// Real-time clock source in use.
    pub clock_source: RealtimeClockSource,
}

impl Default for RealtimeCapabilityMetadata {
    /// Returns defaults using a monotonic clock with no explicit constraints.
    fn default() -> Self {
        Self {
            latency_budget_ns: None,
            supports_deadlines: false,
            clock_source: RealtimeClockSource::Monotonic,
        }
    }
}

/// Source of the real-time clock.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::RealtimeClockSource;
///
/// let source = RealtimeClockSource::Custom("ptp0".to_string());
/// assert!(matches!(source, RealtimeClockSource::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RealtimeClockSource {
    /// Uses a monotonic clock.
    Monotonic,
    /// Uses an external pulse-per-second (PPS) clock.
    ExternalPps,
    /// Uses an implementation-specific clock identifier.
    Custom(String),
}
