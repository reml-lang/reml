//! Diagnostic filtering and audit policy.
//!
//! Filters JSON diagnostics by severity and code pattern, downgrades eligible
//! experimental diagnostics, and attaches audit metadata.

use serde_json::{json, Map, Value};

use super::{DiagnosticSeverity, FrontendDiagnostic};

/// Downgrades an experimental diagnostic according to its stage information.
///
/// Changes Error to Warning only if `ack_experimental` is false and a stage label
/// in the extensions contains "experimental".
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::{
///     apply_experimental_stage_policy, DiagnosticSeverity, FrontendDiagnostic,
/// };
/// use serde_json::{json, Map};
///
/// let mut diag = FrontendDiagnostic::new("demo").with_severity(DiagnosticSeverity::Error);
/// let mut extensions = Map::new();
/// extensions.insert(
///     "effects".to_string(),
///     json!({ "stage": { "required": "experimental" } }),
/// );
/// apply_experimental_stage_policy(&mut diag, &extensions, false);
/// assert_eq!(diag.severity_or_default(), DiagnosticSeverity::Warning);
/// ```
pub fn apply_experimental_stage_policy(
    diagnostic: &mut FrontendDiagnostic,
    extensions: &Map<String, Value>,
    ack_experimental: bool,
) {
    if should_downgrade_experimental(ack_experimental, extensions)
        && diagnostic.severity_or_default() == DiagnosticSeverity::Error
    {
        diagnostic.set_severity(DiagnosticSeverity::Warning);
    }
}

/// Checks whether the stage extensions mark the diagnostic as experimental.
///
/// With `ack_experimental` set, skips experimental handling. Otherwise,
/// searches the stage labels in the extensions.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::should_downgrade_experimental;
/// use serde_json::{json, Map};
///
/// let mut extensions = Map::new();
/// extensions.insert(
///     "effects".to_string(),
///     json!({ "stage": { "required": "experimental" } }),
/// );
/// assert!(should_downgrade_experimental(false, &extensions));
/// assert!(!should_downgrade_experimental(true, &extensions));
/// ```
pub fn should_downgrade_experimental(
    ack_experimental: bool,
    extensions: &Map<String, Value>,
) -> bool {
    if ack_experimental {
        return false;
    }
    stage_map_is_experimental(extension_stage_map(extensions, "effects"))
        || stage_map_is_experimental(extension_stage_map(extensions, "capability"))
        || stage_map_is_experimental(extension_stage_map(extensions, "bridge"))
        || any_flat_stage_is_experimental(extensions)
}

/// Extracts the stage object from the extensions.
fn extension_stage_map<'a>(
    extensions: &'a Map<String, Value>,
    namespace: &str,
) -> Option<&'a Map<String, Value>> {
    extensions
        .get(namespace)?
        .as_object()?
        .get("stage")?
        .as_object()
}

/// Checks whether the stage object contains an experimental label.
fn stage_map_is_experimental(stage_map: Option<&Map<String, Value>>) -> bool {
    let Some(map) = stage_map else {
        return false;
    };
    map.get("required")
        .and_then(Value::as_str)
        .is_some_and(is_experimental_label)
        || map
            .get("actual")
            .and_then(Value::as_str)
            .is_some_and(is_experimental_label)
}

/// Checks flat stage extension keys for an experimental label.
fn any_flat_stage_is_experimental(extensions: &Map<String, Value>) -> bool {
    const STAGE_KEYS: &[&str] = &[
        "effect.stage.required",
        "effect.stage.actual",
        "effects.contract.stage.required",
        "effects.contract.stage.actual",
    ];
    STAGE_KEYS.iter().any(|key| {
        extensions
            .get(*key)
            .and_then(Value::as_str)
            .is_some_and(is_experimental_label)
    })
}

/// Checks whether the label contains "experimental", ignoring ASCII case.
fn is_experimental_label(label: &str) -> bool {
    label.to_ascii_lowercase().contains("experimental")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
/// Severity ordering for evaluating filters.
enum SeverityRank {
    Error = 0,
    Warning = 1,
    Info = 2,
    Hint = 3,
}

impl SeverityRank {
    /// Parses a severity rank from a string.
    fn from_label(label: &str) -> Option<Self> {
        match label.to_ascii_lowercase().as_str() {
            "error" => Some(Self::Error),
            "warning" => Some(Self::Warning),
            "info" => Some(Self::Info),
            "hint" => Some(Self::Hint),
            _ => None,
        }
    }
}

/// Filters diagnostics by severity and code patterns.
///
/// Uses a severity threshold and include and exclude patterns to decide
/// whether a JSON diagnostic passes.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::filter::DiagnosticFilter;
/// use serde_json::json;
///
/// let filter = DiagnosticFilter::parse_assignment(None, "severity=warning")
///     .expect("parse failed");
/// let diag = json!({ "severity": "info", "code": "parser.info" });
/// assert!(!filter.allows_value(&diag));
/// ```
#[derive(Clone, Debug)]
pub struct DiagnosticFilter {
    /// The minimum severity that passes.
    min_severity: SeverityRank,
    /// Patterns for allowed codes or domains.
    include_patterns: Vec<FilterPattern>,
    /// Patterns for excluded codes or domains.
    exclude_patterns: Vec<FilterPattern>,
}

impl Default for DiagnosticFilter {
    fn default() -> Self {
        Self {
            min_severity: SeverityRank::Hint,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
        }
    }
}

impl DiagnosticFilter {
    /// Applies a setting written as `key=value`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::DiagnosticFilter;
    ///
    /// let filter = DiagnosticFilter::parse_assignment(None, "include=parser.*")
    ///     .expect("parse failed");
    /// let _ = filter;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the assignment format is invalid or the key is unknown.
    pub fn parse_assignment(previous: Option<Self>, assignment: &str) -> Result<Self, String> {
        let mut filter = previous.unwrap_or_default();
        let (key, value) = split_assignment(assignment)?;
        match key {
            "severity" => {
                filter.min_severity = SeverityRank::from_label(value).ok_or_else(|| {
                    format!("--diagnostic-filter severity は error|warning|info|hint のいずれかを指定してください (入力値: {value})")
                })?;
            }
            "include" => filter.include_patterns.push(FilterPattern::new(value)),
            "exclude" => filter.exclude_patterns.push(FilterPattern::new(value)),
            other => {
                return Err(format!(
                    "--diagnostic-filter `{other}` は未サポートのキーです"
                ))
            }
        }
        Ok(filter)
    }

    /// Builds a filter from a JSON object.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::DiagnosticFilter;
    /// use serde_json::json;
    ///
    /// let value = json!({
    ///     "severity": "warning",
    ///     "include": ["parser.*"]
    /// });
    /// let filter = DiagnosticFilter::from_json(&value).expect("parse failed");
    /// let _ = filter;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the value is not a JSON object or has an invalid severity.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let mut filter = Self::default();
        let obj = value
            .as_object()
            .ok_or_else(|| "--diagnostics.filter はオブジェクトである必要があります".to_string())?;
        if let Some(severity) = obj.get("severity").and_then(Value::as_str) {
            filter.min_severity = SeverityRank::from_label(severity).ok_or_else(|| {
                format!("diagnostics.filter.severity `{severity}` は解釈できません")
            })?;
        }
        parse_pattern_collection(obj.get("include"), &mut filter.include_patterns)?;
        parse_pattern_collection(obj.get("exclude"), &mut filter.exclude_patterns)?;
        Ok(filter)
    }

    /// Serializes the filter configuration to JSON.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::DiagnosticFilter;
    ///
    /// let filter = DiagnosticFilter::parse_assignment(None, "severity=error")
    ///     .expect("parse failed");
    /// let value = filter.to_value();
    /// assert!(value.get("severity").is_some());
    /// ```
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert(
            "severity".to_string(),
            json!(match self.min_severity {
                SeverityRank::Error => "error",
                SeverityRank::Warning => "warning",
                SeverityRank::Info => "info",
                SeverityRank::Hint => "hint",
            }),
        );
        if !self.include_patterns.is_empty() {
            map.insert(
                "include".to_string(),
                Value::Array(
                    self.include_patterns
                        .iter()
                        .map(|pattern| Value::String(pattern.raw.clone()))
                        .collect(),
                ),
            );
        }
        if !self.exclude_patterns.is_empty() {
            map.insert(
                "exclude".to_string(),
                Value::Array(
                    self.exclude_patterns
                        .iter()
                        .map(|pattern| Value::String(pattern.raw.clone()))
                        .collect(),
                ),
            );
        }
        Value::Object(map)
    }

    /// Checks whether the JSON diagnostic passes the filter.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::DiagnosticFilter;
    /// use serde_json::json;
    ///
    /// let filter = DiagnosticFilter::parse_assignment(None, "exclude=parser.*")
    ///     .expect("parse failed");
    /// let diag = json!({ "severity": "error", "code": "parser.unexpected" });
    /// assert!(!filter.allows_value(&diag));
    /// ```
    pub fn allows_value(&self, diag: &Value) -> bool {
        let severity = diag
            .get("severity")
            .and_then(Value::as_str)
            .unwrap_or("error");
        let diag_rank = SeverityRank::from_label(severity).unwrap_or(SeverityRank::Error);
        if diag_rank > self.min_severity {
            return false;
        }
        let candidates = diagnostic_candidates(diag);
        if !self.include_patterns.is_empty()
            && !self.include_patterns.iter().any(|pattern| {
                candidates
                    .iter()
                    .any(|candidate| pattern.matches(candidate))
            })
        {
            return false;
        }
        if self.exclude_patterns.iter().any(|pattern| {
            candidates
                .iter()
                .any(|candidate| pattern.matches(candidate))
        }) {
            return false;
        }
        true
    }
}

/// Internal representation of a wildcard pattern.
#[derive(Clone, Debug, Default)]
struct FilterPattern {
    /// The original input string.
    raw: String,
    /// The pattern normalized to ASCII lowercase.
    normalized: String,
}

impl FilterPattern {
    /// Builds a wildcard pattern from a string.
    fn new(value: impl Into<String>) -> Self {
        let raw = value.into();
        Self {
            normalized: raw.to_ascii_lowercase(),
            raw,
        }
    }

    /// Checks whether the candidate string matches the pattern.
    fn matches(&self, candidate: &str) -> bool {
        wildcard_match(&self.normalized, &candidate.to_ascii_lowercase())
    }
}

/// Log level for audit output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AuditLevel {
    /// Disables audit output.
    Off = 0,
    /// Emits errors only.
    Error = 1,
    /// Emits warnings and more severe entries.
    Warning = 2,
    /// Emits informational and more severe entries.
    Info = 3,
    /// Emits debug and more severe entries.
    Debug = 4,
    /// Emits all audit information.
    Trace = 5,
}

impl AuditLevel {
    /// Parses the audit level from a string.
    fn from_label(label: &str) -> Option<Self> {
        match label.to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "error" => Some(Self::Error),
            "warning" => Some(Self::Warning),
            "info" => Some(Self::Info),
            "debug" => Some(Self::Debug),
            "trace" => Some(Self::Trace),
            _ => None,
        }
    }

    /// Maps a diagnostic severity string to an audit level.
    fn from_severity(label: &str) -> Self {
        match label.to_ascii_lowercase().as_str() {
            "warning" => Self::Warning,
            "info" => Self::Info,
            "hint" => Self::Debug,
            _ => Self::Error,
        }
    }
}

/// Filtering policy for audit logs.
///
/// Controls whether to audit a JSON diagnostic, how long to retain it, and whether to anonymize PII.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::filter::AuditPolicy;
/// use serde_json::json;
///
/// let policy = AuditPolicy::parse_assignment(None, "level=info")
///     .expect("parse failed");
/// let mut diag = json!({ "severity": "info", "code": "demo.info" });
/// let _ = policy.apply(&mut diag);
/// ```
#[derive(Clone, Debug)]
pub struct AuditPolicy {
    /// The minimum level included in audit output.
    level: AuditLevel,
    /// Patterns for allowed codes or domains.
    include_patterns: Vec<FilterPattern>,
    /// Patterns for excluded codes or domains.
    exclude_patterns: Vec<FilterPattern>,
    /// Maximum retention period in days.
    retention_days: Option<u32>,
    /// Whether to anonymize personally identifiable information.
    anonymize_pii: bool,
}

impl Default for AuditPolicy {
    fn default() -> Self {
        Self {
            level: AuditLevel::Warning,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            retention_days: None,
            anonymize_pii: false,
        }
    }
}

impl AuditPolicy {
    /// Builds the policy from a `key=value` assignment.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::AuditPolicy;
    ///
    /// let policy = AuditPolicy::parse_assignment(None, "anonymize_pii=true")
    ///     .expect("parse failed");
    /// assert!(policy.anonymize_pii());
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the assignment format is invalid or the key is unknown.
    pub fn parse_assignment(previous: Option<Self>, assignment: &str) -> Result<Self, String> {
        let mut policy = previous.unwrap_or_default();
        let (key, value) = split_assignment(assignment)?;
        match key {
            "level" => {
                policy.level = AuditLevel::from_label(value).ok_or_else(|| {
                    format!(
                        "--audit-policy level は off|error|warning|info|debug|trace のいずれかです (入力: {value})"
                    )
                })?;
            }
            "include" | "include_patterns" => {
                policy.include_patterns.push(FilterPattern::new(value))
            }
            "exclude" | "exclude_patterns" => {
                policy.exclude_patterns.push(FilterPattern::new(value))
            }
            "retention_days" => {
                policy.retention_days = Some(value.parse::<u32>().map_err(|_| {
                    format!("--audit-policy retention_days `{value}` は整数ではありません")
                })?);
            }
            "anonymize_pii" => {
                policy.anonymize_pii = matches!(value, "1" | "true" | "on");
            }
            other => return Err(format!("--audit-policy `{other}` は未サポートのキーです")),
        }
        Ok(policy)
    }

    /// Builds a policy from a JSON object.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::AuditPolicy;
    /// use serde_json::json;
    ///
    /// let value = json!({ "level": "warning", "retention_days": 30 });
    /// let policy = AuditPolicy::from_json(&value).expect("parse failed");
    /// let _ = policy;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the value is not a JSON object or has an invalid audit level.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let mut policy = Self::default();
        let obj = value
            .as_object()
            .ok_or_else(|| "--audit.policy はオブジェクトである必要があります".to_string())?;
        if let Some(level) = obj.get("level").and_then(Value::as_str) {
            policy.level = AuditLevel::from_label(level)
                .ok_or_else(|| format!("audit.policy.level `{level}` は解釈できません"))?;
        }
        parse_pattern_collection(obj.get("include"), &mut policy.include_patterns)?;
        parse_pattern_collection(obj.get("include_patterns"), &mut policy.include_patterns)?;
        parse_pattern_collection(obj.get("exclude"), &mut policy.exclude_patterns)?;
        parse_pattern_collection(obj.get("exclude_patterns"), &mut policy.exclude_patterns)?;
        if let Some(days) = obj.get("retention_days").and_then(Value::as_u64) {
            policy.retention_days = Some(days as u32);
        }
        if let Some(mask) = obj.get("anonymize_pii").and_then(Value::as_bool) {
            policy.anonymize_pii = mask;
        }
        Ok(policy)
    }

    /// Serializes the policy to JSON.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::AuditPolicy;
    ///
    /// let policy = AuditPolicy::parse_assignment(None, "level=error")
    ///     .expect("parse failed");
    /// let value = policy.to_value();
    /// assert!(value.get("level").is_some());
    /// ```
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert(
            "level".to_string(),
            json!(match self.level {
                AuditLevel::Off => "off",
                AuditLevel::Error => "error",
                AuditLevel::Warning => "warning",
                AuditLevel::Info => "info",
                AuditLevel::Debug => "debug",
                AuditLevel::Trace => "trace",
            }),
        );
        if let Some(days) = self.retention_days {
            map.insert("retention_days".to_string(), json!(days));
        }
        if self.anonymize_pii {
            map.insert("anonymize_pii".to_string(), json!(true));
        }
        if !self.include_patterns.is_empty() {
            map.insert(
                "include_patterns".to_string(),
                Value::Array(
                    self.include_patterns
                        .iter()
                        .map(|pattern| Value::String(pattern.raw.clone()))
                        .collect(),
                ),
            );
        }
        if !self.exclude_patterns.is_empty() {
            map.insert(
                "exclude_patterns".to_string(),
                Value::Array(
                    self.exclude_patterns
                        .iter()
                        .map(|pattern| Value::String(pattern.raw.clone()))
                        .collect(),
                ),
            );
        }
        Value::Object(map)
    }

    /// Applies the policy to a JSON diagnostic and returns the outcome.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::AuditPolicy;
    /// use serde_json::json;
    ///
    /// let policy = AuditPolicy::parse_assignment(None, "level=error")
    ///     .expect("parse failed");
    /// let mut diag = json!({
    ///     "severity": "warning",
    ///     "audit": { "metadata": {} },
    ///     "audit_metadata": {}
    /// });
    /// let result = policy.apply(&mut diag);
    /// assert!(result.dropped);
    /// ```
    pub fn apply(&self, diag: &mut Value) -> AuditEnforcement {
        let mut enforcement = AuditEnforcement::default();
        if !self.allows(diag) {
            enforcement.dropped = true;
            if let Some(obj) = diag.as_object_mut() {
                obj.insert("audit".to_string(), Value::Null);
                if let Some(meta) = obj
                    .entry("audit_metadata".to_string())
                    .or_insert_with(|| Value::Object(Map::new()))
                    .as_object_mut()
                {
                    meta.insert("audit.policy.dropped".to_string(), Value::Bool(true));
                }
            }
        }
        if self.anonymize_pii {
            enforcement.anonymized = true;
            if let Some(obj) = diag.as_object_mut() {
                if let Some(meta) = obj
                    .entry("audit_metadata".to_string())
                    .or_insert_with(|| Value::Object(Map::new()))
                    .as_object_mut()
                {
                    meta.insert("privacy.anonymized".to_string(), Value::Bool(true));
                }
                if let Some(audit) = obj
                    .entry("audit".to_string())
                    .or_insert_with(|| Value::Object(Map::new()))
                    .as_object_mut()
                {
                    let metadata_entry = audit
                        .entry("metadata".to_string())
                        .or_insert_with(|| Value::Object(Map::new()));
                    if let Some(metadata) = metadata_entry.as_object_mut() {
                        metadata.insert("privacy.redacted".to_string(), Value::Bool(true));
                    }
                }
            }
        }
        enforcement
    }

    /// Checks whether the JSON diagnostic qualifies for auditing.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::AuditPolicy;
    /// use serde_json::json;
    ///
    /// let policy = AuditPolicy::parse_assignment(None, "level=info")
    ///     .expect("parse failed");
    /// let diag = json!({ "severity": "warning", "code": "demo.warning" });
    /// assert!(policy.allows(&diag));
    /// ```
    pub fn allows(&self, diag: &Value) -> bool {
        if self.level == AuditLevel::Off {
            return false;
        }
        let severity = diag
            .get("severity")
            .and_then(Value::as_str)
            .unwrap_or("error");
        let severity_level = AuditLevel::from_severity(severity);
        if self.level < severity_level {
            return false;
        }
        let candidates = diagnostic_candidates(diag);
        if !self.include_patterns.is_empty()
            && !self.include_patterns.iter().any(|pattern| {
                candidates
                    .iter()
                    .any(|candidate| pattern.matches(candidate))
            })
        {
            return false;
        }
        if self.exclude_patterns.iter().any(|pattern| {
            candidates
                .iter()
                .any(|candidate| pattern.matches(candidate))
        }) {
            return false;
        }
        true
    }

    /// Returns whether the policy anonymizes PII.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::diagnostic::filter::AuditPolicy;
    ///
    /// let policy = AuditPolicy::parse_assignment(None, "anonymize_pii=on")
    ///     .expect("parse failed");
    /// assert!(policy.anonymize_pii());
    /// ```
    pub fn anonymize_pii(&self) -> bool {
        self.anonymize_pii
    }
}

/// Flags describing the outcome of applying the audit policy.
#[derive(Default)]
pub struct AuditEnforcement {
    /// Whether the policy excluded the diagnostic from auditing.
    pub dropped: bool,
    /// Whether anonymization was applied.
    pub anonymized: bool,
}

/// Extracts a list of patterns from a JSON value.
fn parse_pattern_collection(
    value: Option<&Value>,
    target: &mut Vec<FilterPattern>,
) -> Result<(), String> {
    match value {
        None => Ok(()),
        Some(Value::Array(items)) => {
            for entry in items {
                if let Some(text) = entry.as_str() {
                    target.push(FilterPattern::new(text));
                } else {
                    return Err("フィルタパターンは文字列である必要があります".to_string());
                }
            }
            Ok(())
        }
        Some(Value::String(text)) => {
            target.push(FilterPattern::new(text));
            Ok(())
        }
        _ => Err("フィルタパターンは文字列または文字列配列として指定してください".to_string()),
    }
}

/// Extracts candidate codes and domains from a JSON diagnostic.
fn diagnostic_candidates(diag: &Value) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(code) = diag.get("code").and_then(Value::as_str) {
        candidates.push(code.to_ascii_lowercase());
    }
    if let Some(codes) = diag.get("codes").and_then(Value::as_array) {
        for entry in codes {
            if let Some(code) = entry.as_str() {
                candidates.push(code.to_ascii_lowercase());
            }
        }
    }
    if let Some(domain) = diag.get("domain").and_then(Value::as_str) {
        candidates.push(domain.to_ascii_lowercase());
    }
    candidates
}

/// Splits a `key=value` assignment.
fn split_assignment(spec: &str) -> Result<(&str, &str), String> {
    let mut parts = spec.splitn(2, '=');
    let key = parts
        .next()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "キーと値を `key=value` 形式で指定してください".to_string())?;
    let value = parts
        .next()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "値を含まない `key=value` 指定になっています".to_string())?;
    Ok((key, value))
}

/// Matches a wildcard pattern containing `*` and `?`.
fn wildcard_match(pattern: &str, candidate: &str) -> bool {
    let mut pat_bytes = Vec::with_capacity(pattern.len());
    let mut last_star = false;
    for byte in pattern.as_bytes() {
        if *byte == b'*' {
            if last_star {
                continue;
            }
            last_star = true;
        } else {
            last_star = false;
        }
        pat_bytes.push(*byte);
    }
    let cand_bytes = candidate.as_bytes();
    let (mut p_idx, mut c_idx, mut star_idx, mut match_idx) = (0usize, 0usize, None, 0usize);
    while c_idx < cand_bytes.len() {
        if p_idx < pat_bytes.len()
            && (pat_bytes[p_idx] == b'?' || pat_bytes[p_idx] == cand_bytes[c_idx])
        {
            p_idx += 1;
            c_idx += 1;
        } else if p_idx < pat_bytes.len() && pat_bytes[p_idx] == b'*' {
            star_idx = Some(p_idx);
            match_idx = c_idx;
            p_idx += 1;
        } else if let Some(star) = star_idx {
            p_idx = star + 1;
            match_idx += 1;
            c_idx = match_idx;
        } else {
            return false;
        }
    }
    while p_idx < pat_bytes.len() && pat_bytes[p_idx] == b'*' {
        p_idx += 1;
    }
    p_idx == pat_bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_pattern_matches_variations() {
        let pattern = FilterPattern::new("effects.*");
        assert!(pattern.matches("effects.contract.stage_mismatch"));
        assert!(!pattern.matches("parser.stage_mismatch"));
        let pattern = FilterPattern::new("parser.?rror");
        assert!(pattern.matches("parser.error"));
        assert!(!pattern.matches("parser.longerror"));
    }

    #[test]
    fn diagnostic_filter_enforces_severity() {
        let mut diag = json!({
            "severity": "info",
            "code": "demo.info",
            "domain": "parser"
        });
        let filter = DiagnosticFilter {
            min_severity: SeverityRank::Warning,
            ..DiagnosticFilter::default()
        };
        assert!(!filter.allows_value(&diag));
        diag["severity"] = json!("warning");
        assert!(filter.allows_value(&diag));
    }

    #[test]
    fn audit_policy_drops_when_level_lower() {
        let policy = AuditPolicy {
            level: AuditLevel::Error,
            ..AuditPolicy::default()
        };
        let mut diag = json!({
            "severity": "warning",
            "code": "demo.warning",
            "audit": { "metadata": {}},
            "audit_metadata": {}
        });
        let result = policy.apply(&mut diag);
        assert!(result.dropped);
        assert_eq!(diag["audit"], Value::Null);
    }
}
