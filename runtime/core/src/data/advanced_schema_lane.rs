//! Advanced schema re-exports for the `std.encode.schema.*` facade.
//!
//! Groups schema builders, diffs, and validation types.
//! The `data` facade exposes them separately from the Phase A types.

pub use super::schema::{
    Field, FieldAttribute, FieldBuilder, Schema, SchemaBuilder, SchemaDataType, SchemaDiff,
    SchemaVersion, ValidationRule, ValidationRuleBuilder, ValidationRuleKind,
    ValidationRuleSeverity,
};
