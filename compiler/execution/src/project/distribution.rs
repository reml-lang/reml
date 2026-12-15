//! 説明文と同梱ファイルの内容をビルド記録と公開で照合する。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path};

use crate::cache::sha256_bytes;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishFile {
    pub sha256: String,
    pub contents: String,
}

const COMPONENT_INVENTORY: &str = "distribution-components.json";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DistributionComponent {
    pub package: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    pub files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentInventory {
    include: Vec<String>,
    components: Vec<DistributionComponent>,
}

pub(crate) fn files(
    root: &Path,
) -> Result<(BTreeMap<String, PublishFile>, Vec<DistributionComponent>), String> {
    let mut files = BTreeMap::new();
    for name in [
        "README.md",
        "README",
        "LICENSE",
        "LICENSE.md",
        "CHANGELOG.md",
    ] {
        let path = root.join(name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return Err(format!("publish.distribution.file_invalid: {name}")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!(
                    "publish.distribution.file_unavailable: {name}: {error}"
                ))
            }
        }
        let contents = fs::read_to_string(path)
            .map_err(|error| format!("publish.distribution.file_invalid: {name}: {error}"))?;
        let sha256 = crate::cache::sha256_bytes(contents.as_bytes());
        files.insert(name.into(), PublishFile { sha256, contents });
    }
    let inventory_path = root.join(COMPONENT_INVENTORY);
    let contents = match fs::read_to_string(&inventory_path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((files, Vec::new()))
        }
        Err(error) => return Err(format!("publish.distribution.inventory_invalid: {error}")),
    };
    let inventory: ComponentInventory = serde_json::from_str(&contents)
        .map_err(|error| format!("publish.distribution.inventory_invalid: {error}"))?;
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    let mut included = std::collections::BTreeSet::new();
    for name in inventory.include {
        let relative = Path::new(&name);
        if name == COMPONENT_INVENTORY
            || relative.as_os_str().is_empty()
            || !relative
                .components()
                .all(|component| matches!(component, Component::Normal(_)))
            || !included.insert(name.clone())
        {
            return Err(format!(
                "publish.distribution.component_path_invalid: {name}"
            ));
        }
        let path = root.join(relative);
        let canonical = path.canonicalize().map_err(|error| {
            format!("publish.distribution.component_unavailable: {name}: {error}")
        })?;
        if !canonical.starts_with(&root) || !canonical.is_file() {
            return Err(format!(
                "publish.distribution.component_path_invalid: {name}"
            ));
        }
        let contents = fs::read_to_string(canonical).map_err(|error| {
            format!("publish.distribution.component_unavailable: {name}: {error}")
        })?;
        files.insert(
            name,
            PublishFile {
                sha256: sha256_bytes(contents.as_bytes()),
                contents,
            },
        );
    }
    let mut components = inventory.components;
    let declared: std::collections::BTreeSet<_> = components
        .iter()
        .flat_map(|component| component.files.iter())
        .cloned()
        .collect();
    for path in included.difference(&declared) {
        components.push(DistributionComponent {
            package: path.clone(),
            version: String::new(),
            license: None,
            files: vec![path.clone()],
        });
    }
    files.insert(
        COMPONENT_INVENTORY.into(),
        PublishFile {
            sha256: sha256_bytes(contents.as_bytes()),
            contents,
        },
    );
    Ok((files, components))
}

pub fn capture_distribution_inputs(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let path = root.join("reml.toml");
    let raw = fs::read_to_string(&path)
        .map_err(|error| format!("publish.distribution.manifest_unavailable: {error}"))?;
    let manifest = reml_runtime_core::config::decode_manifest(&raw, &path)
        .map_err(|_| "publish.distribution.manifest_invalid")?;
    Ok(fingerprints(
        manifest.project.description.as_deref(),
        manifest.project.license.as_deref(),
        &files(root)?.0,
    ))
}

pub(crate) fn fingerprints(
    description: Option<&str>,
    license: Option<&str>,
    files: &BTreeMap<String, PublishFile>,
) -> BTreeMap<String, String> {
    let mut inputs: BTreeMap<_, _> = files
        .iter()
        .map(|(name, file)| (name.clone(), file.sha256.clone()))
        .collect();
    if let Some(description) = description {
        inputs.insert(
            "project.description".into(),
            sha256_bytes(description.as_bytes()),
        );
    }
    if let Some(license) = license {
        inputs.insert("project.license".into(), sha256_bytes(license.as_bytes()));
    }
    inputs
}
