//! Dispatches manifest DSL export validation and checks visibility, attributes, categories, and missing exports.
use super::manifest_descriptors::{
    append_dsl_descriptor_drift_diagnostics, manifest_dsl_export_descriptor,
};
use super::manifest_diagnostics::manifest_diagnostic;
use super::source_dsl_exports::{collect_dsl_export_targets, DslExportTarget};
use super::{
    CONFIG_DSL_EXPORT_ATTR_MISSING_CODE, CONFIG_DSL_EXPORT_CATEGORY_MISMATCH_CODE,
    CONFIG_DSL_EXPORT_MISSING_CODE, CONFIG_DSL_EXPORT_NOT_PUBLIC_CODE,
};
use crate::parser::ast::Module;
use reml_runtime_core::config::{DslEntry, DslExportRef, ValidatedManifest};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// Checks manifest conditions for the public entries selected from the source file.
pub fn validate_manifest_exports(
    manifest: &ValidatedManifest,
    input_path: &Path,
    module: &Module,
) -> Vec<Value> {
    let manifest = manifest.as_manifest();
    let mut diagnostics = Vec::new();
    let targets = collect_dsl_export_targets(module);
    let manifest_path = manifest.manifest_path().map(|path| path.as_path());
    for (dsl_name, entry) in &manifest.dsl {
        if !entry_matches_input(entry, manifest_path, input_path) {
            continue;
        }
        let expected_kind = entry.kind.explicit_name();
        for export in &entry.exports {
            validate_export(
                &mut diagnostics,
                dsl_name,
                entry,
                export,
                targets.get(&export.name),
                expected_kind,
                manifest_path,
                input_path,
            );
        }
    }
    diagnostics
}

/// Returns the export names selected by the manifest for the source file.
pub fn selected_export_names<'a>(
    manifest: &'a ValidatedManifest,
    input_path: &Path,
) -> BTreeSet<&'a str> {
    let manifest = manifest.as_manifest();
    let manifest_path = manifest.manifest_path().map(PathBuf::as_path);
    manifest
        .dsl
        .values()
        .filter(|entry| entry_matches_input(entry, manifest_path, input_path))
        .flat_map(|entry| entry.exports.iter().map(|export| export.name.as_str()))
        .collect()
}

fn entry_matches_input(entry: &DslEntry, manifest_path: Option<&Path>, input_path: &Path) -> bool {
    resolve_manifest_entry_path(&entry.entry, manifest_path)
        .is_some_and(|entry_path| paths_match(&entry_path, input_path))
}

fn validate_export(
    diagnostics: &mut Vec<Value>,
    dsl_name: &str,
    entry: &DslEntry,
    export: &DslExportRef,
    target: Option<&DslExportTarget>,
    expected_kind: Option<&str>,
    manifest_path: Option<&Path>,
    source_path: &Path,
) {
    let first_diagnostic = diagnostics.len();
    match target {
        Some(target) => {
            validate_public_visibility(diagnostics, dsl_name, export, target, manifest_path);
            validate_export_attribute(diagnostics, dsl_name, export, target, manifest_path);
            if let Some(kind) = expected_kind {
                validate_export_category(diagnostics, dsl_name, target, kind, manifest_path);
            }
            let manifest_descriptor =
                manifest_dsl_export_descriptor(entry, export, target.descriptor.declaration_kind);
            append_dsl_descriptor_drift_diagnostics(
                diagnostics,
                dsl_name,
                &target.descriptor,
                &manifest_descriptor,
                manifest_path,
                (source_path, target.span),
                entry,
                export,
            );
        }
        None => append_missing_export(diagnostics, dsl_name, export, manifest_path),
    }
    for diagnostic in &mut diagnostics[first_diagnostic..] {
        diagnostic["stage"] = "manifest_dsl".into();
        diagnostic["extensions"]["manifest.dsl"] = json!({
            "name": dsl_name,
            "export": export.name,
        });
        if diagnostic["extensions"]
            .get("manifest.source_declaration")
            .is_none()
        {
            diagnostic["extensions"]["manifest.source_declaration"] = json!({
                "path": source_path,
                "span": target.map(|target| target.span),
                "export": export.name,
            });
        }
        diagnostic["audit"]["code"] = diagnostic["code"].clone();
        diagnostic["audit"]["stage"] = diagnostic["stage"].clone();
        for key in [
            "manifest.dsl",
            "manifest.source_declaration",
            "manifest.comparison",
        ] {
            if let Some(value) = diagnostic["extensions"].get(key).cloned() {
                diagnostic["audit"][key] = value;
            }
        }
    }
}

fn validate_public_visibility(
    diagnostics: &mut Vec<Value>,
    dsl_name: &str,
    export: &DslExportRef,
    target: &DslExportTarget,
    manifest_path: Option<&Path>,
) {
    if !target.descriptor.public {
        diagnostics.push(
            manifest_diagnostic(
                CONFIG_DSL_EXPORT_NOT_PUBLIC_CODE,
                format!(
                    "DSL `{dsl_name}` のエクスポート `{}` は `pub` 宣言である必要があります",
                    export.name
                ),
                manifest_path,
                &["dsl", dsl_name, "exports"],
                Vec::new(),
            )
            .into_json(),
        );
    }
}

fn validate_export_attribute(
    diagnostics: &mut Vec<Value>,
    dsl_name: &str,
    export: &DslExportRef,
    target: &DslExportTarget,
    manifest_path: Option<&Path>,
) {
    if !target.has_dsl_export {
        diagnostics.push(
            manifest_diagnostic(
                CONFIG_DSL_EXPORT_ATTR_MISSING_CODE,
                format!(
                    "DSL `{dsl_name}` のエクスポート `{}` に `@dsl_export` が付与されていません",
                    export.name
                ),
                manifest_path,
                &["dsl", dsl_name, "exports"],
                Vec::new(),
            )
            .into_json(),
        );
    }
}

fn validate_export_category(
    diagnostics: &mut Vec<Value>,
    dsl_name: &str,
    target: &DslExportTarget,
    expected_kind: &str,
    manifest_path: Option<&Path>,
) {
    let category = target.descriptor.category.as_deref();
    if target.has_dsl_export && category != Some(expected_kind) {
        let actual = category.unwrap_or("未指定");
        let mut diagnostic = manifest_diagnostic(
            CONFIG_DSL_EXPORT_CATEGORY_MISMATCH_CODE,
            format!(
                "DSL `{dsl_name}` のカテゴリが一致しません。マニフェストは `{expected_kind}` を要求し、ソースでは `{actual}` です。"
            ),
            manifest_path,
            &["dsl", dsl_name, "kind"],
            vec![format!("expected: {expected_kind}"), format!("actual: {actual}")],
        );
        diagnostic.extensions.insert(
            "manifest.comparison".into(),
            json!({
                "field": "category",
                "expected": expected_kind,
                "actual": category,
            }),
        );
        diagnostics.push(diagnostic.into_json());
    }
}

fn append_missing_export(
    diagnostics: &mut Vec<Value>,
    dsl_name: &str,
    export: &DslExportRef,
    manifest_path: Option<&Path>,
) {
    diagnostics.push(
        manifest_diagnostic(
            CONFIG_DSL_EXPORT_MISSING_CODE,
            format!(
                "DSL `{dsl_name}` のエクスポート `{}` がソース内に見つかりません",
                export.name
            ),
            manifest_path,
            &["dsl", dsl_name, "exports"],
            Vec::new(),
        )
        .into_json(),
    );
}

/// Resolves a path relative to the manifest.
fn resolve_manifest_entry_path(entry: &Path, manifest_path: Option<&Path>) -> Option<PathBuf> {
    if entry.as_os_str().is_empty() {
        return None;
    }
    if entry.is_absolute() {
        return Some(entry.to_path_buf());
    }
    manifest_path
        .and_then(|path| path.parent())
        .map(|parent| parent.join(entry))
}

/// Checks whether two paths refer to the same entity.
fn paths_match(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

#[cfg(test)]
#[path = "manifest_paths_tests.rs"]
mod path_tests;
