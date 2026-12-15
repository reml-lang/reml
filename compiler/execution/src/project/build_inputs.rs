//! ビルドと公開で照合するプロジェクト入力。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use reml_runtime_core::config::decode_manifest;

use crate::cache::{sha256_bytes, sha256_file};

use super::ProjectBuildContext;

pub fn capture(context: &ProjectBuildContext) -> Result<BTreeMap<String, String>, String> {
    capture_for_revalidation(context, None)
}

pub(crate) fn capture_for_revalidation(
    context: &ProjectBuildContext,
    recorded_project: Option<&str>,
) -> Result<BTreeMap<String, String>, String> {
    let manifest_path = context.root.join("reml.toml");
    let manifest = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("build.inputs.manifest_unavailable: {error}"))?;
    if sha256_bytes(manifest.as_bytes()) != context.manifest_sha256 {
        return Err("build.inputs.changed: reml.toml".into());
    }
    let mut manifest =
        decode_manifest(&manifest, &manifest_path).map_err(|_| "build.inputs.manifest_invalid")?;
    let ffi_inputs = manifest
        .ffi
        .as_ref()
        .map(|ffi| {
            ffi.objects
                .iter()
                .chain(&ffi.bindgen)
                .map(|input| context.root.join(input))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    manifest.project.description = None;
    // 旧ビルド記録がライセンス込みのマニフェストと一致する場合も再利用できる。
    if let Some(license) = manifest.project.license.take() {
        if let Some(recorded_project) = recorded_project {
            manifest.project.license = Some(license);
            let previous = serde_json::to_value(&manifest.project)
                .and_then(|project| serde_json::to_vec(&project))
                .map_err(|error| error.to_string())?;
            if sha256_bytes(&previous) != recorded_project {
                manifest.project.license = None;
            }
        }
    }

    let mut data = serde_json::to_value(manifest).map_err(|error| error.to_string())?;
    let fields = data
        .as_object_mut()
        .ok_or("build.inputs.manifest_invalid")?;
    let mut inputs = BTreeMap::new();
    if let Some(serde_json::Value::Object(selections)) = fields.remove("execution") {
        for (field, selection) in selections {
            push_value(&mut inputs, format!("execution.{field}"), &selection)?;
        }
    }
    for (section, values) in fields {
        push_value(&mut inputs, format!("manifest.{section}"), values)?;
    }

    for (kind, paths) in [
        ("source", &context.sources),
        ("dependency", &context.package_artifacts),
    ] {
        for path in paths {
            let key = format!("{kind}:{}", relative_path(&context.root, path)?);
            let digest = sha256_file(path)
                .map_err(|error| format!("build.inputs.file_unavailable: {key}: {error}"))?;
            if inputs.insert(key.clone(), digest).is_some() {
                return Err(format!("build.inputs.file_duplicate: {key}"));
            }
        }
    }
    inputs.insert(
        "source.entry".into(),
        sha256_bytes(relative_path(&context.root, &context.source)?.as_bytes()),
    );
    if let Some(lock) = &context.lock_sha256 {
        let actual = sha256_file(&context.root.join("reml.lock"))
            .map_err(|error| format!("build.inputs.lock_unavailable: {error}"))?;
        if &actual != lock {
            return Err("build.inputs.changed: reml.lock".into());
        }
        inputs.insert("dependency:reml.lock".into(), actual);
    }
    add_external_files(
        &mut inputs,
        "external",
        ffi_inputs.iter().map(|path| path.as_path()),
    )?;
    Ok(inputs)
}

pub fn changed(
    recorded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
) -> Vec<String> {
    recorded
        .keys()
        .chain(current.keys())
        .filter(|key| recorded.get(*key) != current.get(*key))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect()
}

pub fn add_external_files<'a>(
    inputs: &mut BTreeMap<String, String>,
    label: &str,
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<(), String> {
    for path in paths {
        let absolute = std::path::absolute(path)
            .map_err(|error| format!("build.inputs.file_path_invalid: {error}"))?;
        let name = absolute.to_str().ok_or("build.inputs.file_path_invalid")?;
        let hash = sha256_file(&absolute)
            .map_err(|error| format!("build.inputs.file_unavailable: {name}: {error}"))?;
        inputs.insert(format!("{label}:{name}"), hash);
    }
    Ok(())
}

pub fn recapture_external_files(
    recorded: &BTreeMap<String, String>,
    current: &mut BTreeMap<String, String>,
) {
    for key in recorded.keys() {
        if let Some(path) = key
            .strip_prefix("external:")
            .or_else(|| key.strip_prefix("linked:"))
        {
            if let Ok(hash) = sha256_file(Path::new(path)) {
                current.insert(key.clone(), hash);
            }
        }
    }
}

fn push_value(
    inputs: &mut BTreeMap<String, String>,
    key: String,
    value: &serde_json::Value,
) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
    inputs.insert(key, sha256_bytes(&bytes));
    Ok(())
}

fn relative_path(root: &Path, path: &Path) -> Result<String, String> {
    path.strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .map(|relative| relative.replace(std::path::MAIN_SEPARATOR, "/"))
        .ok_or_else(|| format!("build.inputs.file_path_invalid: {}", path.display()))
}
