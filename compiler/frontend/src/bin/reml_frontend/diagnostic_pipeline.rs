//! Adds manifest and runtime diagnostics, filters display output, and audits it. The root caller controls decision order.
use super::frontend_phases::CompilationSource;
use super::runtime_execution::execute_runtime_phase;
use super::runtime_settings::{apply_runtime_io_extension, apply_runtime_time_extension};
use reml_frontend::{
    diagnostic::filter::{AuditPolicy, DiagnosticFilter},
    dsl_exports::validate_manifest_exports,
    parser::RunConfig,
};
use reml_runtime::test as runtime_test;
use reml_runtime_core::config::{validate_manifest_sources, ValidatedManifest};
use serde_json::Value;
use std::path::Path;

/// Statistics from applying the diagnostic filter and audit policy.
#[derive(Default)]
pub(super) struct FilterStats {
    pub(super) suppressed_by_filter: usize,
    pub(super) audit_dropped: usize,
    pub(super) audit_anonymized: usize,
}

pub(super) fn append_manifest_diagnostics(
    manifest: &ValidatedManifest,
    source: &CompilationSource<'_>,
    manifest_diagnostics: &mut Vec<Value>,
) {
    if let Err(diag) = validate_manifest_sources(manifest) {
        let mut diagnostic = diag.into_json();
        diagnostic["stage"] = "manifest_dsl".into();
        manifest_diagnostics.push(diagnostic);
        return;
    }
    if let Some(module) = source.module {
        manifest_diagnostics.extend(validate_manifest_exports(
            manifest,
            source.physical_input,
            module,
        ));
    }
    for (path, (_, module)) in source.source_modules.iter().zip(source.additional) {
        manifest_diagnostics.extend(validate_manifest_exports(manifest, path, module));
    }
}

pub(super) fn append_runtime_diagnostics(
    run_config: &RunConfig,
    input_path: &Path,
    diagnostics_entries: &mut Vec<Value>,
) {
    apply_runtime_io_extension(run_config);
    apply_runtime_time_extension(run_config);
    let mut runtime_diags = execute_runtime_phase(input_path);
    diagnostics_entries.append(&mut runtime_diags);
}

pub(super) fn take_test_diagnostics() -> Vec<Value> {
    runtime_test::take_test_diagnostics()
        .into_iter()
        .map(|diag| diag.into_json())
        .collect::<Vec<_>>()
}

pub(super) fn filter_diagnostics(
    diagnostics_entries: Vec<Value>,
    filter: &DiagnosticFilter,
    filter_stats: &mut FilterStats,
) -> Vec<Value> {
    let mut retained = Vec::with_capacity(diagnostics_entries.len());
    for entry in diagnostics_entries.into_iter() {
        if filter.allows_value(&entry) {
            retained.push(entry);
        } else {
            filter_stats.suppressed_by_filter += 1;
        }
    }
    retained
}

pub(super) fn apply_audit_policy(
    diagnostics_entries: &mut [Value],
    policy: &AuditPolicy,
    filter_stats: &mut FilterStats,
) {
    for entry in diagnostics_entries.iter_mut() {
        let enforcement = policy.apply(entry);
        if enforcement.dropped {
            filter_stats.audit_dropped += 1;
        }
        if enforcement.anonymized {
            filter_stats.audit_anonymized += 1;
        }
    }
}
