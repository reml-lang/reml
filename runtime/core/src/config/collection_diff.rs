//! Diff schema representation and conversions for Config and Data.
//!
//! Converts a `ChangeSet` into a JSON-compatible diff for the audit log
//! and Config consumers.

use serde::Serialize;
use serde_json::{json, Number, Value};

use crate::{
    collections::audit_bridge::{AuditBridgeError, ChangeSet, ChangeSetKind},
    prelude::iter::EffectLabels,
};

/// Default origin when the diff metadata omits it.
const DEFAULT_ORIGIN: &str = "collections";
/// Default policy when the diff metadata omits it.
const DEFAULT_POLICY: &str = "collections.audit.v1";
/// Default stage when the diff metadata omits it.
const DEFAULT_STAGE: &str = "stable";
/// Default category when the diff metadata omits it.
const DEFAULT_CATEGORY: &str = "collections.diff";

/// SchemaDiff-compatible representation for Config and Data.
///
/// Intermediate representation for converting a `ChangeSet` to the JSON defined by the Config and Data specifications.
///
/// # Examples
///
/// ```
/// # use reml_runtime::collections::persistent::btree::PersistentMap;
/// # use reml_runtime::config::SchemaDiff;
/// let base = PersistentMap::new().insert("alpha", 1).insert("beta", 2);
/// let delta = base.insert("beta", 3);
/// let change_set = base.diff_change_set(&delta).expect("diff");
/// let schema_diff = SchemaDiff::from_change_set(&change_set, None);
/// let _ = schema_diff.to_value();
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct SchemaDiff {
    /// Kind of change set.
    pub kind: ChangeSetKind,
    /// Metadata for auditing and aggregation.
    pub metadata: SchemaDiffMetadata,
    /// Individual changes in the diff.
    pub changes: Vec<ConfigChange>,
}

impl SchemaDiff {
    /// Converts a `ChangeSet` and effect labels into the diff defined by the Config specification.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::SchemaDiff;
    /// let base = PersistentMap::new().insert("alpha", 1);
    /// let delta = base.insert("alpha", 2);
    /// let change_set = base.diff_change_set(&delta).expect("diff");
    /// let schema_diff = SchemaDiff::from_change_set(&change_set, None);
    /// assert_eq!(schema_diff.metadata.total, change_set.total());
    /// ```
    ///
    /// # Notes
    ///
    /// - Effect labels, when supplied, propagate `mem_bytes` to the diff metadata and each change.
    /// - `type_tag` is derived from the JSON type of the changed value.
    pub fn from_change_set(change_set: &ChangeSet, effects: Option<EffectLabels>) -> Self {
        let value = change_set.to_value();
        let kind = change_set.kind();
        let mem_bytes = effects.map(|labels| labels.mem_bytes).unwrap_or(0);
        let metadata = SchemaDiffMetadata::from_value(&value, mem_bytes);
        let changes = value
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        ConfigChange::from_value(item, mem_bytes)
                            .expect("ChangeSet should produce valid ConfigChange")
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            kind,
            metadata,
            changes,
        }
    }

    /// Reconstructs a `ChangeSet` from the JSON representation.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::SchemaDiff;
    /// let base = PersistentMap::new().insert("alpha", 1);
    /// let delta = base.insert("alpha", 2);
    /// let change_set = base.diff_change_set(&delta).expect("diff");
    /// let schema_diff = SchemaDiff::from_change_set(&change_set, None);
    /// let round_trip = schema_diff.to_change_set().expect("round trip");
    /// assert_eq!(change_set.to_value(), round_trip.to_value());
    /// ```
    ///
    /// # Errors
    ///
    /// - The JSON representation of `SchemaDiff` fails to satisfy the `ChangeSet` format.
    ///
    /// # Notes
    ///
    /// - The returned `ChangeSet` preserves the contents of `SchemaDiff`.
    pub fn to_change_set(&self) -> Result<ChangeSet, AuditBridgeError> {
        ChangeSet::from_value(self.to_value())
    }

    /// Creates the JSON representation used by Config and Data.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::collections::persistent::btree::PersistentMap;
    /// # use reml_runtime::config::SchemaDiff;
    /// let base = PersistentMap::new().insert("alpha", 1);
    /// let delta = base.insert("alpha", 2);
    /// let change_set = base.diff_change_set(&delta).expect("diff");
    /// let schema_diff = SchemaDiff::from_change_set(&change_set, None);
    /// let value = schema_diff.to_value();
    /// assert!(value.is_object());
    /// ```
    ///
    /// # Notes
    ///
    /// - The result can be written to the audit log or a Config- and Data-compatible schema.
    pub fn to_value(&self) -> Value {
        let (added, removed, updated) = self.counts();
        json!({
            "origin": self.metadata.origin,
            "policy": self.metadata.policy,
            "category": self.metadata.category,
            "stage": self.metadata.stage,
            "kind": self.kind.label(),
            "summary": {
                "added": added,
                "removed": removed,
                "updated": updated,
                "total": self.metadata.total,
            },
            "metadata": {
                "stage": self.metadata.stage,
                "category": self.metadata.category,
                "kind": self.kind.label(),
                "origin": self.metadata.origin,
            },
            "items": self
                .changes
                .iter()
                .map(|change| change.to_value())
                .collect::<Vec<_>>(),
            "total": self.metadata.total,
        })
    }

    /// Summarizes the number of changes.
    fn counts(&self) -> (usize, usize, usize) {
        let mut added = 0;
        let mut removed = 0;
        let mut updated = 0;
        for change in &self.changes {
            match change.kind {
                ChangeKind::Added => added += 1,
                ChangeKind::Removed => removed += 1,
                ChangeKind::Updated => updated += 1,
            }
        }
        (added, removed, updated)
    }
}

/// Metadata for the changes in a `ChangeSet`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::config::SchemaDiffMetadata;
/// let metadata = SchemaDiffMetadata {
///     origin: "collections".to_string(),
///     policy: "collections.audit.v1".to_string(),
///     category: "collections.diff".to_string(),
///     stage: "stable".to_string(),
///     total: 1,
///     mem_bytes: 0,
/// };
/// let _ = metadata.stage;
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct SchemaDiffMetadata {
    /// Origin identifier.
    pub origin: String,
    /// Audit policy identifier.
    pub policy: String,
    /// Diff category identifier.
    pub category: String,
    /// Diff stage identifier.
    pub stage: String,
    /// Total number of changes.
    pub total: usize,
    /// Estimated memory usage.
    pub mem_bytes: usize,
}

impl SchemaDiffMetadata {
    /// Reads metadata from a JSON value and supplies defaults.
    fn from_value(value: &Value, mem_bytes: usize) -> Self {
        let origin = value
            .get("origin")
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_ORIGIN)
            .to_string();
        let policy = value
            .get("policy")
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_POLICY)
            .to_string();
        let category = value
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_CATEGORY)
            .to_string();
        let stage = value
            .get("stage")
            .and_then(Value::as_str)
            .or_else(|| {
                value
                    .get("metadata")
                    .and_then(Value::as_object)
                    .and_then(|map| map.get("stage"))
                    .and_then(Value::as_str)
            })
            .unwrap_or(DEFAULT_STAGE)
            .to_string();
        let total = value.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
        Self {
            origin,
            policy,
            category,
            stage,
            total,
            mem_bytes,
        }
    }
}

/// One diff entry defined by the Config and Data specifications.
///
/// # Examples
///
/// ```
/// # use serde_json::json;
/// # use reml_runtime::config::{ChangeKind, ConfigChange};
/// let change = ConfigChange {
///     kind: ChangeKind::Updated,
///     key: json!("alpha"),
///     previous: Some(json!(1)),
///     current: Some(json!(2)),
///     type_tag: Some("number".to_string()),
///     mem_bytes: 0,
/// };
/// assert!(change.current.is_some());
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct ConfigChange {
    /// Kind of change.
    pub kind: ChangeKind,
    /// Key affected by the change.
    pub key: Value,
    /// Value before the change.
    pub previous: Option<Value>,
    /// Value after the change.
    pub current: Option<Value>,
    /// Tag identifying the value's type.
    pub type_tag: Option<String>,
    /// Estimated memory usage.
    pub mem_bytes: usize,
}

impl ConfigChange {
    /// Builds a diff entry from a JSON value.
    fn from_value(value: &Value, mem_bytes: usize) -> Result<Self, AuditBridgeError> {
        let kind = value
            .get("kind")
            .and_then(Value::as_str)
            .and_then(ChangeKind::from_label)
            .ok_or_else(|| AuditBridgeError::new("change missing kind"))?;
        let key = value
            .get("key")
            .cloned()
            .ok_or_else(|| AuditBridgeError::new("change missing key"))?;
        let previous = value.get("previous").cloned();
        let current = value.get("current").cloned();
        let sample = current
            .as_ref()
            .or(previous.as_ref())
            .unwrap_or(&Value::Null);
        let type_tag = Some(value_type_tag(sample).to_string());
        Ok(Self {
            kind,
            key,
            previous,
            current,
            type_tag,
            mem_bytes,
        })
    }

    /// Converts the diff entry to a JSON value.
    fn to_value(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("kind".into(), Value::String(self.kind.label().into()));
        map.insert("key".into(), self.key.clone());
        match self.kind {
            ChangeKind::Added => {
                if let Some(current) = &self.current {
                    map.insert("current".into(), current.clone());
                }
            }
            ChangeKind::Removed => {
                if let Some(previous) = &self.previous {
                    map.insert("previous".into(), previous.clone());
                }
            }
            ChangeKind::Updated => {
                if let Some(previous) = &self.previous {
                    map.insert("previous".into(), previous.clone());
                }
                if let Some(current) = &self.current {
                    map.insert("current".into(), current.clone());
                }
            }
        }
        map.insert(
            "mem_bytes".into(),
            Value::Number(Number::from(self.mem_bytes as u64)),
        );
        if let Some(tag) = &self.type_tag {
            map.insert("type_tag".into(), Value::String(tag.clone()));
        }
        Value::Object(map)
    }
}

/// Kind of `ConfigChange`.
///
/// # Examples
///
/// ```
/// # use reml_runtime::config::ChangeKind;
/// let kind = ChangeKind::Added;
/// assert!(matches!(kind, ChangeKind::Added));
/// ```
#[derive(Debug, Clone, Copy, Serialize)]
pub enum ChangeKind {
    /// A new entry was added.
    Added,
    /// An entry was removed.
    Removed,
    /// An entry was updated.
    Updated,
}

impl ChangeKind {
    /// Returns the identifier for the change kind.
    fn label(self) -> &'static str {
        match self {
            Self::Added => "collections.diff.added",
            Self::Removed => "collections.diff.removed",
            Self::Updated => "collections.diff.updated",
        }
    }

    /// Resolves a change kind from its identifier.
    fn from_label(label: &str) -> Option<Self> {
        match label {
            "collections.diff.added" => Some(Self::Added),
            "collections.diff.removed" => Some(Self::Removed),
            "collections.diff.updated" => Some(Self::Updated),
            _ => None,
        }
    }
}

/// Returns the type tag for a JSON value.
fn value_type_tag(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "list",
        Value::Object(_) => "map",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::persistent::btree::PersistentMap;

    #[test]
    fn schema_diff_roundtrips_change_set() {
        let base = PersistentMap::new().insert("alpha", 1).insert("beta", 2);
        let delta = base.insert("beta", 3).insert("gamma", 4);
        let change_set = base
            .diff_change_set(&delta)
            .expect("diff change set should be available");
        let schema_diff = SchemaDiff::from_change_set(&change_set, None);
        let round_trip = schema_diff.to_change_set().expect("rebuild change set");
        assert_eq!(change_set.to_value(), round_trip.to_value());
    }

    #[test]
    fn mem_bytes_propagate_into_schema_diff() {
        let base = PersistentMap::new().insert("alpha", 1);
        let delta = base.insert("alpha", 2);
        let change_set = base.diff_change_set(&delta).unwrap();
        let labels = EffectLabels {
            mem: false,
            mutating: false,
            debug: false,
            async_pending: false,
            audit: false,
            cell: false,
            rc: false,
            unicode: false,
            io: false,
            io_blocking: false,
            io_async: false,
            security: false,
            transfer: false,
            fs_sync: false,
            mem_bytes: 123,
            predicate_calls: 0,
            rc_ops: 0,
            time: false,
            time_calls: 0,
            io_blocking_calls: 0,
            io_async_calls: 0,
            fs_sync_calls: 0,
            security_events: 0,
        };
        let schema_diff = SchemaDiff::from_change_set(&change_set, Some(labels));
        assert_eq!(schema_diff.metadata.mem_bytes, 123);
        assert!(schema_diff
            .changes
            .iter()
            .all(|change| change.mem_bytes == 123));
        assert!(schema_diff
            .changes
            .iter()
            .all(|change| change.type_tag.is_some()));
    }
}
