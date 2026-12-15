//! Base data re-exports for the `std.encode.schema.*` facade.
//!
//! Groups schema inference, quality validation, and conversion of statistics to metrics.
//! The `data` facade uses this group for its base data exports.

pub use super::quality_stats::{
    as_metric, auto_fix_quality_issues, infer_schema, merge_stats, update_stats, ColumnMetricPoint,
    ColumnStats, DataError, DataQualityRule, HistogramBucket, QualityError, QualityFinding,
    QualityReport, QualitySeverity, QualityViolation,
};
