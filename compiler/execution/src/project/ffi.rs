//! C bindings and native link inputs declared in a project manifest.

use std::path::{Path, PathBuf};

use reml_runtime_core::config::{decode_manifest, NativeFfiSection};

use super::FrontendManifest;

pub(super) fn validate(root: &Path, config: &NativeFfiSection) -> Result<(), String> {
    for library in &config.libraries {
        if library.is_empty()
            || library.starts_with('-')
            || !library
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"_+.-".contains(&ch))
        {
            return Err(format!(
                "ffi.build.config_invalid: C ライブラリ名が不正です ({library})"
            ));
        }
    }
    if let Some(file) = &config.bindgen {
        if !root.join(file).is_file() {
            return Err(format!(
                "ffi.build.input_missing: {}",
                root.join(file).display()
            ));
        }
    }
    Ok(())
}

pub(crate) fn link_inputs(
    manifest: Option<&FrontendManifest>,
) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let Some(manifest) = manifest else {
        return Ok((Vec::new(), Vec::new()));
    };
    let text = std::fs::read_to_string(&manifest.path).map_err(|error| error.to_string())?;
    if crate::cache::sha256_bytes(text.as_bytes()) != manifest.sha256 {
        return Err(format!(
            "manifest.snapshot.changed: {}",
            manifest.path.display()
        ));
    }
    let decoded = decode_manifest(&text, &manifest.path)
        .map_err(|error| format!("ffi.build.config_invalid: {}", error.message))?;
    let Some(config) = decoded.ffi else {
        return Ok((Vec::new(), Vec::new()));
    };
    let directory = manifest.path.parent().unwrap_or_else(|| Path::new("."));
    validate(directory, &config)?;
    let objects = config
        .objects
        .iter()
        .map(|object| {
            let path = directory.join(object);
            path.is_file()
                .then_some(path.clone())
                .ok_or_else(|| format!("ffi.build.input_missing: {}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((objects, config.libraries))
}
