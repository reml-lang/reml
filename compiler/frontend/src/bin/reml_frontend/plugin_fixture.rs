//! Defines registry fixture forms, selects and loads entries, and resolves paths.
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Debug, Deserialize)]
struct PluginRegistryFixtureFile {
    #[serde(default)]
    plugins: Vec<PluginRegistryFixtureEntry>,
    #[serde(rename = "ref")]
    plugin_ref: Option<String>,
    bundle_path: Option<String>,
    metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PluginRegistryFixtureEntry {
    #[serde(rename = "ref")]
    pub(super) plugin_ref: String,
    pub(super) bundle_path: String,
    pub(super) metadata: Value,
}

pub(super) fn resolve_plugin_registry_fixture(
    fixture_path: &str,
    plugin_ref: &str,
) -> Result<PluginRegistryFixtureEntry, Box<dyn std::error::Error>> {
    let fixture_path = PathBuf::from(fixture_path);
    let raw = read_fixture(&fixture_path)?;
    let fixture: PluginRegistryFixtureFile = serde_json::from_str(&raw)
        .map_err(|error| format!("--registry-fixture JSON の解析に失敗しました: {error}"))?;
    let entries = if fixture.plugins.is_empty() {
        single_fixture_entry(fixture.plugin_ref, fixture.bundle_path, fixture.metadata)?
    } else {
        fixture.plugins
    };
    let mut entry = select_fixture_entry(entries, plugin_ref)?;
    resolve_bundle_path(&fixture_path, &mut entry);
    Ok(entry)
}

fn read_fixture(fixture_path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    fs::read_to_string(fixture_path)
        .map_err(|error| {
            format!(
                "--registry-fixture の読み取りに失敗しました: {} ({error})",
                fixture_path.display()
            )
        })
        .map_err(Into::into)
}

fn single_fixture_entry(
    plugin_ref: Option<String>,
    bundle_path: Option<String>,
    metadata: Option<Value>,
) -> Result<Vec<PluginRegistryFixtureEntry>, Box<dyn std::error::Error>> {
    match (plugin_ref, bundle_path, metadata) {
        (Some(plugin_ref), Some(bundle_path), Some(metadata)) => {
            Ok(vec![PluginRegistryFixtureEntry {
                plugin_ref,
                bundle_path,
                metadata,
            }])
        }
        _ => Err(
            "--registry-fixture は plugins[] または ref/bundle_path/metadata を含む必要があります"
                .into(),
        ),
    }
}

fn select_fixture_entry(
    entries: Vec<PluginRegistryFixtureEntry>,
    plugin_ref: &str,
) -> Result<PluginRegistryFixtureEntry, Box<dyn std::error::Error>> {
    entries
        .into_iter()
        .find(|entry| entry.plugin_ref == plugin_ref)
        .ok_or_else(|| {
            format!("--registry-fixture に registry 参照 `{plugin_ref}` の entry がありません")
        })
        .map_err(Into::into)
}

fn resolve_bundle_path(fixture_path: &Path, entry: &mut PluginRegistryFixtureEntry) {
    let bundle_path = PathBuf::from(&entry.bundle_path);
    if bundle_path.is_relative() {
        let base = fixture_path.parent().unwrap_or_else(|| Path::new("."));
        entry.bundle_path = base.join(bundle_path).to_string_lossy().to_string();
    }
}
