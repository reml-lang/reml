//! Capability requirement model shared by execution plan, DSL, and manifest validation.
//!
//! Lightweight requirement, span, and requirement-set types for comparing
//! manifest and DSL declarations.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;

use super::descriptor::CapabilityId;
use crate::stage::StageRequirement;

/// Source span for a requirement recorded in a manifest.
///
/// Stores the start and end positions so contract mismatches can point to the source.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::CapabilityContractSpan;
///
/// let span = CapabilityContractSpan::new(10, 20);
/// assert_eq!(span.start, 10);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityContractSpan {
    /// Start of the span.
    pub start: u32,
    /// End of the span.
    pub end: u32,
}

impl CapabilityContractSpan {
    /// Creates a [`CapabilityContractSpan`] from start and end positions.
    ///
    /// If `end < start`, sets `end` to `start`.
    pub const fn new(start: u32, end: u32) -> Self {
        if end < start {
            Self { start, end: start }
        } else {
            Self { start, end }
        }
    }

    /// Validates and converts a Reml `SourceSpan { start: Int, end: Int }`.
    ///
    /// Rejects negative values, values outside `u32`, and reversed ranges without clamping.
    pub fn try_from_public(start: i64, end: i64) -> Result<Self, SourceSpanConversionError> {
        let start = u32::try_from(start).map_err(|_| SourceSpanConversionError::OutOfRange)?;
        let end = u32::try_from(end).map_err(|_| SourceSpanConversionError::OutOfRange)?;
        if end < start {
            return Err(SourceSpanConversionError::ReversedRange);
        }
        Ok(Self { start, end })
    }
}

/// Failure to convert a public `SourceSpan` to a runtime span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceSpanConversionError {
    /// The start or end is outside the `u32` range.
    OutOfRange,
    /// The end precedes the start.
    ReversedRange,
}

impl SourceSpanConversionError {
    /// Returns the stable diagnostic code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::OutOfRange => "runtime.source_span.out_of_range",
            Self::ReversedRange => "runtime.source_span.reversed_range",
        }
    }
}

impl fmt::Display for SourceSpanConversionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for SourceSpanConversionError {}

#[cfg(test)]
mod p13_system_tests {
    use super::*;

    #[test]
    fn public_source_span_conversion_is_checked_without_clamping() {
        assert_eq!(
            CapabilityContractSpan::try_from_public(10, 20).unwrap(),
            CapabilityContractSpan { start: 10, end: 20 }
        );
        assert_eq!(
            CapabilityContractSpan::try_from_public(-1, 20)
                .unwrap_err()
                .code(),
            "runtime.source_span.out_of_range"
        );
        assert_eq!(
            CapabilityContractSpan::try_from_public(20, 10)
                .unwrap_err()
                .code(),
            "runtime.source_span.reversed_range"
        );
        assert_eq!(
            CapabilityContractSpan::try_from_public(
                i64::from(u32::MAX) + 1,
                i64::from(u32::MAX) + 1
            )
            .unwrap_err()
            .code(),
            "runtime.source_span.out_of_range"
        );
    }

    #[test]
    fn current_requirement_owner_is_execution_syntax_independent() {
        let requirement = CapabilityRequirement::new(
            "io",
            StageRequirement::AtLeast(crate::stage::StageId::Experimental),
            ["io.read"],
            None,
        );
        let set = CapabilityRequirementSet::new(vec![requirement]);
        assert_eq!(set.requirements[0].id, "io");
    }
}

/// One capability requirement shared by execution plans, DSLs, and manifests.
///
/// Stores the requirement ID, required stage, effects, and source span.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{CapabilityContractSpan, CapabilityRequirement};
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let req = CapabilityRequirement::new(
///     "io",
///     StageRequirement::AtLeast(StageId::Stable),
///     ["io.read", "io.write"],
///     Some(CapabilityContractSpan::new(1, 12)),
/// );
/// assert_eq!(req.id, "io");
/// ```
#[derive(Debug, Clone)]
pub struct CapabilityRequirement {
    /// ID of the required capability.
    pub id: CapabilityId,
    /// Required stage.
    pub stage: StageRequirement,
    /// Declared effects.
    pub declared_effects: Vec<String>,
    /// Source span of the requirement.
    pub source_span: Option<CapabilityContractSpan>,
}

impl CapabilityRequirement {
    /// Builds a [`CapabilityRequirement`] from its identifying information.
    ///
    /// # Notes
    ///
    /// - The returned value takes ownership of `id`, `declared_effects`, and `source_span`.
    /// - The `Vec<String>` preserves the input order of `declared_effects`.
    /// - The returned value is independent of borrows from the arguments.
    pub fn new(
        id: impl Into<String>,
        stage: StageRequirement,
        declared_effects: impl IntoIterator<Item = impl Into<String>>,
        source_span: Option<CapabilityContractSpan>,
    ) -> Self {
        Self {
            id: id.into(),
            stage,
            declared_effects: declared_effects.into_iter().map(Into::into).collect(),
            source_span,
        }
    }

    /// Converts the public four-field record with deduplicated effects and a required span.
    pub fn try_from_public(
        id: impl Into<String>,
        stage: StageRequirement,
        declared_effects: BTreeSet<String>,
        source_start: i64,
        source_end: i64,
    ) -> Result<Self, SourceSpanConversionError> {
        Ok(Self {
            id: id.into(),
            stage,
            declared_effects: declared_effects.into_iter().collect(),
            source_span: Some(CapabilityContractSpan::try_from_public(
                source_start,
                source_end,
            )?),
        })
    }
}

/// Set of requirements passed to `verify_requirement_set`.
///
/// Holds the requirements and the path of the manifest to check.
///
/// # Examples
///
/// ```
/// use reml_runtime::capability::{CapabilityRequirement, CapabilityRequirementSet};
/// use reml_runtime::stage::{StageId, StageRequirement};
///
/// let contract = CapabilityRequirementSet::new(vec![
///     CapabilityRequirement::new(
///         "io",
///         StageRequirement::AtLeast(StageId::Stable),
///         ["io.read"],
///         None,
///     ),
/// ]);
/// assert_eq!(contract.requirements.len(), 1);
/// ```
#[derive(Debug, Clone)]
pub struct CapabilityRequirementSet {
    /// Requirements in the set.
    pub requirements: Vec<CapabilityRequirement>,
    /// Path of the referenced manifest.
    pub manifest_path: Option<PathBuf>,
}

impl CapabilityRequirementSet {
    /// Builds a [`CapabilityRequirementSet`] from a list of requirements.
    ///
    /// Initializes `manifest_path` to `None`.
    pub fn new(requirements: Vec<CapabilityRequirement>) -> Self {
        Self {
            requirements,
            manifest_path: None,
        }
    }

    /// Consumes the public two-field record to construct the internal contract.
    pub fn from_public(
        requirements: Vec<CapabilityRequirement>,
        manifest_path: Option<PathBuf>,
    ) -> Self {
        Self {
            requirements,
            manifest_path,
        }
    }

    /// Returns a [`CapabilityRequirementSet`] with the manifest path set.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns the new value.
    /// - The returned value owns the input `path` as a `PathBuf`.
    /// - This API supports builder-style chaining.
    pub fn with_manifest_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.manifest_path = Some(path.into());
        self
    }
}
