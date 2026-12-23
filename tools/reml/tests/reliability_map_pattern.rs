use std::path::{Path, PathBuf};
use std::process::Command;

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn map_persistence_and_nested_option_tuple_match_on_mir_and_aot() {
    let repository = repository_root();

    for fixture in [
        "map/map_only.reml",
        "map/map_separate.reml",
        "pattern/option_tuple.reml",
    ] {
        let source = repository
            .join("tools/reml/tests/fixtures/reliability")
            .join(fixture);
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug"])
                .arg(&source)
                .output()
                .expect("run reliability fixture");
            assert_eq!(
                output.status.code(),
                Some(0),
                "fixture={fixture} engine={engine} stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn regex_pattern_matches_the_entire_string() {
    let source = r#"
fn classify(text: string) -> int {
  match text with
  | r"a+" as _matched -> 42
  | _ -> 0
}

fn main() -> int {
  classify("aaa") + classify("baaa") + classify("aaab") + classify("a+")
}
"#;
    let mut engines = vec!["mir"];
    if cfg!(target_os = "macos") {
        engines.push("aot");
    }
    if cfg!(all(target_os = "macos", feature = "orc-jit")) {
        engines.push("llvm_jit");
    }
    for engine in engines {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
        command.args(["run", "--engine", engine, "-c", source]);
        if engine == "llvm_jit" {
            command.args(["--capability", "jit"]);
        }
        let output = command.output().expect("run regex pattern");
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn both_match_forms_evaluate_the_target_once_on_mir_and_aot() {
    let setup = r#"
fn target() -> int {
  let _ = std.io.println("target")
  42
}

fn main() -> int =
  match target()
"#;
    let arms = r#"
  | n when n < 0 -> {
      let _ = std.io.println("unselected")
      0
    }
  | n when n > 40 -> {
      let _ = std.io.println("selected")
      n
    }
  | _ -> 1
"#;
    for (open, close) in [("with", ""), ("{", "  }")] {
        let source = format!("{} {open}{arms}{close}", setup.trim_end());
        for engine in ["mir", "aot"] {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "-c", &source])
                .output()
                .expect("run match");
            assert_eq!(
                output.status.code(),
                Some(42),
                "engine={engine} open={open} stderr={}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(output.stdout, b"target\nselected\n", "{engine} {open}");
        }
    }
}
