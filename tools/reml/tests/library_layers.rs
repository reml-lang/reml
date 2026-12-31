//! 標準ライブラリの層の名前を、起点、変数、自分のパッケージのモジュールとして使い分けられることを確かめる。

use std::path::Path;
use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("run")
        .args(arguments)
        .output()
        .expect("Reml のプログラムを実行する")
}

#[test]
fn package_modules_named_after_layers_stay_separate_from_the_libraries() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library_layers");
    for engine in ["mir", "aot"] {
        let output = run(&["--engine", engine, project.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(
            output.stdout, b"42\nempty\n4 10 10\n7\n",
            "{engine}: {output:?}"
        );
    }
}

#[test]
fn moved_modules_are_rejected_with_their_new_names() {
    const OLD: &str = "std.interop.c.pointer";
    let main = "fn main() -> int = 0";
    for (source, new) in [
        (format!("use {OLD} as C\n{main}"), "base.intrinsics"),
        (format!("use {OLD}\n{main}"), "base.intrinsics"),
        (
            format!("use {OLD}.{{null, hold}}\n{main}"),
            "base.intrinsics",
        ),
        (
            format!("use std.interop.c.{{pointer as C}}\n{main}"),
            "base.intrinsics",
        ),
        (format!("use {OLD}.Held\n{main}"), "base.intrinsics.Held"),
        (
            format!("fn f(a: CPtr<{OLD}.Held<int>>) -> int = 0\n{main}"),
            "base.intrinsics.Held",
        ),
        (
            "fn main() -> int = { let _ = std.interop.c.pointer.is_null(None); 0 }".into(),
            "base.intrinsics",
        ),
    ] {
        let output = run(&["--engine", "mir", "-c", &source]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{source}");
        assert!(
            stderr.contains("language.module.moved") && stderr.contains(&format!("`{new}`")),
            "{source}: {stderr}"
        );
    }
}
