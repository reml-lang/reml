//! 公開CLIとエディタが共有する、マニフェストからのソース集合の解決。

use std::{
    ffi::OsStr,
    fs,
    path::{Component, Path, PathBuf},
};
use toml_edit::{DocumentMut, Item};

/// Runs the generator at a CLI project boundary before taking the source snapshot.
pub fn generate_native_bindings(
    root: &Path,
    config: &reml_runtime_core::config::NativeFfiSection,
) -> Result<(), String> {
    let Some(bindgen) = &config.bindgen else {
        return Ok(());
    };
    let tool = std::env::var_os("REML_BINDGEN").unwrap_or_else(|| "reml-bindgen".into());
    let output = std::process::Command::new(tool)
        .current_dir(root)
        .arg("--config")
        .arg(bindgen)
        .output()
        .map_err(|error| {
            format!("ffi.build.bindgen_failed: reml-bindgen を起動できません ({error})")
        })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "ffi.build.bindgen_failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout).trim(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// マニフェストに従って選んだパッケージのソース。先頭は実行入口。
pub struct ProjectSources {
    pub root: PathBuf,
    pub entry: PathBuf,
    pub sources: Vec<PathBuf>,
    source_root: PathBuf,
}

impl ProjectSources {
    /// 入口と収集ルート配下のソースを、決定的な順で取得する。
    pub fn resolve(root: &Path, manifest: &DocumentMut) -> Result<Self, String> {
        let build = manifest.get("build");
        let entry = build
            .and_then(|item| item.get("entry"))
            .and_then(Item::as_str)
            .or_else(|| {
                manifest
                    .get("dsl")
                    .and_then(|item| item.get("lite"))
                    .and_then(|item| item.get("entry"))
                    .and_then(Item::as_str)
            })
            .ok_or_else(|| "manifest.entry.missing: build.entry or dsl.lite.entry".to_string())?;
        let root = root
            .canonicalize()
            .map_err(|error| format!("manifest.project.invalid: {error}"))?;
        let source_root = match build.and_then(|item| item.get("source_root")) {
            Some(item) => item.as_str().filter(|path| !path.is_empty()).ok_or_else(|| {
                "manifest.source_root.invalid: build.source_root には空でないパス文字列を指定してください"
                    .to_string()
            })?,
            None => "src",
        };
        let configured_entry = root.join(entry);
        let configured_root = root.join(source_root);
        let entry = configured_entry.canonicalize().map_err(|error| {
            format!(
                "manifest.entry.unavailable: 起動ファイル {} を開けません（収集ディレクトリ: {}）: {error}",
                configured_entry.display(),
                configured_root.display(),
            )
        })?;
        let source_root = configured_root.canonicalize().map_err(|error| {
            format!(
                "manifest.source_root.unavailable: build.source_root の {} を開けません（起動ファイル: {}）: {error}",
                configured_root.display(),
                entry.display(),
            )
        })?;
        if !source_root.starts_with(&root) || !source_root.is_dir() {
            return Err(format!(
                "manifest.source_root.invalid: build.source_root の {} は {} 配下のディレクトリである必要があります",
                source_root.display(),
                root.display(),
            ));
        }
        if !entry.starts_with(&source_root) {
            return Err(format!(
                "manifest.entry.outside_source_root: 起動ファイル {} は build.source_root の {} 配下にありません",
                entry.display(),
                source_root.display(),
            ));
        }
        if !entry.is_file() {
            return Err(format!(
                "manifest.entry.unavailable: 起動ファイル {} は通常のファイルである必要があります",
                entry.display(),
            ));
        }
        let mut sources = Vec::new();
        collect_sources(&source_root, &source_root, &mut sources)?;
        sources.sort();
        sources.retain(|candidate| candidate != &entry);
        sources.insert(0, entry.clone());
        Ok(Self {
            root,
            entry,
            sources,
            source_root,
        })
    }

    /// 未保存のバッファにも、ディスク上のソースと同じ範囲を適用する。
    pub fn allows_open_source(&self, path: &Path) -> bool {
        if path == self.entry {
            return true;
        }
        let Some(parent) = path.parent() else {
            return false;
        };
        let Ok(relative) = parent.strip_prefix(&self.source_root) else {
            return false;
        };
        is_reml_file(path)
            && relative.components().all(|component| {
                matches!(component, Component::Normal(name) if !excluded_directory(name))
            })
    }
}

fn is_reml_file(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("reml"))
}

fn excluded_directory(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') || matches!(name.as_ref(), "build" | "target" | "node_modules")
}

fn collect_sources(
    source_root: &Path,
    directory: &Path,
    output: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let mut entries = fs::read_dir(directory)
        .map_err(|error| format!("manifest.sources.read_failed: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("manifest.sources.read_failed: {error}"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let file_type = entry
            .file_type()
            .map_err(|error| format!("manifest.sources.metadata_failed: {error}"))?;
        let path = entry.path();
        if file_type.is_dir() && !excluded_directory(&entry.file_name()) {
            collect_sources(source_root, &path, output)?;
        } else if file_type.is_file() && is_reml_file(&path) {
            let source = path
                .canonicalize()
                .map_err(|error| format!("manifest.sources.invalid: {error}"))?;
            if !source.starts_with(source_root) {
                return Err(format!(
                    "manifest.source.outside_source_root: {} は build.source_root の {} 配下にありません",
                    source.display(),
                    source_root.display(),
                ));
            }
            output.push(source);
        }
    }
    Ok(())
}
