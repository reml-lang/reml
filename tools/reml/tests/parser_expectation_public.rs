#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::{fs, path::Path, process::Command};

#[test]
fn parser_expectations_and_read_only_references_agree_in_mir_and_native() {
    let temporary = tempfile::tempdir().unwrap();
    // 保存領域はリンクを含むパスを拒否する。macOS の既定の一時領域 `/var` はリンクなので、先に解決する。
    let root = temporary.path().canonicalize().unwrap().join("fixtures");
    fs::create_dir(&root).unwrap();
    let files: &[(&str, &[u8])] = &[
        ("parser.input", b"fixture input"),
        ("expected.ast", b"\"actual\""),
        ("different.ast", b"\"different\""),
        (
            "parser.error",
            b"{\n  \"diagnostics\": [],\n  \"scenario\": \"parser.input\",\n  \"schema_version\": \"3.0.0-alpha\"\n}",
        ),
        ("expected.snap", b"actual\n"),
        ("different.snap", b"different\n"),
    ];
    for (name, bytes) in files {
        fs::write(root.join(name), bytes).unwrap();
    }
    for name in ["invalid.ast", "invalid.snap"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    fs::write(temporary.path().join("outside.ast"), b"outside").unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parser-expectation-reference.reml");
    let check_reference_tree = || {
        for (name, original) in files {
            assert_eq!(&fs::read(root.join(name)).unwrap(), original, "{name}");
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), files.len() + 2);
        assert!(root.join("invalid.ast").is_dir());
        assert!(root.join("invalid.snap").is_dir());
        assert_eq!(
            fs::read(temporary.path().join("outside.ast")).unwrap(),
            b"outside"
        );
    };
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--env"])
            .arg(format!("REML_TEST_FIXTURE_ROOT={}", root.display()))
            .arg("--env")
            .arg(format!("REML_SNAPSHOT_ROOT={}", root.display()))
            .env("REML_TEST_FIXTURE_ROOT", &root)
            .env("REML_SNAPSHOT_ROOT", &root)
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{engine}: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_reference_tree();
    }
}
