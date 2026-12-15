//! Utilities for copying collection changes into
//! `AuditEnvelope.change_set`.
//!
//! Serializes the minimum `ChangeSet` data defined by
//! `docs/spec/3-7-core-config-data.md` to JSON, including added, removed, and
//! updated entries and stage metadata.

use std::{error, fmt};

use serde::Serialize;
use serde_json::{json, Value};

use super::persistent::btree::{PersistentMap, PersistentSet};

/// Default origin for audit records.
const DEFAULT_ORIGIN: &str = "collections";
/// Default audit policy identifier.
const DEFAULT_POLICY: &str = "collections.audit.v1";
/// Default audit stage identifier.
const DEFAULT_STAGE: &str = "stable";
/// Default audit category.
const DEFAULT_CATEGORY: &str = "collections.diff";

/// Diff snapshot for the audit log.
///
/// A `ChangeSet` carries changes from the collections facade to the audit
/// log, including individual entries and audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::map_diff_to_changes;
/// use reml_runtime::collections::persistent::btree::PersistentMap;
///
/// let base = PersistentMap::new().insert("alpha", 1);
/// let updated = base.insert("alpha", 2).insert("beta", 3);
/// let change_set = map_diff_to_changes(&base, &updated).expect("diff");
/// assert_eq!(change_set.total(), 2);
/// ```
#[derive(Debug, Clone)]
pub struct ChangeSet {
    /// Kind of diff.
    kind: ChangeSetKind,
    /// Diff entries to audit.
    items: Vec<ChangeItem>,
    /// Audit origin.
    origin: &'static str,
    /// Audit policy identifier.
    policy: &'static str,
    /// Audit stage identifier.
    stage: &'static str,
    /// Audit category.
    category: &'static str,
}

impl ChangeSet {
    /// Internal helper that builds a change set for auditing.
    fn new(kind: ChangeSetKind, items: Vec<ChangeItem>) -> Self {
        Self {
            kind,
            items,
            origin: DEFAULT_ORIGIN,
            policy: DEFAULT_POLICY,
            stage: DEFAULT_STAGE,
            category: DEFAULT_CATEGORY,
        }
    }

    /// Returns the kind of diff.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::{map_diff_to_changes, ChangeSetKind};
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let base = PersistentMap::new().insert("alpha", 1);
    /// let updated = base.insert("beta", 2);
    /// let change_set = map_diff_to_changes(&base, &updated).expect("diff");
    /// assert_eq!(change_set.kind(), ChangeSetKind::MapDiff);
    /// ```
    pub fn kind(&self) -> ChangeSetKind {
        self.kind
    }

    /// Restores a change set from a JSON value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::ChangeSet;
    /// use serde_json::json;
    ///
    /// let value = json!({
    ///     "kind": "collections.diff.map",
    ///     "items": [],
    /// });
    /// let change_set = ChangeSet::from_value(value).expect("parse");
    /// assert_eq!(change_set.total(), 0);
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `Err` if `kind` or `items` is missing.
    /// - Returns `Err` if an element of `items` has an invalid format.
    pub fn from_value(value: Value) -> Result<Self, AuditBridgeError> {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .and_then(ChangeSetKind::from_label)
            .ok_or_else(|| AuditBridgeError::new("change set missing valid kind"))?;
        let items = value
            .get("items")
            .and_then(Value::as_array)
            .ok_or_else(|| AuditBridgeError::new("change set missing items array"))?
            .iter()
            .map(ChangeItem::from_value)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ChangeSet::new(kind, items))
    }

    /// Returns the counts by change kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::map_diff_to_changes;
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let base = PersistentMap::new().insert("alpha", 1);
    /// let updated = base.insert("beta", 2);
    /// let summary = map_diff_to_changes(&base, &updated).expect("diff").summary();
    /// assert_eq!(summary.added, 1);
    /// assert_eq!(summary.removed, 0);
    /// ```
    pub fn summary(&self) -> ChangeSummary {
        let mut summary = ChangeSummary::default();
        for item in &self.items {
            summary.register(item);
        }
        summary
    }

    /// Returns the total number of changes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::set_diff_to_changes;
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let base = PersistentSet::new().insert("alpha");
    /// let updated = base.insert("beta");
    /// let change_set = set_diff_to_changes(&base, &updated).expect("diff");
    /// assert_eq!(change_set.total(), 1);
    /// ```
    pub fn total(&self) -> usize {
        self.items.len()
    }

    /// Returns a JSON value suitable for the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::set_diff_to_changes;
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let base = PersistentSet::new().insert("alpha");
    /// let updated = base.insert("beta");
    /// let value = set_diff_to_changes(&base, &updated)
    ///     .expect("diff")
    ///     .to_value();
    /// assert_eq!(value["summary"]["added"], 1);
    /// ```
    pub fn to_value(&self) -> Value {
        self.clone().into_value()
    }

    /// Builds the JSON embedded in the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::map_diff_to_changes;
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let base = PersistentMap::new().insert("alpha", 1);
    /// let updated = base.insert("alpha", 2);
    /// let value = map_diff_to_changes(&base, &updated)
    ///     .expect("diff")
    ///     .into_value();
    /// assert_eq!(value["summary"]["updated"], 1);
    /// ```
    pub fn into_value(self) -> Value {
        let summary = self.summary();
        let Self {
            kind,
            items,
            origin,
            policy,
            stage,
            category,
        } = self;
        let items = items
            .into_iter()
            .map(ChangeItem::into_value)
            .collect::<Vec<_>>();
        json!({
            "origin": origin,
            "policy": policy,
            "category": category,
            "stage": stage,
            "kind": kind.label(),
            "summary": {
                "added": summary.added,
                "removed": summary.removed,
                "updated": summary.updated,
                "total": summary.total(),
            },
            "metadata": {
                "stage": stage,
                "category": category,
                "kind": kind.label(),
                "origin": origin,
            },
            "items": items,
            "total": summary.total(),
        })
    }
}

/// Kind of diff.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::ChangeSetKind;
///
/// let kind = ChangeSetKind::MapDiff;
/// assert_eq!(kind.label(), "collections.diff.map");
/// assert_eq!(ChangeSetKind::from_label(kind.label()), Some(kind));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChangeSetKind {
    /// Difference between maps.
    MapDiff,
    /// Difference between sets.
    SetDiff,
}

impl ChangeSetKind {
    /// Returns the label for this kind.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::ChangeSetKind;
    ///
    /// assert_eq!(ChangeSetKind::SetDiff.label(), "collections.diff.set");
    /// ```
    pub fn label(self) -> &'static str {
        match self {
            Self::MapDiff => "collections.diff.map",
            Self::SetDiff => "collections.diff.set",
        }
    }

    /// Resolves a diff kind from its label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::ChangeSetKind;
    ///
    /// assert_eq!(
    ///     ChangeSetKind::from_label("collections.diff.set"),
    ///     Some(ChangeSetKind::SetDiff)
    /// );
    /// ```
    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "collections.diff.map" => Some(Self::MapDiff),
            "collections.diff.set" => Some(Self::SetDiff),
            _ => None,
        }
    }
}

/// Diff summary.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::ChangeSummary;
///
/// let summary = ChangeSummary {
///     added: 1,
///     removed: 0,
///     updated: 2,
/// };
/// assert_eq!(summary.total(), 3);
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChangeSummary {
    /// Number of additions.
    pub added: usize,
    /// Number of removals.
    pub removed: usize,
    /// Number of updates.
    pub updated: usize,
}

impl ChangeSummary {
    /// Updates the count for the given diff entry.
    fn register(&mut self, item: &ChangeItem) {
        match item {
            ChangeItem::Added { .. } => self.added = self.added.saturating_add(1),
            ChangeItem::Removed { .. } => self.removed = self.removed.saturating_add(1),
            ChangeItem::Updated { .. } => self.updated = self.updated.saturating_add(1),
        }
    }

    /// Returns the total count.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::ChangeSummary;
    ///
    /// let summary = ChangeSummary {
    ///     added: 1,
    ///     removed: 1,
    ///     updated: 0,
    /// };
    /// assert_eq!(summary.total(), 2);
    /// ```
    pub fn total(self) -> usize {
        self.added + self.removed + self.updated
    }
}

/// Individual change.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::ChangeItem;
/// use serde_json::json;
///
/// let item = ChangeItem::Added {
///     key: json!("alpha"),
///     value: json!(1),
/// };
/// if let ChangeItem::Added { key, value } = item {
///     assert_eq!(key, json!("alpha"));
///     assert_eq!(value, json!(1));
/// }
/// ```
#[derive(Debug, Clone)]
pub enum ChangeItem {
    /// An entry was added.
    Added {
        /// Key of the added entry.
        key: Value,
        /// Value after the addition.
        value: Value,
    },
    /// An entry was removed.
    Removed {
        /// Key of the removed entry.
        key: Value,
        /// Value before removal.
        value: Value,
    },
    /// An entry was updated.
    Updated {
        /// Key of the updated entry.
        key: Value,
        /// Value before the update.
        previous: Value,
        /// Value after the update.
        current: Value,
    },
}

impl ChangeItem {
    /// Internal helper for building an addition.
    fn added(key: Value, value: Value) -> Self {
        Self::Added { key, value }
    }

    /// Internal helper for building a removal.
    fn removed(key: Value, value: Value) -> Self {
        Self::Removed { key, value }
    }

    /// Internal helper for building an update.
    fn updated(key: Value, previous: Value, current: Value) -> Self {
        Self::Updated {
            key,
            previous,
            current,
        }
    }

    /// Converts the entry to the audit log format.
    fn into_value(self) -> Value {
        match self {
            Self::Added { key, value } => json!({
                "kind": "collections.diff.added",
                "key": key,
                "current": value,
            }),
            Self::Removed { key, value } => json!({
                "kind": "collections.diff.removed",
                "key": key,
                "previous": value,
            }),
            Self::Updated {
                key,
                previous,
                current,
            } => json!({
                "kind": "collections.diff.updated",
                "key": key,
                "previous": previous,
                "current": current,
            }),
        }
    }

    /// Restores a diff entry from the audit log format.
    fn from_value(value: &Value) -> Result<Self, AuditBridgeError> {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| AuditBridgeError::new("change item missing kind"))?;
        let key = value
            .get("key")
            .cloned()
            .ok_or_else(|| AuditBridgeError::new("change item missing key"))?;
        match kind {
            "collections.diff.added" => {
                let current = value
                    .get("current")
                    .cloned()
                    .ok_or_else(|| AuditBridgeError::new("added item missing current value"))?;
                Ok(Self::added(key, current))
            }
            "collections.diff.removed" => {
                let previous = value
                    .get("previous")
                    .cloned()
                    .ok_or_else(|| AuditBridgeError::new("removed item missing previous value"))?;
                Ok(Self::removed(key, previous))
            }
            "collections.diff.updated" => {
                let previous = value
                    .get("previous")
                    .cloned()
                    .ok_or_else(|| AuditBridgeError::new("updated item missing previous value"))?;
                let current = value
                    .get("current")
                    .cloned()
                    .ok_or_else(|| AuditBridgeError::new("updated item missing current value"))?;
                Ok(Self::updated(key, previous, current))
            }
            other => Err(AuditBridgeError::new(format!(
                "unknown change item kind: {other}"
            ))),
        }
    }
}

/// Error converting data with `serde_json`.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::AuditBridgeError;
///
/// let err = AuditBridgeError::new("invalid value");
/// assert_eq!(err.to_string(), "Collections.audit_bridge error: invalid value");
/// ```
#[derive(Debug)]
pub struct AuditBridgeError {
    /// String containing the error details.
    message: String,
}

impl AuditBridgeError {
    /// Creates an error from its message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::audit_bridge::AuditBridgeError;
    ///
    /// let err = AuditBridgeError::new("missing field");
    /// assert_eq!(err.to_string(), "Collections.audit_bridge error: missing field");
    /// ```
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for AuditBridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Collections.audit_bridge error: {}", self.message)
    }
}

impl error::Error for AuditBridgeError {}

impl From<serde_json::Error> for AuditBridgeError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(err.to_string())
    }
}

/// Converts a map diff to a change set.
///
/// Compares `base` with `delta` and returns their additions, removals,
/// and updates as an audit `ChangeSet`.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::map_diff_to_changes;
/// use reml_runtime::collections::persistent::btree::PersistentMap;
///
/// let base = PersistentMap::new().insert("alpha", 1).insert("beta", 2);
/// let updated = base.insert("beta", 3).insert("gamma", 4);
/// let change_set = map_diff_to_changes(&base, &updated).expect("diff");
/// let summary = change_set.summary();
/// assert_eq!(summary.added, 1);
/// assert_eq!(summary.updated, 1);
/// assert_eq!(summary.removed, 0);
/// ```
///
/// # Errors
///
/// Returns `Err` if a key or value cannot be converted to JSON.
pub fn map_diff_to_changes<K, V>(
    base: &PersistentMap<K, V>,
    delta: &PersistentMap<K, V>,
) -> Result<ChangeSet, AuditBridgeError>
where
    K: Ord + Clone + Serialize,
    V: Clone + Serialize,
{
    let mut items = Vec::new();
    let base_map = base.clone().into_map();
    let delta_map = delta.clone().into_map();

    for (key, value) in base_map.iter() {
        match delta_map.get(key) {
            Some(next_value) => {
                let previous = to_value(value)?;
                let current = to_value(next_value)?;
                if previous != current {
                    items.push(ChangeItem::updated(to_value(key)?, previous, current));
                }
            }
            None => items.push(ChangeItem::removed(to_value(key)?, to_value(value)?)),
        }
    }

    for (key, value) in delta_map.iter() {
        if !base_map.contains_key(key) {
            items.push(ChangeItem::added(to_value(key)?, to_value(value)?));
        }
    }

    Ok(ChangeSet::new(ChangeSetKind::MapDiff, items))
}

/// Converts a set diff to a change set.
///
/// Compares `base` with `delta` and returns their additions and
/// removals as an audit `ChangeSet`.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::audit_bridge::set_diff_to_changes;
/// use reml_runtime::collections::persistent::btree::PersistentSet;
///
/// let base = PersistentSet::new().insert("alpha").insert("beta");
/// let updated = base.insert("gamma");
/// let change_set = set_diff_to_changes(&base, &updated).expect("diff");
/// let summary = change_set.summary();
/// assert_eq!(summary.added, 1);
/// assert_eq!(summary.removed, 0);
/// ```
///
/// # Errors
///
/// Returns `Err` if a value cannot be converted to JSON.
pub fn set_diff_to_changes<T>(
    base: &PersistentSet<T>,
    delta: &PersistentSet<T>,
) -> Result<ChangeSet, AuditBridgeError>
where
    T: Ord + Clone + Serialize,
{
    let mut items = Vec::new();
    let base_set = base.clone().into_set();
    let delta_set = delta.clone().into_set();

    for value in base_set.iter() {
        if !delta_set.contains(value) {
            items.push(ChangeItem::removed(to_value(value)?, json!(true)));
        }
    }

    for value in delta_set.iter() {
        if !base_set.contains(value) {
            items.push(ChangeItem::added(to_value(value)?, json!(true)));
        }
    }

    Ok(ChangeSet::new(ChangeSetKind::SetDiff, items))
}

/// Internal helper for converting a value to `serde_json::Value`.
fn to_value<T: Serialize>(value: &T) -> Result<Value, AuditBridgeError> {
    serde_json::to_value(value).map_err(AuditBridgeError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::persistent::btree::{PersistentMap, PersistentSet};

    #[test]
    fn map_diff_detects_changes() {
        let base = PersistentMap::new().insert("alpha", 1).insert("beta", 2);
        let updated = base.insert("beta", 3).insert("gamma", 4);

        let change_set = map_diff_to_changes(&base, &updated).expect("diff");
        let summary = change_set.summary();
        assert_eq!(summary.added, 1);
        assert_eq!(summary.updated, 1);
        assert_eq!(summary.removed, 0);

        let json = change_set.into_value();
        assert_eq!(json["summary"]["total"], 2);
        assert_eq!(
            json["items"][0]["kind"],
            Value::String("collections.diff.updated".into())
        );
    }

    #[test]
    fn set_diff_detects_changes() {
        let base = PersistentSet::new().insert("alpha").insert("beta");
        let updated = base.insert("gamma");
        let change_set = set_diff_to_changes(&base, &updated).expect("diff");
        let summary = change_set.summary();
        assert_eq!(summary.added, 1);
        assert_eq!(summary.removed, 0);
        assert_eq!(summary.updated, 0);
        let json = change_set.into_value();
        assert_eq!(json["summary"]["added"], 1);
    }
}
