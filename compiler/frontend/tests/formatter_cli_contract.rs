use std::io::Write;
use std::process::{Command, Stdio};

fn formatter(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .arg("--format-document")
        .args(args)
        .env("REML_CLI_SUBSYSTEM_PROTOCOL", "reml.cli-subsystem/1")
        .output()
        .expect("run formatter protocol")
}

#[test]
fn check_does_not_write_and_format_is_idempotent() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("sample.reml");
    let original = "module Demo  \r\n// retained\t\r\n";
    std::fs::write(&path, original).expect("write source");

    let check = formatter(&["--check", path.to_str().expect("UTF-8 path")]);
    assert_eq!(check.status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(&path).expect("unchanged"), original);

    let format = formatter(&[path.to_str().expect("UTF-8 path")]);
    assert_eq!(format.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(&path).expect("formatted"),
        "module Demo\n// retained\n"
    );

    let second = formatter(&["--check", path.to_str().expect("UTF-8 path")]);
    assert_eq!(second.status.code(), Some(0));
}

#[test]
fn formats_postfix_and_bracketed_array_types_without_rewriting_their_form() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("array.reml");
    std::fs::write(
        &path,
        "fn grid(rows: u16 [ 3 ] [ 4 ]) -> [[u16;4];3] = rows\n",
    )
    .expect("write source");
    let path = path.to_str().expect("UTF-8 path");
    let format = formatter(&[path]);
    assert_eq!(format.status.code(), Some(0), "{format:?}");
    assert_eq!(
        std::fs::read_to_string(path).expect("formatted"),
        "fn grid(rows: u16[3][4]) -> [[u16; 4]; 3] = rows\n",
    );
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}

#[test]
fn formats_contextual_variants_without_joining_the_leading_dot_to_the_previous_token() {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    let path = directory.path().join("variant.reml");
    std::fs::write(
        &path,
        "type Tree = | Empty | Node { child: Tree }\n\
         fn tree() -> Tree =  .Node { child:  .Empty }\n\
         fn size(t: Tree) -> int = match t with |  .Empty -> 0 | Tree.Node { child } -> 1\n",
    )
    .unwrap();
    let path = path.to_str().unwrap();
    let result = formatter(&[path]);
    assert_eq!(result.status.code(), Some(0), "{result:?}");
    let formatted = std::fs::read_to_string(path).unwrap();
    assert!(formatted.contains("= .Node { child: .Empty }"), "{formatted}");
    assert!(formatted.contains("| .Empty -> 0"), "{formatted}");
    assert!(formatted.contains("Tree.Node { child }"), "{formatted}");
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}

#[test]
fn formats_slice_types_without_rewriting_their_form() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("slice.reml");
    std::fs::write(
        &path,
        "fn count(a: &int [ ], b: &[ int ]) -> int = len(a) + len(b)\n\
         fn count_mut(a: &write int [ ], b: &write [ int ]) -> int = len(a) + len(b)\n\
         fn rows(a: &int [ ] [ 3 ], b: &[ int [ 3 ] ]) -> int = len(a) + len(b)\n",
    )
    .expect("write source");
    let path = path.to_str().expect("UTF-8 path");
    let format = formatter(&[path]);
    assert_eq!(format.status.code(), Some(0), "{format:?}");
    assert_eq!(
        std::fs::read_to_string(path).expect("formatted"),
        "fn count(a: &int[], b: &[int]) -> int = len(a) + len(b)\n\
         fn count_mut(a: &write int[], b: &write [int]) -> int = len(a) + len(b)\n\
         fn rows(a: &int[][3], b: &[int[3]]) -> int = len(a) + len(b)\n",
    );
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}

#[test]
fn formats_write_borrows_and_effects_without_merging_the_modifier_into_the_type() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("write.reml");
    std::fs::write(
        &path,
        "type alias write = int\n\
         fn formats(a: &write  [ int ], b: &write  ( int ), c: &write[3]) -> Unit !{ write } {}\n",
    )
    .expect("write source");
    let path = path.to_str().expect("UTF-8 path");
    let format = formatter(&[path]);
    assert_eq!(format.status.code(), Some(0), "{format:?}");
    let formatted = std::fs::read_to_string(path).expect("formatted");
    assert!(
        formatted.contains("fn formats(a: &write [int], b: &write (int), c: &write[3])"),
        "{formatted}"
    );
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}

#[test]
fn formats_do_loop_bodies_and_preserves_loop_expressions() {
    let directory = tempfile::tempdir().expect("整形の試験領域");
    let path = directory.path().join("loops.reml");
    std::fs::write(
        &path,
        "fn run() {\n\
         for n in [1]do(print(\"{n}\"))\n\
         while false do break\n\
         while let Some(x) = next()do x = x+1\n\
         loop break 42\n}\n",
    )
    .expect("整形の試験入力を書き込む");
    let path = path.to_str().unwrap();
    let formatted = formatter(&[path]);
    assert_eq!(formatted.status.code(), Some(0), "{formatted:?}");
    let source = std::fs::read_to_string(path).unwrap();
    assert!(source.contains("for n in [1] do (print(\"{n}\"))"), "{source}");
    assert!(source.contains("while false do break"), "{source}");
    assert!(
        source.contains("while let Some(x) = next() do x = x + 1"),
        "{source}"
    );
    assert!(source.contains("loop break 42"), "{source}");
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}

#[test]
fn formats_resizable_type_and_literal_markers_idempotently() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("buffer.reml");
    std::fs::write(
        &path,
        "fn make() -> int [ * ] = [1,2,*]\nfn empty() -> int[*] = [ * ]\n",
    )
    .expect("write source");
    let path = path.to_str().expect("UTF-8 path");
    let format = formatter(&[path]);
    assert_eq!(format.status.code(), Some(0), "{format:?}");
    assert_eq!(
        std::fs::read_to_string(path).expect("formatted"),
        "fn make() -> int[*] = [1, 2, *]\nfn empty() -> int[*] = [*]\n",
    );
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}

#[test]
fn stdin_formats_without_filesystem_side_effects() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(["--format-document", "--stdin"])
        .env("REML_CLI_SUBSYSTEM_PROTOCOL", "reml.cli-subsystem/1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn formatter");
    child
        .stdin
        .take()
        .expect("stdin pipe")
        .write_all(b"module Demo  \n# comment\t\n")
        .expect("write source");
    let output = child.wait_with_output().expect("formatter output");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"module Demo\n# comment\n");
}

#[test]
fn selected_slice_emits_versioned_semantic_report_and_is_idempotent() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("selected.reml");
    std::fs::write(
        &path,
        "module Format.Selected\nfn main() -> int {\n  let values=[1,2,3]\n  values[0]+2\n}\n",
    )
    .expect("write source");

    let formatted = formatter(&["--report", "json", path.to_str().expect("UTF-8 path")]);
    assert_eq!(formatted.status.code(), Some(0));
    let report: serde_json::Value =
        serde_json::from_slice(&formatted.stdout).expect("formatter JSON report");
    assert_eq!(report["schema_version"], "reml.formatter/1");
    assert_eq!(report["profile_id"], "reml.canonical");
    assert_eq!(report["profile_version"], 3);
    assert_eq!(report["files"][0]["mode"], "canonical");
    assert_eq!(report["files"][0]["semantic_preserved"], true);
    assert_eq!(report["files"][0]["changed"], true);
    assert_eq!(
        std::fs::read_to_string(&path).expect("formatted source"),
        "module Format.Selected\nfn main() -> int {\n  let values = [1, 2, 3]\n  values[0] + 2\n}\n"
    );

    let second = formatter(&[
        "--check",
        "--report",
        "json",
        path.to_str().expect("UTF-8 path"),
    ]);
    assert_eq!(second.status.code(), Some(0));
    let report: serde_json::Value =
        serde_json::from_slice(&second.stdout).expect("second JSON report");
    assert_eq!(report["files"][0]["changed"], false);
    assert_eq!(report["files"][0]["mode"], "unchanged");
}

#[test]
fn canonical_check_preserves_unknown_type_names_and_reports_syntax_failure() {
    let directory = tempfile::tempdir().expect("作業ディレクトリ");
    let path = directory.path().join("source.reml");
    for (source, code, mode, preserved) in [
        (
            "fn offset(value: isize) -> isize = value\n",
            0,
            "unchanged",
            true,
        ),
        ("fn broken( {\n", 1, "failed", false),
    ] {
        std::fs::write(&path, source).expect("検査用ソース");
        let checked = formatter(&[
            "--check",
            "--profile",
            "canonical",
            "--report",
            "json",
            path.to_str().expect("UTF-8 のパス"),
        ]);
        assert_eq!(checked.status.code(), Some(code));
        let report: serde_json::Value =
            serde_json::from_slice(&checked.stdout).expect("整形結果の JSON");
        let file = &report["files"][0];
        assert_eq!(file["mode"], mode);
        assert_eq!(file["semantic_preserved"], preserved);
        assert_eq!(file["changed"], false);
        assert_eq!(
            String::from_utf8_lossy(&checked.stderr).contains("cannot be proven canonical"),
            !preserved
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
    }
}

#[test]
fn canonical_check_rejects_manual_migration_as_fail_visible() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("manual.reml");
    std::fs::write(&path, "fn offset(value: isize) -> isize = value\n").expect("write source");

    let checked = formatter(&[
        "--check",
        "--profile",
        "canonical",
        "--report",
        "json",
        path.to_str().expect("UTF-8 path"),
    ]);
    assert_eq!(checked.status.code(), Some(1));
    let report: serde_json::Value =
        serde_json::from_slice(&checked.stdout).expect("formatter JSON report");
    assert_eq!(report["files"][0]["mode"], "failed");
    assert_eq!(report["files"][0]["semantic_preserved"], false);
    assert!(String::from_utf8_lossy(&checked.stderr).contains("cannot be proven canonical"));
}

#[test]
fn formatter_preserves_at_sigil_and_rewrites_registry_safe_aliases() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(["--format-document", "--stdin"])
        .env("REML_CLI_SUBSYSTEM_PROTOCOL", "reml.cli-subsystem/1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn formatter");
    child
        .stdin
        .take()
        .expect("stdin pipe")
        .write_all(
            b"extern \"C\" {\n  @calling_convention(\"c\")  \n  @ownership(parameter: \"x\", mode: \"borrowed\", lifetime: \"call\")  \n  fn value(x: Ptr<int>) -> int;\n}\n",
        )
        .expect("write source");
    let output = child.wait_with_output().expect("formatter output");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        output.stdout,
        b"extern \"C\" {\n  @callconv(\"c\")\n  @ownership(parameter: \"x\", mode: \"borrowed\", lifetime: \"call\")\n  fn value(x: Ptr < int >) -> int;\n}\n"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("#["));
}

#[test]
fn formats_unsafe_scope_without_rewriting_its_form() {
    let directory = tempfile::tempdir().expect("temp directory");
    let path = directory.path().join("unsafe.reml");
    std::fs::write(
        &path,
        "unsafe fn read(node: CPtr<Node>) -> i32 = unsafe  node.value\n\
         fn apply(read: unsafe fn(i32) -> i32, n: i32) -> i32 =\n\
         unsafe { read(n) }\n",
    )
    .expect("write source");
    let path = path.to_str().unwrap();
    let result = formatter(&[path]);
    assert_eq!(result.status.code(), Some(0), "{result:?}");
    let formatted = std::fs::read_to_string(path).unwrap();
    assert!(formatted.contains("= unsafe node.value"), "{formatted}");
    assert!(formatted.contains("read: unsafe fn(i32) -> i32"), "{formatted}");
    assert!(formatted.contains("unsafe {"), "{formatted}");
    assert_eq!(formatter(&["--check", path]).status.code(), Some(0));
}
