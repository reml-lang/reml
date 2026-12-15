//! Fills in capability, debug, and provenance data before MIR publication using a narrow view of CLI state.
use reml_mir::MirDebugInfo;
use reml_frontend::{
    parser::{ast::Module, RunConfig},
    semantics::mir::{self, MirModule},
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

type NamedSource = (PathBuf, String, BTreeSet<String>);

pub(super) fn build_debug_info(
    mir: &MirModule,
    module: Option<&Module>,
    input_path: &Path,
    physical_input_path: &Path,
    source: &str,
    paths: &[PathBuf],
    modules: &[(String, Module)],
) -> io::Result<MirDebugInfo> {
    Ok(if modules.is_empty() {
        mir::debug_info_from_module_source(mir, input_path, source)
    } else {
        let entry_module_path = entry_module_path(module);
        let mut entry_names = entry_function_names(module, &entry_module_path);
        let mut named_sources = Vec::with_capacity(modules.len() + 1);
        let mut assigned = entry_names.clone();
        append_additional_sources(mir, paths, modules, &mut assigned, &mut named_sources)?;
        entry_names.extend(
            mir.functions
                .iter()
                .map(|function| function.name.clone())
                .filter(|name| !assigned.contains(name)),
        );
        named_sources.insert(
            0,
            (
                physical_input_path.to_path_buf(),
                source.to_string(),
                entry_names,
            ),
        );
        mir::debug_info_from_module_sources(mir, &named_sources)
    })
}

fn entry_module_path(module: Option<&Module>) -> String {
    module
        .and_then(|module| module.header.as_ref())
        .map(|header| header.path.render())
        .unwrap_or_default()
        .trim_start_matches("::")
        .to_string()
}

fn entry_function_names(module: Option<&Module>, entry_module_path: &str) -> BTreeSet<String> {
    module
        .into_iter()
        .flat_map(|module| module.functions.iter())
        .map(|function| {
            if function.name.name == "main" {
                "main".to_string()
            } else {
                format!("root.{entry_module_path}.{}", function.name.name)
            }
        })
        .collect::<BTreeSet<_>>()
}

fn append_additional_sources(
    mir: &MirModule,
    paths: &[PathBuf],
    modules: &[(String, Module)],
    assigned: &mut BTreeSet<String>,
    named_sources: &mut Vec<NamedSource>,
) -> io::Result<()> {
    for (path, (module_path, module)) in paths.iter().zip(modules) {
        let owner = format!("root.{module_path}");
        let mut names = module
            .functions
            .iter()
            .map(|function| format!("{owner}.{}", function.name.name))
            .collect::<BTreeSet<_>>();
        for binding in &mir.module_bindings {
            if binding
                .name
                .rsplit_once('.')
                .is_some_and(|(module, _)| module == owner)
            {
                names.insert(binding.function.clone());
            }
        }
        assigned.extend(names.iter().cloned());
        named_sources.push((path.clone(), fs::read_to_string(path)?, names));
    }
    Ok(())
}

pub(super) fn apply_run_metadata(
    module: &mut MirModule,
    runconfig_top_level: &Value,
    run_config: &RunConfig,
) {
    module.run_config = Some(runconfig_top_level.clone());
    if let Some(cfg_provenance) = run_config.extension("cfg_provenance") {
        if let Some(digest) = cfg_provenance
            .get("environment_sha256")
            .and_then(Value::as_str)
        {
            module
                .diagnostics_metadata
                .insert("cfg.environment_sha256".to_string(), digest.to_string());
        }
        module.diagnostics_metadata.insert(
            "cfg.provenance".to_string(),
            serde_json::to_string(cfg_provenance)
                .expect("cfg provenance in RunConfig must serialize"),
        );
    }
}
