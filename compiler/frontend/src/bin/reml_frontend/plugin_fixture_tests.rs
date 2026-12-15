//! Covers fixture form and entry precedence, path resolution, and rejected inputs.
use super::plugin_fixture::resolve_plugin_registry_fixture;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[test]
fn list_entries_take_precedence_and_first_matching_entry_keeps_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("registry.json");
    let metadata = json!({"opaque": [null, {"日本😀": true}]});
    fs::write(
        &path,
        serde_json::to_vec(&json!({
            "plugins": [
                {"ref": "pkg", "bundle_path": "one.json", "metadata": metadata},
                {"ref": "pkg", "bundle_path": "two.json", "metadata": false}
            ], "ref": "unused", "bundle_path": "unused.json", "metadata": false
        }))
        .unwrap(),
    )
    .unwrap();
    let entry = resolve_plugin_registry_fixture(path.to_str().unwrap(), "pkg").unwrap();
    assert_eq!(entry.plugin_ref, "pkg");
    assert_eq!(
        entry.bundle_path,
        dir.path().join("one.json").to_string_lossy()
    );
    assert_eq!(entry.metadata, metadata);
}

#[test]
fn single_shape_and_empty_list_keep_absolute_and_relative_paths_without_canonicalization() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("registry.json");
    for (plugins, bundle_path) in [
        (
            None,
            dir.path()
                .join("missing.json")
                .to_string_lossy()
                .into_owned(),
        ),
        (Some(json!([])), "nested/../missing.json".to_string()),
    ] {
        let mut value = json!({"ref": "pkg", "bundle_path": bundle_path, "metadata": [false, 7]});
        if let Some(plugins) = plugins {
            value["plugins"] = plugins;
        }
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let entry = resolve_plugin_registry_fixture(path.to_str().unwrap(), "pkg").unwrap();
        let expected = if Path::new(&bundle_path).is_relative() {
            dir.path().join(&bundle_path)
        } else {
            PathBuf::from(&bundle_path)
        };
        assert_eq!(entry.bundle_path, expected.to_string_lossy());
        assert_eq!(entry.metadata, json!([false, 7]));
    }
}

#[test]
fn fixture_rejects_io_json_incomplete_shape_and_missing_reference_at_distinct_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("registry.json");
    let resolve_error = || {
        resolve_plugin_registry_fixture(path.to_str().unwrap(), "missing")
            .unwrap_err()
            .to_string()
    };
    let error = resolve_error();
    assert!(error.starts_with("--registry-fixture の読み取りに失敗しました:"));
    assert!(error.contains(path.to_str().unwrap()));
    for (raw, prefix) in [
        ("{", "--registry-fixture JSON の解析に失敗しました:"),
        (
            r#"{"plugins":[{}]}"#,
            "--registry-fixture JSON の解析に失敗しました:",
        ),
        (
            r#"{"ref":"missing","bundle_path":"x","metadata":null}"#,
            "--registry-fixture は plugins[] または ref/bundle_path/metadata を含む必要があります",
        ),
        (
            r#"{"plugins":[{"ref":"other","bundle_path":"x","metadata":false}]}"#,
            "--registry-fixture に registry 参照 `missing` の entry がありません",
        ),
    ] {
        fs::write(&path, raw).unwrap();
        assert!(resolve_error().starts_with(prefix));
    }
}
