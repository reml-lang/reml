//! Experimental implementation of `MigrationPlan` and `MigrationStep`.
//!
//! Data types for planning schema changes and assessing risk as the migration API
//! from section 5 of `docs/spec/3-7-core-config-data.md` is introduced in Rust.
//! Currently exposed only with the `experimental_migration` feature.

use crate::data::{
    schema::{Field, FieldAttribute, Schema, SchemaDataType},
    ChangeOperation, ChangeSet,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Tag for `effect {migration}`.
pub const MIGRATION_EFFECT_TAG: &str = "migration";

/// Migration summary output format.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SummaryOutputFormat {
    Json,
    Markdown,
    Human,
}

/// Error returned by the migration facade.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationError {
    /// Diagnostic code.
    pub code: String,
    /// Human-readable description.
    pub message: String,
}

impl MigrationError {
    /// Creates an error from a code and description.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Estimated cost of a migration plan.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationCost {
    /// Estimated number of steps.
    pub step_count: usize,
    /// Estimated risk level.
    pub risk_level: MigrationRiskLevel,
    /// Whether downtime is required.
    pub requires_downtime: bool,
}

/// Minimal handle shared by backup and rollback.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupHandle {
    /// Backup path.
    pub path: PathBuf,
}

/// Minimal error returned by the verification facade.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidationError {
    /// Diagnostic code.
    pub code: String,
    /// Human-readable description.
    pub message: String,
}

impl ValidationError {
    /// Creates a validation error from a code and description.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

fn field_change_breaking(change: &crate::data::schema::FieldChange) -> bool {
    if change.attributes.contains(&FieldAttribute::DataType) {
        return true;
    }
    change.attributes.contains(&FieldAttribute::Required)
        && change.current.required
        && !change.previous.required
        && change.current.default_value.is_none()
}

/// Minimal facade that builds a migration plan from two schemas.
pub fn validate_migration(old: &Schema, new: &Schema) -> Result<MigrationPlan, MigrationError> {
    if old.name.trim().is_empty() || new.name.trim().is_empty() {
        return Err(MigrationError::new(
            "migration.schema.empty_name",
            "schema name must not be empty",
        ));
    }
    if old.name != new.name {
        return Err(MigrationError::new(
            "migration.schema.name_mismatch",
            format!("schema name mismatch: {} != {}", old.name, new.name),
        ));
    }

    let diff = Schema::diff(old, new);
    let mut plan = MigrationPlan::new();

    for field in diff.added {
        let breaking = field.required && field.default_value.is_none();
        plan.push_step(MigrationStep::AddField {
            name: field.name.clone(),
            default_value: field.default_value.clone(),
            field,
            breaking,
        });
    }

    for field in diff.removed {
        plan.push_step(MigrationStep::RemoveField {
            name: field.name,
            backup_location: None,
            breaking: true,
        });
    }

    for change in diff.changed {
        let breaking = field_change_breaking(&change);
        if change.attributes.contains(&FieldAttribute::DataType) {
            plan.push_step(MigrationStep::ChangeType {
                name: change.name,
                old_type: change.previous.data_type,
                new_type: change.current.data_type,
                converter: None,
                breaking,
            });
            continue;
        }
        plan.push_step(MigrationStep::ReorganizeData {
            strategy: ReorganizationStrategy {
                name: format!("update_field:{}", change.name),
                description: Some("field metadata changed".into()),
                affected_entities: vec![change.name],
            },
            breaking,
        });
    }

    if plan.has_breaking_changes() {
        plan.requires_downtime = true;
    }

    Ok(plan)
}

/// Minimal facade that estimates the cost of a migration plan.
pub fn estimate_migration_cost(plan: &MigrationPlan) -> MigrationCost {
    MigrationCost {
        step_count: plan.steps.len(),
        risk_level: plan.data_loss_risk,
        requires_downtime: plan.requires_downtime,
    }
}

/// Minimal facade that verifies data before and after migration.
pub fn verify_migration(
    old_data: &str,
    new_data: &str,
    schema: &Schema,
) -> Result<(), ValidationError> {
    if schema.name.trim().is_empty() {
        return Err(ValidationError::new(
            "migration.verify.empty_schema",
            "schema name must not be empty",
        ));
    }

    if old_data == new_data {
        return Ok(());
    }

    Err(ValidationError::new(
        "migration.verify.data_mismatch",
        format!("verification mismatch for schema {}", schema.name),
    ))
}

/// Minimal facade that backs up data before migration.
pub fn backup_before_migration(
    schema: &Schema,
    data: &str,
    backup_path: &Path,
) -> Result<BackupHandle, MigrationError> {
    if schema.name.trim().is_empty() {
        return Err(MigrationError::new(
            "migration.backup.empty_schema",
            "schema name must not be empty",
        ));
    }

    if backup_path.as_os_str().is_empty() {
        return Err(MigrationError::new(
            "migration.backup.empty_path",
            "backup path must not be empty",
        ));
    }

    let _ = data;
    Ok(BackupHandle {
        path: backup_path.to_path_buf(),
    })
}

/// Restores the minimal rollback payload from a backup handle.
pub fn rollback_migration(backup: &BackupHandle, payload: &str) -> Result<String, MigrationError> {
    if backup.path.as_os_str().is_empty() {
        return Err(MigrationError::new(
            "migration.rollback.empty_path",
            "backup path must not be empty",
        ));
    }

    Ok(payload.to_string())
}

/// Formats the planned diff for review or reporting.
pub fn render_summary(diff: &ChangeSet, format: SummaryOutputFormat) -> String {
    match format {
        SummaryOutputFormat::Json => serde_json::json!({
            "summary": {
                "added": diff.summary.added,
                "removed": diff.summary.removed,
                "updated": diff.summary.updated,
                "total": diff.summary.total(),
            },
            "entries": diff.entries.iter().map(|entry| {
                serde_json::json!({
                    "op": match entry.op {
                        ChangeOperation::Added => "added",
                        ChangeOperation::Removed => "removed",
                        ChangeOperation::Updated => "updated",
                    },
                    "path": entry.path.join("."),
                })
            }).collect::<Vec<_>>(),
        })
        .to_string(),
        SummaryOutputFormat::Markdown => {
            let mut lines = vec![format!(
                "# Migration Summary\n\n- added: {}\n- removed: {}\n- updated: {}\n- total: {}",
                diff.summary.added,
                diff.summary.removed,
                diff.summary.updated,
                diff.summary.total()
            )];
            if !diff.entries.is_empty() {
                lines.push("\n| op | path |".into());
                lines.push("| --- | --- |".into());
                for entry in &diff.entries {
                    let op = match entry.op {
                        ChangeOperation::Added => "added",
                        ChangeOperation::Removed => "removed",
                        ChangeOperation::Updated => "updated",
                    };
                    lines.push(format!("| {op} | {} |", entry.path.join(".")));
                }
            }
            lines.join("\n")
        }
        SummaryOutputFormat::Human => {
            let mut lines = vec![format!(
                "migration summary: total={} added={} removed={} updated={}",
                diff.summary.total(),
                diff.summary.added,
                diff.summary.removed,
                diff.summary.updated
            )];
            for entry in &diff.entries {
                let op = match entry.op {
                    ChangeOperation::Added => "added",
                    ChangeOperation::Removed => "removed",
                    ChangeOperation::Updated => "updated",
                };
                lines.push(format!("{op}: {}", entry.path.join(".")));
            }
            lines.join("\n")
        }
    }
}

/// Complete plan for a schema change.
///
/// Implements the specified `MigrationPlan` and tracks migration steps
/// with their expected downtime and data loss risk.
///
/// # Examples
///
/// ```
/// # use reml_runtime::config::migration::{MigrationDuration, MigrationPlan, MigrationRiskLevel, MigrationStep};
/// # use reml_runtime::data::{Field, SchemaDataType};
/// let mut plan = MigrationPlan::new();
/// plan.requires_downtime = true;
/// plan.data_loss_risk = MigrationRiskLevel::Medium;
/// plan.estimated_duration = Some(MigrationDuration::from_seconds(600));
/// plan.push_step(MigrationStep::AddField {
///     name: "new_column".into(),
///     field: Field::builder("new_column", SchemaDataType::String)
///         .required(true)
///         .finish(),
///     default_value: None,
///     breaking: false,
/// });
/// ```
///
/// # Notes
///
/// - The `MigrationPlan` owns the steps and metadata.
/// - The plan holds no borrowed references and imposes no borrowed lifetime constraints.
/// - Thread safety follows the `Send` and `Sync` implementations of the contained types.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MigrationPlan {
    /// List of migration steps.
    #[serde(default)]
    pub steps: Vec<MigrationStep>,
    /// Estimated total duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_duration: Option<MigrationDuration>,
    /// Whether the migration requires downtime.
    #[serde(default)]
    pub requires_downtime: bool,
    /// Risk of data loss.
    #[serde(default)]
    pub data_loss_risk: MigrationRiskLevel,
    /// Additional notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl MigrationPlan {
    /// Creates an empty plan.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::MigrationPlan;
    /// let plan = MigrationPlan::new();
    /// assert!(plan.is_empty());
    /// ```
    pub fn new() -> Self {
        Self {
            steps: Vec::new(),
            estimated_duration: None,
            requires_downtime: false,
            data_loss_risk: MigrationRiskLevel::None,
            notes: None,
        }
    }

    /// Adds a step to the plan.
    ///
    /// Updates `data_loss_risk` when a destructive step is added.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::{MigrationPlan, MigrationStep};
    /// # use reml_runtime::data::{Field, SchemaDataType};
    /// let mut plan = MigrationPlan::new();
    /// plan.push_step(MigrationStep::AddField {
    ///     name: "column".into(),
    ///     field: Field::builder("column", SchemaDataType::String)
    ///         .required(true)
    ///         .finish(),
    ///     default_value: None,
    ///     breaking: false,
    /// });
    /// assert_eq!(plan.steps.len(), 1);
    /// ```
    pub fn push_step(&mut self, step: MigrationStep) {
        if step.breaking() {
            self.data_loss_risk = self.data_loss_risk.max(MigrationRiskLevel::High);
        }
        self.steps.push(step);
    }

    /// Returns a version of the plan with the step added.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::{MigrationPlan, MigrationStep};
    /// # use reml_runtime::data::{Field, SchemaDataType};
    /// let plan = MigrationPlan::new().with_step(MigrationStep::AddField {
    ///     name: "column".into(),
    ///     field: Field::builder("column", SchemaDataType::String)
    ///         .required(true)
    ///         .finish(),
    ///     default_value: None,
    ///     breaking: false,
    /// });
    /// assert_eq!(plan.steps.len(), 1);
    /// ```
    pub fn with_step(mut self, step: MigrationStep) -> Self {
        self.push_step(step);
        self
    }

    /// Returns whether the diff is destructive.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::{MigrationPlan, MigrationStep};
    /// # use reml_runtime::data::{Field, SchemaDataType};
    /// let plan = MigrationPlan::new().with_step(MigrationStep::AddField {
    ///     name: "column".into(),
    ///     field: Field::builder("column", SchemaDataType::String)
    ///         .required(true)
    ///         .finish(),
    ///     default_value: None,
    ///     breaking: true,
    /// });
    /// assert!(plan.has_breaking_changes());
    /// ```
    pub fn has_breaking_changes(&self) -> bool {
        self.steps.iter().any(MigrationStep::breaking)
    }

    /// Returns whether the plan is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::MigrationPlan;
    /// let plan = MigrationPlan::new();
    /// assert!(plan.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

impl Default for MigrationPlan {
    fn default() -> Self {
        Self::new()
    }
}

/// Estimated duration in seconds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationDuration {
    /// Duration in seconds.
    pub seconds: u64,
}

impl MigrationDuration {
    /// Creates a `MigrationDuration` from a number of seconds.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::MigrationDuration;
    /// let duration = MigrationDuration::from_seconds(120);
    /// assert_eq!(duration.seconds, 120);
    /// ```
    pub fn from_seconds(seconds: u64) -> Self {
        Self { seconds }
    }

    /// Converts to the standard library's `Duration`.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::MigrationDuration;
    /// let duration = MigrationDuration::from_seconds(1);
    /// assert_eq!(duration.as_std().as_secs(), 1);
    /// ```
    pub fn as_std(&self) -> Duration {
        Duration::from_secs(self.seconds)
    }
}

impl From<Duration> for MigrationDuration {
    fn from(value: Duration) -> Self {
        Self {
            seconds: value.as_secs(),
        }
    }
}

impl From<MigrationDuration> for Duration {
    fn from(value: MigrationDuration) -> Self {
        Duration::from_secs(value.seconds)
    }
}

/// One step in a `MigrationPlan`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MigrationStep {
    /// Adds a field.
    AddField {
        /// Name of the field to add.
        name: String,
        /// Definition of the field to add.
        field: Field,
        /// Default value applied to existing data.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default_value: Option<Value>,
        /// Whether the change is breaking.
        #[serde(default)]
        breaking: bool,
    },
    /// Removes an existing field.
    RemoveField {
        /// Name of the field to remove.
        name: String,
        /// Path to store the backed-up field data.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backup_location: Option<PathBuf>,
        /// Whether the change is breaking.
        #[serde(default)]
        breaking: bool,
    },
    /// Renames a field.
    RenameField {
        /// Previous field name.
        old_name: String,
        /// New field name.
        new_name: String,
        /// Whether the change is breaking.
        #[serde(default)]
        breaking: bool,
    },
    /// Changes a field's type.
    ChangeType {
        /// Name of the affected field.
        name: String,
        /// Previous type.
        old_type: SchemaDataType,
        /// New type.
        new_type: SchemaDataType,
        /// Procedure for converting the field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        converter: Option<TypeConversionPlan>,
        /// Whether the change is breaking.
        #[serde(default)]
        breaking: bool,
    },
    /// Reorganizes data layout.
    ReorganizeData {
        /// Metadata for the reorganization strategy.
        strategy: ReorganizationStrategy,
        /// Whether the change is breaking.
        #[serde(default)]
        breaking: bool,
    },
}

impl MigrationStep {
    /// Returns whether the step is destructive.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::MigrationStep;
    /// # use reml_runtime::data::{Field, SchemaDataType};
    /// let step = MigrationStep::AddField {
    ///     name: "column".into(),
    ///     field: Field::builder("column", SchemaDataType::String)
    ///         .required(true)
    ///         .finish(),
    ///     default_value: None,
    ///     breaking: false,
    /// };
    /// assert!(!step.breaking());
    /// ```
    pub fn breaking(&self) -> bool {
        match self {
            MigrationStep::AddField { breaking, .. }
            | MigrationStep::RemoveField { breaking, .. }
            | MigrationStep::RenameField { breaking, .. }
            | MigrationStep::ChangeType { breaking, .. }
            | MigrationStep::ReorganizeData { breaking, .. } => *breaking,
        }
    }
}

/// Details of a type conversion.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TypeConversionPlan {
    /// Name identifying the conversion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converter_name: Option<String>,
    /// Summary of the conversion procedure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether the conversion loses information.
    #[serde(default)]
    pub lossy: bool,
}

impl TypeConversionPlan {
    /// Creates a named plan for a lossy conversion.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::TypeConversionPlan;
    /// let plan = TypeConversionPlan::lossy("string_to_int");
    /// assert!(plan.lossy);
    /// ```
    pub fn lossy(converter_name: impl Into<String>) -> Self {
        Self {
            converter_name: Some(converter_name.into()),
            description: None,
            lossy: true,
        }
    }
}

/// Metadata for a data reorganization strategy.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReorganizationStrategy {
    /// Strategy name.
    pub name: String,
    /// Strategy description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Entities affected by the reorganization.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_entities: Vec<String>,
}

impl ReorganizationStrategy {
    /// Creates a named reorganization strategy.
    ///
    /// # Examples
    ///
    /// ```
    /// # use reml_runtime::config::migration::ReorganizationStrategy;
    /// let strategy = ReorganizationStrategy::new("partition_by_date");
    /// assert_eq!(strategy.name, "partition_by_date");
    /// ```
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
            affected_entities: Vec::new(),
        }
    }
}

/// Risk level defined by the specification.
///
/// Variants are ordered `None < Low < Medium < High < Critical`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum MigrationRiskLevel {
    /// No risk.
    #[default]
    None,
    /// Low risk.
    Low,
    /// Medium risk.
    Medium,
    /// High risk.
    High,
    /// Critical risk.
    Critical,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Schema, SchemaDataType};
    use serde_json::json;

    /// Builds a field definition for an example.
    fn sample_field() -> Field {
        Field::builder("new_column", SchemaDataType::String)
            .required(true)
            .description("新しい文字列列")
            .finish()
    }

    #[test]
    fn plan_serialization_roundtrip() {
        let mut plan = MigrationPlan::new();
        plan.estimated_duration = Some(MigrationDuration::from_seconds(3600));
        plan.requires_downtime = true;
        plan.data_loss_risk = MigrationRiskLevel::Medium;
        plan.push_step(MigrationStep::AddField {
            name: "new_column".into(),
            field: sample_field(),
            default_value: Some(json!("fallback")),
            breaking: false,
        });
        plan.push_step(MigrationStep::ChangeType {
            name: "score".into(),
            old_type: SchemaDataType::Integer,
            new_type: SchemaDataType::Number,
            converter: Some(TypeConversionPlan {
                converter_name: Some("score_to_float".into()),
                description: Some("整数→浮動小数へ安全に変換".into()),
                lossy: false,
            }),
            breaking: true,
        });

        let serialized = serde_json::to_string_pretty(&plan).expect("serialize plan");
        let roundtrip: MigrationPlan = serde_json::from_str(&serialized).expect("deserialize plan");
        assert!(roundtrip.has_breaking_changes());
        assert_eq!(roundtrip.steps.len(), 2);
        assert!(roundtrip.requires_downtime);
        assert_eq!(roundtrip.estimated_duration.unwrap().seconds, 3600);
        match &roundtrip.steps[1] {
            MigrationStep::ChangeType { converter, .. } => {
                assert_eq!(
                    converter.as_ref().and_then(|c| c.converter_name.as_deref()),
                    Some("score_to_float")
                );
            }
            other => panic!("expected change_type step, got {other:?}"),
        }
    }

    #[test]
    fn validate_migration_builds_add_field_step() {
        let old = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .finish();
        let new = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .field(
                Field::builder("port", SchemaDataType::Integer)
                    .required(false)
                    .finish(),
            )
            .finish();

        let plan = validate_migration(&old, &new).expect("plan should be built");
        assert_eq!(plan.steps.len(), 1);
        assert!(!plan.requires_downtime);
        match &plan.steps[0] {
            MigrationStep::AddField { name, breaking, .. } => {
                assert_eq!(name, "port");
                assert!(!breaking);
            }
            other => panic!("expected add_field step, got {other:?}"),
        }
    }

    #[test]
    fn validate_migration_marks_remove_field_as_breaking() {
        let old = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .field(Field::builder("port", SchemaDataType::Integer).finish())
            .finish();
        let new = Schema::builder("Config")
            .field(Field::builder("host", SchemaDataType::String).finish())
            .finish();

        let plan = validate_migration(&old, &new).expect("plan should be built");
        assert!(plan.requires_downtime);
        assert_eq!(plan.data_loss_risk, MigrationRiskLevel::High);
        match &plan.steps[0] {
            MigrationStep::RemoveField { name, breaking, .. } => {
                assert_eq!(name, "port");
                assert!(*breaking);
            }
            other => panic!("expected remove_field step, got {other:?}"),
        }
    }

    #[test]
    fn validate_migration_rejects_name_mismatch() {
        let old = Schema::builder("Config").finish();
        let new = Schema::builder("AuditEnvelope").finish();

        let err = validate_migration(&old, &new).expect_err("name mismatch should fail");
        assert_eq!(err.code, "migration.schema.name_mismatch");
    }

    #[test]
    fn estimate_migration_cost_reflects_plan_summary() {
        let mut plan = MigrationPlan::new();
        plan.requires_downtime = true;
        plan.data_loss_risk = MigrationRiskLevel::Medium;
        plan.push_step(MigrationStep::ReorganizeData {
            strategy: ReorganizationStrategy::new("rewrite_partition"),
            breaking: false,
        });

        let cost = estimate_migration_cost(&plan);
        assert_eq!(cost.step_count, 1);
        assert_eq!(cost.risk_level, MigrationRiskLevel::Medium);
        assert!(cost.requires_downtime);
    }
}
