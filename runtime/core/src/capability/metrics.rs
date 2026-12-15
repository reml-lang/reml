//! Handle and metadata for the metrics capability.
//!
//! Models metrics collection requirements, including exporter kind, histograms, and sampling,
//! for use with [`CapabilityDescriptor`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::descriptor::CapabilityDescriptor;

/// Reference handle for the metrics capability.
///
/// Holds a [`CapabilityDescriptor`] and [`MetricsCapabilityMetadata`]
/// to expose the scope of metrics output features.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{
///     CapabilityDescriptor, CapabilityProvider, MetricsCapability, MetricsCapabilityMetadata,
/// };
/// use reml_runtime::StageId;
///
/// let descriptor = CapabilityDescriptor::new(
///     "metrics",
///     StageId::Stable,
///     ["metrics.emit"],
///     CapabilityProvider::Core,
/// );
/// let capability = MetricsCapability::new(descriptor, MetricsCapabilityMetadata::default());
/// assert!(capability.metadata().supports_histogram);
/// ```
///
/// # Notes
///
/// - The [`MetricsCapability`] takes ownership of `descriptor` and `metadata`.
/// - The returned reference borrows from `self`.
/// - Reads through shared references are thread-safe because there is no shared mutable state.
#[derive(Debug, Clone)]
pub struct MetricsCapability {
    /// Identifying information for the capability.
    descriptor: CapabilityDescriptor,
    /// Metadata for metrics output.
    metadata: MetricsCapabilityMetadata,
}

impl MetricsCapability {
    /// Builds a [`MetricsCapability`] from the descriptor and metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::capability::{
    ///     CapabilityDescriptor, CapabilityProvider, MetricsCapability, MetricsCapabilityMetadata,
    ///     MetricsExporterKind,
    /// };
    /// use reml_runtime::StageId;
    ///
    /// let descriptor = CapabilityDescriptor::new(
    ///     "metrics",
    ///     StageId::Stable,
    ///     ["metrics.emit"],
    ///     CapabilityProvider::Core,
    /// );
    /// let capability = MetricsCapability::new(
    ///     descriptor,
    ///     MetricsCapabilityMetadata {
    ///         exporters: vec![MetricsExporterKind::Prometheus],
    ///         supports_histogram: true,
    ///         supports_sampling: false,
    ///     },
    /// );
    /// assert_eq!(capability.metadata().exporters.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `descriptor` and `metadata`.
    /// - The returned value is independent of borrows from the arguments.
    /// - Concurrent calls require no additional synchronization because they share no state.
    pub fn new(descriptor: CapabilityDescriptor, metadata: MetricsCapabilityMetadata) -> Self {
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

    /// Returns a reference to the [`MetricsCapabilityMetadata`].
    ///
    /// # Notes
    ///
    /// - The returned reference is borrowed and leaves ownership with the source.
    /// - The reference's lifetime is tied to `self`.
    /// - The read-only reference can be used concurrently without extra synchronization.
    pub fn metadata(&self) -> &MetricsCapabilityMetadata {
        &self.metadata
    }
}

/// Metrics output metadata.
///
/// Records available exporters and support for histograms and sampling.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{MetricsCapabilityMetadata, MetricsExporterKind};
///
/// let metadata = MetricsCapabilityMetadata {
///     exporters: vec![MetricsExporterKind::Json, MetricsExporterKind::Otel],
///     supports_histogram: true,
///     supports_sampling: true,
/// };
/// assert!(metadata.supports_sampling);
/// ```
///
/// # Notes
///
/// - The [`MetricsCapabilityMetadata`] owns each field.
/// - A `Custom` string in `exporters` borrows from its enum value.
/// - The data is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MetricsCapabilityMetadata {
    /// Available exporter types.
    pub exporters: Vec<MetricsExporterKind>,
    /// Whether histogram aggregation is supported.
    pub supports_histogram: bool,
    /// Whether sampling is supported.
    pub supports_sampling: bool,
}

impl Default for MetricsCapabilityMetadata {
    /// Returns standard defaults with JSON export enabled.
    ///
    /// Enables histograms and sampling by default.
    fn default() -> Self {
        Self {
            exporters: vec![MetricsExporterKind::Json],
            supports_histogram: true,
            supports_sampling: true,
        }
    }
}

/// Metrics output destination.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::MetricsExporterKind;
///
/// let exporter = MetricsExporterKind::Custom("statsd".to_string());
/// assert!(matches!(exporter, MetricsExporterKind::Custom(_)));
/// ```
///
/// # Notes
///
/// - The enum value takes ownership of the string passed to `Custom`.
/// - The `Custom` string reference borrows from the enum value.
/// - The enum value is immutable and can be read through shared references across threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricsExporterKind {
    /// Exports in JSON format.
    Json,
    /// Exports in Prometheus format.
    Prometheus,
    /// Exports in OpenTelemetry format.
    Otel,
    /// Implementation-specific exporter name.
    Custom(String),
}
