//! Tests entry paths, including lexical comparison when a path does not exist.
use super::{paths_match, resolve_manifest_entry_path};
use std::{fs, path::Path};

#[test]
fn entry_resolution_keeps_empty_absolute_and_manifest_parent_boundaries() {
    assert_eq!(resolve_manifest_entry_path(Path::new(""), None), None);
    assert_eq!(
        resolve_manifest_entry_path(Path::new("日本.reml"), None),
        None
    );
    assert_eq!(
        resolve_manifest_entry_path(Path::new("日本.reml"), Some(Path::new("reml.toml"))),
        Some(Path::new("日本.reml").to_path_buf())
    );
    assert_eq!(
        resolve_manifest_entry_path(
            Path::new("../日本.reml"),
            Some(Path::new("project/config/reml.toml"))
        ),
        Some(Path::new("project/config/../日本.reml").to_path_buf())
    );
    let temp = tempfile::tempdir().unwrap();
    let absolute = temp.path().join("日本.reml");
    assert_eq!(resolve_manifest_entry_path(&absolute, None), Some(absolute));
}

#[test]
fn path_identity_uses_real_files_then_missing_path_spelling() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("日本.reml");
    let other = temp.path().join("other.reml");
    let missing = temp.path().join("missing.reml");
    let other_missing = temp.path().join("other-missing.reml");
    fs::write(&file, "same contents").unwrap();
    fs::write(&other, "same contents").unwrap();
    assert!(paths_match(&file, &file));
    assert!(!paths_match(&file, &other));
    assert!(!paths_match(&file, &missing));
    assert!(!paths_match(&missing, &file));
    assert!(paths_match(&missing, &missing));
    assert!(!paths_match(&missing, &other_missing));
    assert!(paths_match(&missing, &temp.path().join("./missing.reml")));
    assert!(!paths_match(
        &missing,
        &temp.path().join("sub/../missing.reml")
    ));
    #[cfg(unix)]
    {
        let alias = temp.path().join("alias.reml");
        std::os::unix::fs::symlink(&file, &alias).unwrap();
        assert!(paths_match(&file, &alias));
        fs::remove_file(&file).unwrap();
        assert!(paths_match(&alias, &alias));
        assert!(!paths_match(&file, &alias));
    }
}
