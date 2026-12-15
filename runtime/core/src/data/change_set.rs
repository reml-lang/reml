//! Change-set types for `std.db.migration.*`.
//!
//! Individual changes are recorded as `ChangeEntry` values. A `ChangeSet` owns the entries and their summary.
//! The `data` module re-exports these types and defines the separate schema facade.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Severity of a Config or Data change.
///
/// The default severity is `Warning`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::data::ChangeSeverity;
/// let severity = ChangeSeverity::default();
/// assert_eq!(severity, ChangeSeverity::Warning);
/// ```
///
/// # Notes
///
/// - The caller owns the constructed value.
/// - No borrow is retained, so there are no borrowed lifetime constraints.
/// - Thread safety follows the enum's `Send` and `Sync` implementations.
///
/// # See also
///
/// - [ChangeEntry]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChangeSeverity {
    /// Informational change.
    Info,
    /// Change that warrants attention.
    #[default]
    Warning,
    /// Critical change.
    Error,
}

/// Kind of operation represented by a change.
///
/// # Examples
///
/// ```
/// # use reml_runtime::data::ChangeOperation;
/// let op = ChangeOperation::Added;
/// assert_eq!(op, ChangeOperation::Added);
/// ```
///
/// # Notes
///
/// - The caller owns the constructed value.
/// - No borrow is retained, so there are no borrowed lifetime constraints.
/// - Thread safety follows the enum's `Send` and `Sync` implementations.
///
/// # See also
///
/// - [ChangeEntry]
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChangeOperation {
    /// An entry was added.
    Added,
    /// An entry was removed.
    Removed,
    /// An entry was updated.
    Updated,
}

/// Individual diff entry.
///
/// The operation determines whether `previous` and `current` are present.
///
/// # Examples
///
/// ```
/// # use reml_runtime::data::{ChangeEntry, ChangeOperation, ChangeSeverity};
/// # use serde_json::json;
/// let entry = ChangeEntry::added(vec!["project".into()], json!("app"))
///     .with_severity(ChangeSeverity::Warning);
/// assert_eq!(entry.op, ChangeOperation::Added);
/// assert!(entry.previous.is_none());
/// assert!(entry.current.is_some());
/// ```
///
/// # Notes
///
/// - The caller owns the returned value.
/// - No borrow is retained, so there are no borrowed lifetime constraints.
/// - Thread safety follows the inner [Value]'s `Send` and `Sync` implementations.
///
/// # See also
///
/// - [ChangeSet]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChangeEntry {
    /// Kind of change operation.
    pub op: ChangeOperation,
    /// Path segments identifying where the change occurred.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<String>,
    /// Value before the change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Value>,
    /// Value after the change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<Value>,
    /// Severity of the change.
    #[serde(default)]
    pub severity: ChangeSeverity,
    /// Additional message for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl ChangeEntry {
    /// Creates a change entry for an addition.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::{ChangeEntry, ChangeOperation};
    /// # use serde_json::json;
    /// let entry = ChangeEntry::added(vec!["project".into()], json!("app"));
    /// assert_eq!(entry.op, ChangeOperation::Added);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the inner [Value]'s `Send` and `Sync` implementations.
    ///
    /// # See also
    ///
    /// - [ChangeEntry::removed]
    /// - [ChangeEntry::updated]
    pub fn added(path: Vec<String>, current: Value) -> Self {
        Self {
            op: ChangeOperation::Added,
            path,
            previous: None,
            current: Some(current),
            severity: ChangeSeverity::Warning,
            message: None,
        }
    }

    /// Creates a change entry for a removal.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::{ChangeEntry, ChangeOperation};
    /// # use serde_json::json;
    /// let entry = ChangeEntry::removed(vec!["dsl".into()], json!("old"));
    /// assert_eq!(entry.op, ChangeOperation::Removed);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the inner [Value]'s `Send` and `Sync` implementations.
    ///
    /// # See also
    ///
    /// - [ChangeEntry::added]
    /// - [ChangeEntry::updated]
    pub fn removed(path: Vec<String>, previous: Value) -> Self {
        Self {
            op: ChangeOperation::Removed,
            path,
            previous: Some(previous),
            current: None,
            severity: ChangeSeverity::Warning,
            message: None,
        }
    }

    /// Creates a change entry for an update.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::{ChangeEntry, ChangeOperation};
    /// # use serde_json::json;
    /// let entry = ChangeEntry::updated(vec!["build".into()], json!("debug"), json!("release"));
    /// assert_eq!(entry.op, ChangeOperation::Updated);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the inner [Value]'s `Send` and `Sync` implementations.
    ///
    /// # See also
    ///
    /// - [ChangeEntry::added]
    /// - [ChangeEntry::removed]
    pub fn updated(path: Vec<String>, previous: Value, current: Value) -> Self {
        Self {
            op: ChangeOperation::Updated,
            path,
            previous: Some(previous),
            current: Some(current),
            severity: ChangeSeverity::Warning,
            message: None,
        }
    }

    /// Sets the severity.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::{ChangeEntry, ChangeSeverity};
    /// # use serde_json::json;
    /// let entry = ChangeEntry::added(vec!["schema".into()], json!(1))
    ///     .with_severity(ChangeSeverity::Error);
    /// assert_eq!(entry.severity, ChangeSeverity::Error);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the value, and this operation consumes `self`.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the inner [Value]'s `Send` and `Sync` implementations.
    ///
    /// # See also
    ///
    /// - [ChangeEntry::with_message]
    pub fn with_severity(mut self, severity: ChangeSeverity) -> Self {
        self.severity = severity;
        self
    }

    /// Sets the message.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::ChangeEntry;
    /// # use serde_json::json;
    /// let entry = ChangeEntry::added(vec!["schema".into()], json!(1))
    ///     .with_message("breaking change");
    /// assert_eq!(entry.message.as_deref(), Some("breaking change"));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the value, and this operation consumes `self`.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the inner [Value]'s `Send` and `Sync` implementations.
    ///
    /// # See also
    ///
    /// - [ChangeEntry::with_severity]
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// Change set containing the complete diff and its summary.
///
/// # Examples
///
/// ```
/// # use reml_runtime::data::{ChangeEntry, ChangeSet};
/// # use serde_json::json;
/// let entries = vec![ChangeEntry::added(vec!["project".into()], json!("app"))];
/// let change_set = ChangeSet::from_entries(entries);
/// assert_eq!(change_set.summary.total(), 1);
/// ```
///
/// # Notes
///
/// - The caller owns the change set.
/// - No borrow is retained, so there are no borrowed lifetime constraints.
/// - Thread safety follows the implementations of the inner [ChangeEntry] and [Value].
///
/// # See also
///
/// - [ChangeEntry]
/// - [ChangeSummary]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChangeSet {
    /// Individual change entries.
    pub entries: Vec<ChangeEntry>,
    /// Counts of additions, removals, and updates.
    pub summary: ChangeSummary,
}

impl ChangeSet {
    /// Creates an empty change set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::ChangeSet;
    /// let change_set = ChangeSet::new();
    /// assert!(change_set.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the implementations of the inner [ChangeEntry] and [Value].
    ///
    /// # See also
    ///
    /// - [ChangeSet::from_entries]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            summary: ChangeSummary::default(),
        }
    }

    /// Builds a change set from its entries.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::{ChangeEntry, ChangeSet};
    /// # use serde_json::json;
    /// let entries = vec![ChangeEntry::removed(vec!["dsl".into()], json!("old"))];
    /// let change_set = ChangeSet::from_entries(entries);
    /// assert_eq!(change_set.summary.removed, 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the implementations of the inner [ChangeEntry] and [Value].
    ///
    /// # See also
    ///
    /// - [ChangeSet::push]
    pub fn from_entries(entries: Vec<ChangeEntry>) -> Self {
        let mut summary = ChangeSummary::default();
        for entry in &entries {
            summary.register(entry);
        }
        Self { entries, summary }
    }

    /// Adds an entry.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::{ChangeEntry, ChangeSet};
    /// # use serde_json::json;
    /// let mut change_set = ChangeSet::new();
    /// change_set.push(ChangeEntry::updated(
    ///     vec!["build".into()],
    ///     json!("debug"),
    ///     json!("release"),
    /// ));
    /// assert_eq!(change_set.summary.updated, 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the value.
    /// - No borrow is retained, so there are no borrowed lifetime constraints.
    /// - Thread safety follows the implementations of the inner [ChangeEntry] and [Value].
    ///
    /// # See also
    ///
    /// - [ChangeSet::from_entries]
    pub fn push(&mut self, entry: ChangeEntry) {
        self.summary.register(&entry);
        self.entries.push(entry);
    }

    /// Returns whether the change set is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::ChangeSet;
    /// let change_set = ChangeSet::new();
    /// assert!(change_set.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows the change set without taking ownership.
    /// - The borrow lasts only for the call.
    /// - Thread safety follows the implementations of the inner [ChangeEntry] and [Value].
    ///
    /// # See also
    ///
    /// - [ChangeSet::new]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for ChangeSet {
    fn default() -> Self {
        Self::new()
    }
}

/// Summary of a diff.
///
/// # Examples
///
/// ```
/// # use reml_runtime::data::ChangeSummary;
/// let summary = ChangeSummary {
///     added: 1,
///     removed: 2,
///     updated: 3,
/// };
/// assert_eq!(summary.total(), 6);
/// ```
///
/// # Notes
///
/// - The caller owns the constructed value.
/// - No borrow is retained, so there are no borrowed lifetime constraints.
/// - Thread safety follows the `Send` and `Sync` implementations of `usize`.
///
/// # See also
///
/// - [ChangeSet]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ChangeSummary {
    /// Number of additions.
    pub added: usize,
    /// Number of removals.
    pub removed: usize,
    /// Number of updates.
    pub updated: usize,
}

impl ChangeSummary {
    /// Increments the count for the given change operation.
    fn register(&mut self, entry: &ChangeEntry) {
        match entry.op {
            ChangeOperation::Added => self.added = self.added.saturating_add(1),
            ChangeOperation::Removed => self.removed = self.removed.saturating_add(1),
            ChangeOperation::Updated => self.updated = self.updated.saturating_add(1),
        }
    }

    /// Returns the total number of changes.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::data::ChangeSummary;
    /// let summary = ChangeSummary {
    ///     added: 1,
    ///     removed: 1,
    ///     updated: 1,
    /// };
    /// assert_eq!(summary.total(), 3);
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows the summary without taking ownership.
    /// - The borrow lasts only for the call.
    /// - Thread safety follows the `Send` and `Sync` implementations of `usize`.
    ///
    /// # See also
    ///
    /// - [ChangeSummary]
    pub fn total(&self) -> usize {
        self.added + self.removed + self.updated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summary_tracks_counts() {
        let mut change_set = ChangeSet::new();
        change_set.push(ChangeEntry::added(vec!["project".into()], json!("app")));
        change_set.push(ChangeEntry::removed(vec!["dsl".into()], json!("old")));
        change_set.push(ChangeEntry::updated(
            vec!["build".into(), "optimize".into()],
            json!("debug"),
            json!("release"),
        ));
        assert_eq!(change_set.summary.added, 1);
        assert_eq!(change_set.summary.removed, 1);
        assert_eq!(change_set.summary.updated, 1);
        assert_eq!(change_set.summary.total(), 3);
    }

    #[test]
    fn severity_and_message_are_optional() {
        let entry = ChangeEntry::added(vec!["schema".into()], json!(1))
            .with_severity(ChangeSeverity::Error)
            .with_message("breaking change");
        assert_eq!(entry.severity, ChangeSeverity::Error);
        assert_eq!(entry.message.as_deref(), Some("breaking change"));
    }
}
