//! Facade for `std.encode.schema.*` and `std.db.migration.*`.
//!
//! In L-3 this module is a thin facade over `base_lane`,
//! `advanced_schema_lane`, `schema`, `quality_stats`, and
//! `change_set`. Each module owns its implementation.
//! The pure implementation of `std.encode.json` lives in `json`, with ABI and
//! feature boundaries separate from schema and migration.

mod advanced_schema_lane;
mod base_lane;

/// Change-set types for `std.db.migration.*`.
pub mod change_set;
/// Pure runtime implementation of JSON constructors and serialization.
pub mod json;
pub mod json_read;
pub mod json_write;
/// Phase A implementation of schema inference, quality validation, and statistics.
pub mod quality_stats;
/// Schema definitions and validation rules.
pub mod schema;
pub mod schema_mapping;

/// Re-exports schema builder, diff, and validation types.
pub use advanced_schema_lane::{
    Field, FieldAttribute, FieldBuilder, Schema, SchemaBuilder, SchemaDataType, SchemaDiff,
    SchemaVersion, ValidationRule, ValidationRuleBuilder, ValidationRuleKind,
    ValidationRuleSeverity,
};
/// Re-exports schema inference, quality validation, statistics, and metrics conversion.
pub use base_lane::{
    as_metric, auto_fix_quality_issues, infer_schema, merge_stats, update_stats, ColumnMetricPoint,
    ColumnStats, DataError, DataQualityRule, HistogramBucket, QualityError, QualityFinding,
    QualityReport, QualitySeverity, QualityViolation,
};
/// Re-exports migration change-set types.
pub use change_set::{ChangeEntry, ChangeOperation, ChangeSet, ChangeSeverity, ChangeSummary};
