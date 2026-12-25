//! 統合試験は `tests/groups/` のファイルから読み込む。書き忘れると実行されないので、ここで確かめる。
use std::{fs, path::Path};

#[test]
fn すべての試験ファイルが登録されている() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut registered = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    for entry in fs::read_dir(root.join("tests/groups")).unwrap() {
        registered += &fs::read_to_string(entry.unwrap().path()).unwrap();
    }
    let missing: Vec<_> = fs::read_dir(root.join("tests"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".rs"))
        .filter(|name| !registered.contains(&format!("/{name}\"")))
        .collect();
    assert!(
        missing.is_empty(),
        "tests/groups/ に追加してください: {missing:?}"
    );
}
