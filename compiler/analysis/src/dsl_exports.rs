//! Shared DSL export discovery and manifest validation for the frontend CLI and LSP.

mod manifest_descriptors;
mod manifest_diagnostics;
mod manifest_exports;
mod source_dsl_exports;

pub use manifest_exports::{selected_export_names, validate_manifest_exports};
pub use source_dsl_exports::{
    collect_dsl_export_descriptors, collect_dsl_export_targets, DslExportTarget,
};

const CONFIG_DSL_EXPORT_MISSING_CODE: &str = "config.dsl.export_missing";
const CONFIG_DSL_EXPORT_ATTR_MISSING_CODE: &str = "config.dsl.export_missing_attribute";
const CONFIG_DSL_EXPORT_NOT_PUBLIC_CODE: &str = "config.dsl.export_not_public";
const CONFIG_DSL_EXPORT_CATEGORY_MISMATCH_CODE: &str = "config.dsl.export.category_mismatch";
const CONFIG_DSL_EXPORT_VERSION_MISMATCH_CODE: &str = "manifest.dsl.version_mismatch";
const CONFIG_DSL_EXPORT_EFFECT_MISMATCH_CODE: &str = "manifest.dsl.effect_mismatch";
const CONFIG_DSL_EXPORT_CAPABILITY_MISMATCH_CODE: &str = "manifest.dsl.capability_mismatch";
const CONFIG_DSL_EXPORT_STAGE_MISMATCH_CODE: &str = "manifest.dsl.stage_mismatch";

#[cfg(test)]
#[path = "dsl_exports/manifest_descriptor_tests.rs"]
mod manifest_descriptor_tests;
