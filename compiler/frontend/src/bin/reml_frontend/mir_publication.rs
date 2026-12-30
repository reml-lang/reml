//! Takes limited inputs for MIR publication and handles profiles, metadata, linking, resealing, and file output.
use super::{
    artifact_output::write_json_file, dictionary_linking, embedded_pruning,
    frontend_inference::package_module_path, frontend_phases::CompilationSource, mir_linking,
    test_harness,
};
use reml_contracts::dsl_export::DslExportDescriptor;
use reml_frontend::{
    dsl_exports::{collect_dsl_export_targets, selected_export_names},
    semantics::{mir::MirModule, typed::TypedModule},
    typeck::{
        LockedPackageArtifact, PackageCodeReference, TypeRowMode, TypecheckConfig, TypecheckReport,
    },
};
use reml_runtime::config::load_plugin_bootstrap_contracts_for_source;
use reml_runtime_core::config::ValidatedManifest;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
pub(super) struct MirPublication<'a> {
    pub(super) output: &'a Path,
    pub(super) environment_paths: &'a [PathBuf],
    pub(super) code_paths: &'a [PathBuf],
    pub(super) required_package_code: &'a BTreeMap<String, PackageCodeReference>,
    pub(super) package_link_order: Option<&'a [LockedPackageArtifact]>,
    pub(super) test_identifier: Option<&'a str>,
    pub(super) typecheck_config: &'a TypecheckConfig,
    pub(super) manifest: Option<&'a ValidatedManifest>,
    pub(super) report: &'a TypecheckReport,
}
pub(super) fn publish_mir(
    request: MirPublication<'_>,
    source: &CompilationSource<'_>,
    typed: &TypedModule,
    mir: &mut MirModule,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(identifier) = request.test_identifier {
        test_harness::prepare_test_harness(
            identifier,
            source.module,
            source.input,
            source.text,
            typed,
            request.report,
            mir,
        )?;
        let config = request.typecheck_config;
        let runtime_grants = config
            .runtime_capabilities
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        mir.apply_capability_grants_with_source(
            config.attribute_capability_grant_stage().as_str(),
            Some(config.attribute_capability_grant_source()),
            &runtime_grants,
        );
    }
    let plugin_project = request
        .manifest
        .and_then(|manifest| manifest.as_manifest().manifest_path())
        .map_or(source.physical_input, PathBuf::as_path);
    mir.plugin_bootstrap = load_plugin_bootstrap_contracts_for_source(plugin_project)
        .map_err(|err| format!("runtime.plugin.install_cache_invalid: {err}"))?;
    mir.dsl_exports = published_dsl_exports(request.manifest, source, request.report)?;
    link_and_write(request, mir)
}

fn published_dsl_exports(
    manifest: Option<&ValidatedManifest>,
    source: &CompilationSource<'_>,
    report: &TypecheckReport,
) -> Result<Vec<DslExportDescriptor>, Box<dyn std::error::Error>> {
    let modules = source
        .module
        .map(|module| (source.physical_input, module))
        .into_iter()
        .chain(
            source
                .source_modules
                .iter()
                .zip(source.additional)
                .filter(|_| manifest.is_some())
                .map(|(path, (_, module))| (path.as_path(), module)),
        );
    let mut exports = Vec::new();
    for (path, module) in modules {
        let selected = manifest.map(|manifest| selected_export_names(manifest, path));
        if selected.as_ref().is_some_and(|names| names.is_empty()) {
            continue;
        }
        let module_path = if module.header.is_some() || report.resolved_package().is_some() {
            package_module_path(Some(module), source.input)
        } else {
            "<current>".to_owned()
        };
        for target in collect_dsl_export_targets(module).into_values() {
            let mut descriptor = target.descriptor;
            if !target.has_dsl_export
                || !descriptor.public
                || selected
                    .as_ref()
                    .is_some_and(|names| !names.contains(descriptor.name.as_str()))
            {
                continue;
            }
            let (kind, ty) = report
                .dsl_export_type(&module_path, &target.binding_name)
                .ok_or_else(|| {
                    format!(
                        "DSL公開入口 `{}` の検査済みの型を取得できません",
                        descriptor.name
                    )
                })?;
            descriptor.ty = Some(ty.to_owned());
            descriptor.declaration_kind = kind;
            descriptor.validate_for_current_writer()?;
            exports.push(descriptor);
        }
    }
    exports.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(exports)
}
fn link_and_write(
    request: MirPublication<'_>,
    mir: &MirModule,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut linked_mir = serde_json::to_value(mir)?;
    if let Some(functions) = linked_mir
        .get_mut("functions")
        .and_then(serde_json::Value::as_array_mut)
    {
        for function in functions
            .iter_mut()
            .filter_map(serde_json::Value::as_object_mut)
        {
            if function.contains_key("call_effects") {
                if request.typecheck_config.type_row_mode == TypeRowMode::DualWrite {
                    function
                        .entry("effects")
                        .or_insert_with(|| serde_json::json!([]));
                } else {
                    function.remove("effects");
                }
            }
        }
    }
    let trait_code_artifacts = mir_linking::load_verified_trait_code_artifacts(
        request.environment_paths,
        request.code_paths,
        request.package_link_order,
    )?;
    mir_linking::verify_package_code_requirements(
        request.required_package_code,
        &trait_code_artifacts,
    )?;
    mir_linking::merge_trait_code_artifacts(&mut linked_mir, &trait_code_artifacts)?;
    dictionary_linking::link_dictionaries(&mut linked_mir)?;
    embedded_pruning::remove_unused_functions(&mut linked_mir)?;
    mir_linking::refresh_mir_allocation_body_digests(&mut linked_mir)?;
    write_json_file(request.output, &linked_mir)?;
    Ok(())
}
