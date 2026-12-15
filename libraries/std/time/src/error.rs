//! Error representation and diagnostic conversion for `std.time`.
//!
//! [`TimeError`] and [`TimeErrorKind`] describe runtime failures. The
//! [`IntoDiagnostic`](crate::prelude::ensure::IntoDiagnostic) implementation converts them to audit and diagnostic metadata.

use super::Timestamp;
use crate::io::TimeEnvSnapshot;
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};
use crate::stage::{StageId, StageRequirement};
use serde_json::{Map, Value};
use std::error::Error;
use std::fmt;

/// Common result type for the `std.time` facade.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{TimeError, TimeErrorKind, TimeResult};
/// fn parse() -> TimeResult<()> {
///     Err(TimeError::invalid_format("invalid pattern"))
/// }
///
/// let err = parse().expect_err("parse should fail");
/// assert_eq!(err.kind(), TimeErrorKind::InvalidFormat);
/// ```
pub type TimeResult<T> = Result<T, TimeError>;

/// Runtime error returned by the `std.time` facade.
///
/// Stores context for runtime failures such as invalid formats or time zones
/// and supports conversion to diagnostic information.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::{TimeError, TimeErrorKind, Timestamp};
/// let err = TimeError::invalid_timezone("unsupported timezone")
///     .with_timezone("UTC+99:99")
///     .with_timestamp(Timestamp::from_parts(0, 0));
/// assert_eq!(err.kind(), TimeErrorKind::InvalidTimezone);
/// ```
///
/// # Notes
///
/// - Passed by value.
/// - Holds no borrowed references and can safely be shared between threads.
#[derive(Debug, Clone)]
pub struct TimeError {
    /// Six fields exposed to Reml, excluding supplemental diagnostic information.
    fields: TimeErrorFields,
    /// Diagnostic context outside the public record's identity and layout.
    diagnostic: TimeDiagnosticMetadata,
}

/// Public information from the operation. It owns its strings independently of input lifetimes.
#[derive(Debug, Clone)]
struct TimeErrorFields {
    kind: TimeErrorKind,
    message: String,
    timestamp: Option<Timestamp>,
    timezone: Option<String>,
    format_pattern: Option<String>,
    locale: Option<String>,
}

/// Preserves capability and environment details for diagnostic conversion outside the public fields.
#[derive(Debug, Clone)]
struct TimeDiagnosticMetadata {
    platform: &'static str,
    capability: Option<String>,
    required_stage: Option<String>,
    actual_stage: Option<String>,
    env_timezone: Option<String>,
    env_locale: Option<String>,
}

impl TimeError {
    /// Builds a time error from a kind and a message.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, TimeErrorKind};
    /// let err = TimeError::new(TimeErrorKind::TimeOverflow, "out of range");
    /// assert_eq!(err.kind(), TimeErrorKind::TimeOverflow);
    /// ```
    ///
    /// # Notes
    ///
    /// - Records the platform name from `std::env::consts::OS` at construction.
    pub fn new(kind: TimeErrorKind, message: impl Into<String>) -> Self {
        Self {
            fields: TimeErrorFields {
                kind,
                message: message.into(),
                timestamp: None,
                timezone: None,
                format_pattern: None,
                locale: None,
            },
            diagnostic: TimeDiagnosticMetadata {
                platform: std::env::consts::OS,
                capability: None,
                required_stage: None,
                actual_stage: None,
                env_timezone: None,
                env_locale: None,
            },
        }
    }

    /// Returns the error kind.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, TimeErrorKind};
    /// let err = TimeError::invalid_format("bad");
    /// assert_eq!(err.kind(), TimeErrorKind::InvalidFormat);
    /// ```
    pub fn kind(&self) -> TimeErrorKind {
        self.fields.kind
    }

    /// Returns the error message.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeError;
    /// let err = TimeError::invalid_timezone("unsupported");
    /// assert!(err.message().contains("unsupported"));
    /// ```
    pub fn message(&self) -> &str {
        &self.fields.message
    }

    /// Public optional strings for the record carrier, excluding supplemental diagnostic information.
    pub(super) fn public_optional_strings(&self) -> [Option<&str>; 3] {
        [
            self.fields.timezone.as_deref(),
            self.fields.format_pattern.as_deref(),
            self.fields.locale.as_deref(),
        ]
    }

    /// Returns the associated timestamp.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, Timestamp};
    /// let err = TimeError::time_overflow("overflow")
    ///     .with_timestamp(Timestamp::from_parts(1, 0));
    /// assert!(err.timestamp().is_some());
    /// ```
    pub fn timestamp(&self) -> Option<&Timestamp> {
        self.fields.timestamp.as_ref()
    }

    /// Attaches a timestamp.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, Timestamp};
    /// let err = TimeError::time_overflow("overflow")
    ///     .with_timestamp(Timestamp::from_parts(0, 0));
    /// assert!(err.timestamp().is_some());
    /// ```
    pub fn with_timestamp(mut self, timestamp: Timestamp) -> Self {
        self.fields.timestamp = Some(timestamp);
        self
    }

    /// Attaches a time zone name.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeError;
    /// let err = TimeError::invalid_timezone("bad tz").with_timezone("UTC+99:99");
    /// let _ = err;
    /// ```
    pub fn with_timezone(mut self, timezone: impl Into<String>) -> Self {
        self.fields.timezone = Some(timezone.into());
        self
    }

    /// Attaches a format pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeError;
    /// let err = TimeError::invalid_format("bad")
    ///     .with_format_pattern("[year]-[month]");
    /// let _ = err;
    /// ```
    pub fn with_format_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.fields.format_pattern = Some(pattern.into());
        self
    }

    /// Attaches a locale name.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeError;
    /// let err = TimeError::invalid_format("bad locale").with_locale("ja-JP");
    /// let _ = err;
    /// ```
    pub fn with_locale(mut self, locale: impl Into<String>) -> Self {
        self.fields.locale = Some(locale.into());
        self
    }

    /// Attaches capability and stage information.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeError;
    /// # use reml_runtime::{StageId, StageRequirement};
    /// let err = TimeError::system_clock_unavailable("capability missing").with_capability_context(
    ///     "time",
    ///     Some(StageRequirement::AtLeast(StageId::Beta)),
    ///     Some(StageId::Alpha),
    /// );
    /// let _ = err;
    /// ```
    pub fn with_capability_context(
        mut self,
        capability: impl Into<String>,
        required: Option<StageRequirement>,
        actual: Option<StageId>,
    ) -> Self {
        self.diagnostic.capability = Some(capability.into());
        self.diagnostic.required_stage = required.map(stage_requirement_label);
        self.diagnostic.actual_stage = actual.map(|stage| stage.as_str().into());
        self
    }

    /// Attaches an environment variable snapshot.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::io::time_env_snapshot;
    /// # use reml_runtime::time::TimeError;
    /// let snapshot = time_env_snapshot();
    /// let err = TimeError::invalid_format("bad").with_env_snapshot(&snapshot);
    /// let _ = err;
    /// ```
    pub fn with_env_snapshot(mut self, snapshot: &TimeEnvSnapshot) -> Self {
        if let Some(tz) = snapshot.timezone_env() {
            self.diagnostic.env_timezone = Some(tz.to_string());
        }
        if let Some(locale) = snapshot.locale_env() {
            self.diagnostic.env_locale = Some(locale.to_string());
        }
        self
    }

    /// Creates an error for an unavailable system clock.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, TimeErrorKind};
    /// let err = TimeError::system_clock_unavailable("clock disabled");
    /// assert_eq!(err.kind(), TimeErrorKind::SystemClockUnavailable);
    /// ```
    pub fn system_clock_unavailable(message: impl Into<String>) -> Self {
        Self::new(TimeErrorKind::SystemClockUnavailable, message)
    }

    /// Creates an overflow error.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, TimeErrorKind};
    /// let err = TimeError::time_overflow("overflow");
    /// assert_eq!(err.kind(), TimeErrorKind::TimeOverflow);
    /// ```
    pub fn time_overflow(message: impl Into<String>) -> Self {
        Self::new(TimeErrorKind::TimeOverflow, message)
    }

    /// Creates an invalid time zone error.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, TimeErrorKind};
    /// let err = TimeError::invalid_timezone("invalid tz");
    /// assert_eq!(err.kind(), TimeErrorKind::InvalidTimezone);
    /// ```
    pub fn invalid_timezone(message: impl Into<String>) -> Self {
        Self::new(TimeErrorKind::InvalidTimezone, message)
    }

    /// Creates an invalid format error.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::{TimeError, TimeErrorKind};
    /// let err = TimeError::invalid_format("bad format");
    /// assert_eq!(err.kind(), TimeErrorKind::InvalidFormat);
    /// ```
    pub fn invalid_format(message: impl Into<String>) -> Self {
        Self::new(TimeErrorKind::InvalidFormat, message)
    }
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.fields.kind, self.fields.message)
    }
}

impl Error for TimeError {}

impl IntoDiagnostic for TimeError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let TimeError {
            fields:
                TimeErrorFields {
                    kind,
                    message,
                    timestamp,
                    timezone,
                    format_pattern,
                    locale,
                },
            diagnostic:
                TimeDiagnosticMetadata {
                    platform,
                    capability,
                    required_stage,
                    actual_stage,
                    env_timezone,
                    env_locale,
                },
        } = self;

        let mut time_extensions = Map::new();
        time_extensions.insert("platform".into(), Value::String(platform.to_string()));
        if let Some(tz) = timezone.as_ref() {
            time_extensions.insert("timezone".into(), Value::String(tz.clone()));
        }
        if let Some(pattern) = format_pattern.as_ref() {
            time_extensions.insert("format_pattern".into(), Value::String(pattern.clone()));
        }
        if let Some(locale) = locale.as_ref() {
            time_extensions.insert("locale".into(), Value::String(locale.clone()));
        }
        if let Some(ts) = timestamp {
            if let Ok(value) = serde_json::to_value(ts) {
                time_extensions.insert("timestamp".into(), value);
            }
        }
        if let Some(capability) = capability.as_ref() {
            time_extensions.insert("capability".into(), Value::String(capability.clone()));
        }
        if let Some(stage) = required_stage.as_ref() {
            time_extensions.insert("required_stage".into(), Value::String(stage.clone()));
        }
        if let Some(actual) = actual_stage.as_ref() {
            time_extensions.insert("actual_stage".into(), Value::String(actual.clone()));
        }
        if let Some(tz) = env_timezone.as_ref() {
            time_extensions.insert("env_timezone".into(), Value::String(tz.clone()));
        }
        if let Some(locale) = env_locale.as_ref() {
            time_extensions.insert("env_locale".into(), Value::String(locale.clone()));
        }

        let mut extensions = Map::new();
        extensions.insert("time".into(), Value::Object(time_extensions.clone()));
        extensions.insert("message".into(), Value::String(message.clone()));

        let mut audit_metadata = Map::new();
        audit_metadata.insert("time.platform".into(), Value::String(platform.to_string()));
        if let Some(tz) = timezone.as_ref() {
            audit_metadata.insert("time.timezone".into(), Value::String(tz.clone()));
        }
        if let Some(pattern) = format_pattern.as_ref() {
            audit_metadata.insert("time.format.pattern".into(), Value::String(pattern.clone()));
        }
        if let Some(locale) = locale.as_ref() {
            audit_metadata.insert("time.locale".into(), Value::String(locale.clone()));
        }
        if let Some(capability) = capability.as_ref() {
            audit_metadata.insert("time.capability".into(), Value::String(capability.clone()));
        }
        if let Some(stage) = required_stage.as_ref() {
            audit_metadata.insert("time.required_stage".into(), Value::String(stage.clone()));
        }
        if let Some(actual) = actual_stage.as_ref() {
            audit_metadata.insert("time.actual_stage".into(), Value::String(actual.clone()));
        }
        if let Some(ts) = timestamp {
            if let Ok(value) = serde_json::to_value(ts) {
                audit_metadata.insert("time.timestamp".into(), value);
            }
        }
        if let Some(tz) = env_timezone.as_ref() {
            audit_metadata.insert("time.env.timezone".into(), Value::String(tz.clone()));
        }
        if let Some(locale) = env_locale.as_ref() {
            audit_metadata.insert("time.env.locale".into(), Value::String(locale.clone()));
        }

        GuardDiagnostic {
            code: kind.default_code(),
            domain: "runtime",
            severity: DiagnosticSeverity::Error,
            message,
            notes: Vec::new(),
            extensions,
            audit_metadata,
        }
    }
}

/// Kind of time error.
///
/// # Examples
///
/// ```
/// # use reml_runtime::time::TimeErrorKind;
/// let kind = TimeErrorKind::InvalidTimezone;
/// assert_eq!(kind.as_str(), "invalid_timezone");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum TimeErrorKind {
    /// The system clock is unavailable.
    SystemClockUnavailable = 0,
    /// The time zone name is invalid.
    InvalidTimezone = 1,
    /// Time arithmetic produced an out-of-range value.
    TimeOverflow = 2,
    /// The format is invalid.
    InvalidFormat = 3,
}

impl TimeErrorKind {
    /// Returns the error kind as a string.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::time::TimeErrorKind;
    /// assert_eq!(TimeErrorKind::TimeOverflow.as_str(), "time_overflow");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed static string.
    pub fn as_str(&self) -> &'static str {
        match self {
            TimeErrorKind::SystemClockUnavailable => "system_clock_unavailable",
            TimeErrorKind::InvalidTimezone => "invalid_timezone",
            TimeErrorKind::TimeOverflow => "time_overflow",
            TimeErrorKind::InvalidFormat => "invalid_format",
        }
    }

    pub(crate) fn default_code(&self) -> &'static str {
        match self {
            TimeErrorKind::SystemClockUnavailable => "time.system_clock_unavailable",
            TimeErrorKind::InvalidTimezone => "time.invalid_timezone",
            TimeErrorKind::TimeOverflow => "time.overflow",
            TimeErrorKind::InvalidFormat => "time.invalid_format",
        }
    }
}

/// Converts a stage requirement to a diagnostic string.
fn stage_requirement_label(requirement: StageRequirement) -> String {
    match requirement {
        StageRequirement::Exact(stage) => format!("exact:{}", stage.as_str()),
        StageRequirement::AtLeast(stage) => format!("at_least:{}", stage.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloned_public_fields_and_private_metadata_are_preserved_in_diagnostics() {
        let mut error = TimeError::invalid_format(String::from("invalid custom pattern"))
            .with_timestamp(Timestamp::from_parts(42, 123))
            .with_timezone(String::from("UTC+09:00"))
            .with_format_pattern(String::from("yyyy"))
            .with_locale(String::from("ja-JP"))
            .with_capability_context(
                "time",
                Some(StageRequirement::AtLeast(StageId::Beta)),
                Some(StageId::Alpha),
            );
        // Verify ownership of the stored snapshot without changing environment variables.
        error.diagnostic.env_timezone = Some(String::from("UTC"));
        error.diagnostic.env_locale = Some(String::from("en-US"));
        let cloned = error.clone();
        error.fields.message.clear();
        error.fields.timezone.as_mut().unwrap().clear();
        error.diagnostic.capability.as_mut().unwrap().clear();
        drop(error);

        assert_eq!(cloned.kind(), TimeErrorKind::InvalidFormat);
        assert_eq!(cloned.message(), "invalid custom pattern");
        let diagnostic = cloned.into_diagnostic();
        assert_eq!(diagnostic.code, "time.invalid_format");
        assert_eq!(diagnostic.message, "invalid custom pattern");
        let time = diagnostic.extensions["time"].as_object().unwrap();
        for (key, expected) in [
            ("timezone", "UTC+09:00"),
            ("format_pattern", "yyyy"),
            ("locale", "ja-JP"),
            ("capability", "time"),
            ("required_stage", "at_least:beta"),
            ("actual_stage", "alpha"),
            ("env_timezone", "UTC"),
            ("env_locale", "en-US"),
            ("platform", std::env::consts::OS),
        ] {
            assert_eq!(time[key], Value::String(expected.into()), "{key}");
        }
        assert!(time.contains_key("timestamp"));
        for key in [
            "time.platform",
            "time.timestamp",
            "time.timezone",
            "time.format.pattern",
            "time.locale",
            "time.capability",
            "time.required_stage",
            "time.actual_stage",
            "time.env.timezone",
            "time.env.locale",
        ] {
            assert!(diagnostic.audit_metadata.contains_key(key), "{key}");
        }
    }

    #[test]
    fn diagnostics_leave_absent_public_options_and_private_metadata_unset() {
        let error = TimeError::system_clock_unavailable("clock failure");
        assert!(error.fields.timestamp.is_none());
        assert!(error.fields.timezone.is_none());
        assert!(error.fields.format_pattern.is_none());
        assert!(error.fields.locale.is_none());
        let diagnostic = error.into_diagnostic();
        assert_eq!(diagnostic.code, "time.system_clock_unavailable");
        assert_eq!(diagnostic.extensions["time"].as_object().unwrap().len(), 1);
        assert_eq!(diagnostic.audit_metadata.len(), 1);
    }
    #[test]
    fn time_error_kind_tags_match_the_authoring_contract() {
        use reml_contracts::stdlib::v3::{time_catalog_contract, SurfaceDeclaration};
        let contract = time_catalog_contract();
        for (name, kind) in [
            (
                "SystemClockUnavailable",
                TimeErrorKind::SystemClockUnavailable,
            ),
            ("InvalidTimezone", TimeErrorKind::InvalidTimezone),
            ("TimeOverflow", TimeErrorKind::TimeOverflow),
            ("InvalidFormat", TimeErrorKind::InvalidFormat),
        ] {
            let path = format!("TimeErrorKind::{name}");
            let surface = contract
                .surfaces
                .iter()
                .find(|s| s.canonical_path == path)
                .unwrap();
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("TimeErrorKindはclosed sumであること");
            };
            assert_eq!(declaration.explicit_tag, Some(kind as u32));
        }
    }
}
