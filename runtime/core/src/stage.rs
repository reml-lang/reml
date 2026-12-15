//! Stage and capability compatibility model.
//!
//! Provides identifiers and requirement checks for stage and capability compatibility
//! in the Reml runtime. The main consumers are configuration and registry
//! validation.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// Stage ID used by the runtime.
///
/// The lowercase wire names are `experimental`, `alpha`, `beta`, and `stable`.
///
/// # Examples
///
/// ```
/// use std::str::FromStr;
/// use reml_runtime::StageId;
///
/// let stage = StageId::from_str("beta").expect("stage parse failed");
/// assert_eq!(stage.to_string(), "beta");
/// ```
///
/// # Notes
///
/// - Stages are ordered `experimental < alpha < beta < stable`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum StageId {
    /// Experimental feature or specification.
    Experimental,
    /// Early specification.
    Alpha,
    /// Specification approaching stability.
    Beta,
    /// Specification offered as stable.
    Stable,
}

impl StageId {
    /// Converts a stage ID to its specified string form.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::StageId;
    ///
    /// assert_eq!(StageId::Stable.as_str(), "stable");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string.
    pub fn as_str(&self) -> &'static str {
        match self {
            StageId::Experimental => "experimental",
            StageId::Alpha => "alpha",
            StageId::Beta => "beta",
            StageId::Stable => "stable",
        }
    }

    /// Converts public `StageId` tags from 0 through 2 to runtime values.
    pub const fn from_public_tag(tag: i64) -> Result<Self, PublicStageConversionError> {
        match tag {
            0 => Ok(Self::Experimental),
            1 => Ok(Self::Beta),
            2 => Ok(Self::Stable),
            _ => Err(PublicStageConversionError::UnknownTag),
        }
    }

    /// Converts a runtime stage to a public `StageId` tag.
    ///
    /// Rejects the runtime-only `Alpha` stage at the public boundary.
    pub const fn to_public_tag(self) -> Result<i64, PublicStageConversionError> {
        match self {
            Self::Experimental => Ok(0),
            Self::Beta => Ok(1),
            Self::Stable => Ok(2),
            Self::Alpha => Err(PublicStageConversionError::RuntimeOnlyAlpha),
        }
    }
}

/// Failure to convert between public and runtime `StageId` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicStageConversionError {
    UnknownTag,
    UnknownRequirementTag,
    RuntimeOnlyAlpha,
}

impl PublicStageConversionError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownTag => "runtime.stage.unknown_public_tag",
            Self::UnknownRequirementTag => "runtime.stage.unknown_public_requirement_tag",
            Self::RuntimeOnlyAlpha => "runtime.stage.alpha_not_public",
        }
    }
}

impl fmt::Display for PublicStageConversionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for PublicStageConversionError {}

impl fmt::Display for StageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StageId {
    type Err = StageParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "experimental" => Ok(StageId::Experimental),
            "alpha" => Ok(StageId::Alpha),
            "beta" => Ok(StageId::Beta),
            "stable" => Ok(StageId::Stable),
            other => Err(StageParseError::new(format!("unknown StageId '{other}'"))),
        }
    }
}

/// Stage requirement used by the capability registry.
///
/// # Examples
///
/// ```
/// use std::str::FromStr;
/// use reml_runtime::{StageId, StageRequirement};
///
/// let requirement = StageRequirement::from_str("at_least:beta")
///     .expect("requirement parse failed");
/// assert!(requirement.matches(StageId::Stable));
/// ```
///
/// # Notes
///
/// - Comparisons follow `StageId` order: `experimental < alpha < beta < stable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum StageRequirement {
    /// Requires an exact match for the given stage.
    Exact(StageId),
    /// Requires at least the given stage.
    AtLeast(StageId),
}

impl StageRequirement {
    /// Builds a runtime requirement from public constructor and `StageId` tags.
    ///
    /// Accepts only constructor tags `Exact = 0` and `AtLeast = 1`.
    pub const fn from_public_tags(
        constructor_tag: i64,
        stage_tag: i64,
    ) -> Result<Self, PublicStageConversionError> {
        let stage = match StageId::from_public_tag(stage_tag) {
            Ok(stage) => stage,
            Err(error) => return Err(error),
        };
        match constructor_tag {
            0 => Ok(Self::Exact(stage)),
            1 => Ok(Self::AtLeast(stage)),
            _ => Err(PublicStageConversionError::UnknownRequirementTag),
        }
    }

    /// Converts a runtime requirement to public constructor and `StageId` tags.
    ///
    /// Rejects the runtime-only `Alpha` payload at the public boundary.
    pub const fn to_public_tags(self) -> Result<(i64, i64), PublicStageConversionError> {
        match self {
            Self::Exact(stage) => match stage.to_public_tag() {
                Ok(stage_tag) => Ok((0, stage_tag)),
                Err(error) => Err(error),
            },
            Self::AtLeast(stage) => match stage.to_public_tag() {
                Ok(stage_tag) => Ok((1, stage_tag)),
                Err(error) => Err(error),
            },
        }
    }

    /// Checks whether the actual stage satisfies the requirement.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::{StageId, StageRequirement};
    ///
    /// let requirement = StageRequirement::AtLeast(StageId::Beta);
    /// assert!(requirement.matches(StageId::Stable));
    /// assert!(!requirement.matches(StageId::Alpha));
    /// ```
    pub fn matches(&self, actual: StageId) -> bool {
        (*self).satisfies(actual)
    }

    /// Applies the `satisfies` check defined in the specification.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::{StageId, StageRequirement};
    ///
    /// let requirement = StageRequirement::Exact(StageId::Alpha);
    /// assert!(requirement.satisfies(StageId::Alpha));
    /// assert!(!requirement.satisfies(StageId::Beta));
    /// ```
    pub const fn satisfies(self, actual: StageId) -> bool {
        match self {
            StageRequirement::Exact(expected) => stage_rank(actual) == stage_rank(expected),
            StageRequirement::AtLeast(threshold) => stage_rank(actual) >= stage_rank(threshold),
        }
    }
}

impl fmt::Display for StageRequirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StageRequirement::Exact(stage) => write!(f, "exact({stage})"),
            StageRequirement::AtLeast(stage) => write!(f, "at_least({stage})"),
        }
    }
}

impl FromStr for StageRequirement {
    type Err = StageParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let normalized = s.trim();
        if normalized.is_empty() {
            return Err(StageParseError::new("stage requirement cannot be empty"));
        }
        if let Some(value) = normalized.strip_prefix("exact:") {
            return StageId::from_str(value).map(StageRequirement::Exact);
        }
        if let Some(value) = normalized.strip_prefix("at_least:") {
            return StageId::from_str(value).map(StageRequirement::AtLeast);
        }
        StageId::from_str(normalized).map(StageRequirement::Exact)
    }
}

/// Returns the rank used for comparing stages.
const fn stage_rank(stage: StageId) -> u8 {
    match stage {
        StageId::Experimental => 0,
        StageId::Alpha => 1,
        StageId::Beta => 2,
        StageId::Stable => 3,
    }
}

/// Error parsing a stage.
///
/// # Examples
///
/// ```
/// use std::str::FromStr;
/// use reml_runtime::StageId;
///
/// let err = StageId::from_str("unknown").unwrap_err();
/// assert!(err.to_string().contains("invalid stage value"));
/// ```
#[derive(Debug, Clone)]
pub struct StageParseError {
    details: String,
}

impl StageParseError {
    /// Builds a stage parse error with a detailed message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::StageParseError;
    ///
    /// let err = StageParseError::new("missing stage value");
    /// assert!(err.to_string().contains("missing stage value"));
    /// ```
    pub fn new(details: impl Into<String>) -> Self {
        Self {
            details: details.into(),
        }
    }
}

impl fmt::Display for StageParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid stage value: {}", self.details)
    }
}

impl std::error::Error for StageParseError {}

#[cfg(test)]
mod p13_system_tests {
    use super::*;

    #[test]
    fn public_stage_tags_skip_runtime_only_alpha() {
        assert_eq!(StageId::from_public_tag(0), Ok(StageId::Experimental));
        assert_eq!(StageId::from_public_tag(1), Ok(StageId::Beta));
        assert_eq!(StageId::from_public_tag(2), Ok(StageId::Stable));
        assert_eq!(StageId::Beta.to_public_tag(), Ok(1));
        assert_eq!(
            StageId::Alpha.to_public_tag().unwrap_err().code(),
            "runtime.stage.alpha_not_public"
        );
        assert_eq!(
            StageId::from_public_tag(3).unwrap_err().code(),
            "runtime.stage.unknown_public_tag"
        );
    }
}
