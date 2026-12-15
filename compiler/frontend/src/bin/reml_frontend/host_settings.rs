//! Loads and applies manifest and LSP settings. The CLI entry point controls call order and format selection.
use super::lsp_settings::{detect_lsp_config_path, load_lsp_config_overrides, LspOverrideFlags};
use super::run_arguments::RunOverrides;
use super::run_settings::RunSettings;
use super::{
    artifact_arguments::OutputPaths,
    host_arguments::HostInputs,
    lsp_config_output,
    stream_settings::StreamSettings,
    typecheck_arguments::TypecheckOptions,
    workspace_settings::{apply_workspace_config, WorkspaceConfigApply},
};
use reml_frontend::output::cli::OutputFormat;
use reml_runtime::run_config::apply_manifest_overrides;
use reml_runtime::run_config::ApplyManifestOverridesArgs;
use reml_runtime_core::config::{decode_manifest, prepare_manifest, ValidatedManifest};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug)]
pub(super) struct ManifestInputError {
    pub(super) diagnostic: Value,
    pub(super) output: OutputFormat,
}

impl std::fmt::Display for ManifestInputError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = &self.diagnostic;
        write!(
            formatter,
            "{}: {}",
            value["code"].as_str().unwrap_or("config.manifest.invalid"),
            value["message"].as_str().unwrap_or_default(),
        )
    }
}

impl std::error::Error for ManifestInputError {}

pub(super) fn read_manifest(
    path: &Path,
    expected_sha256: Option<&str>,
    output: OutputFormat,
) -> Result<(String, ValidatedManifest), ManifestInputError> {
    let read_error = |code, message: String| ManifestInputError {
        diagnostic: json!({
            "code": code, "severity": "error", "stage": "manifest_read",
            "message": message,
            "extensions": {"config": {"source": "manifest", "path": path}},
        }),
        output,
    };
    let body = std::fs::read_to_string(path).map_err(|error| {
        read_error(
            "config.manifest.io_error",
            format!(
                "マニフェスト {} の読み込みに失敗しました: {error}",
                path.display()
            ),
        )
    })?;
    if let Some(expected) = expected_sha256 {
        if format!("{:x}", Sha256::digest(body.as_bytes())) != expected {
            return Err(read_error(
                "manifest.snapshot.changed",
                format!(
                    "検証後に {} が変更されました。コマンドを再実行してください",
                    path.display()
                ),
            ));
        }
    }
    let failure = |error: Box<reml_runtime_core::ensure::GuardDiagnostic>, phase| {
        let mut diagnostic = error.into_json();
        diagnostic["stage"] = json!(phase);
        ManifestInputError { diagnostic, output }
    };
    let manifest =
        decode_manifest(&body, path).map_err(|error| failure(error, "manifest_decode"))?;
    let validated =
        prepare_manifest(manifest).map_err(|error| failure(error, "manifest_validation"))?;
    Ok((body, validated))
}

fn apply_manifest(manifest: &ValidatedManifest, run_config: &mut RunSettings) {
    let overrides = apply_manifest_overrides(ApplyManifestOverridesArgs {
        manifest: manifest.as_manifest(),
        format: run_config.config_format(),
        stage: run_config.config_stage(),
    });
    run_config.apply_manifest_overrides(overrides);
}

pub(super) fn apply_lsp(run_config: &mut RunSettings, run_overrides: &RunOverrides) {
    if let Some(path) = detect_lsp_config_path() {
        match load_lsp_config_overrides(&path) {
            Ok(overrides) => {
                run_config.apply_lsp_config_overrides(
                    overrides,
                    LspOverrideFlags {
                        trace_overridden: run_overrides.trace,
                        merge_warnings_overridden: run_overrides.merge_warnings,
                        experimental_effects_overridden: run_overrides.experimental_effects,
                    },
                );
            }
            Err(err) => {
                eprintln!("[LSP] 設定の読み込みに失敗しました: {err}");
            }
        }
    }
}

/// Borrows existing caller-owned values only for applying settings.
pub(super) struct HostSettingsRequest<'a> {
    pub(super) host_inputs: &'a mut HostInputs,
    pub(super) run_config: &'a mut RunSettings,
    pub(super) stream_config: &'a mut StreamSettings,
    pub(super) typecheck_options: &'a mut TypecheckOptions,
    pub(super) output_paths: &'a mut OutputPaths,
    pub(super) output_format: OutputFormat,
    pub(super) run_overrides: &'a RunOverrides,
    pub(super) manifest: Option<&'a ValidatedManifest>,
}

pub(super) fn apply_configuration(mut request: HostSettingsRequest<'_>) {
    apply_workspace_if_requested(&mut request);
    if let Some(manifest) = request.manifest {
        apply_manifest(manifest, request.run_config);
    }

    if matches!(
        request.output_format,
        OutputFormat::Lsp | OutputFormat::LspDerive
    ) {
        apply_lsp(request.run_config, request.run_overrides);
    }

    lsp_config_output::emit_lsp_config(request.output_paths.emit_lsp_config.as_ref());
}

fn apply_workspace_if_requested(request: &mut HostSettingsRequest<'_>) {
    if let Some(additional) = request.host_inputs.config_path.clone() {
        if let Err(error) = apply_workspace_config(WorkspaceConfigApply {
            path: &additional,
            run_config: request.run_config,
            stream_config: request.stream_config,
            runtime_capabilities: &mut request.host_inputs.runtime_capabilities,
            row_mode: &mut request.typecheck_options.row_mode,
            emit_typeck_debug: &mut request.output_paths.emit_typeck_debug,
            trace_overridden: request.run_overrides.trace,
            merge_overridden: request.run_overrides.merge_warnings,
            diagnostic_filter_overridden: request.run_overrides.diagnostic_filter,
            audit_policy_overridden: request.run_overrides.audit_policy,
            allow_top_level_expr_overridden: request.run_overrides.allow_top_level_expr,
        }) {
            eprintln!("[CONFIG] {}", error);
        }
    }
}
