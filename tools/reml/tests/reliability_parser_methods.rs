use std::path::{Path, PathBuf};
use std::process::Command;

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn parser_method_syntax_matches_on_mir_and_aot() {
    let source =
        repository_root().join("tools/reml/tests/fixtures/reliability/parser/method_syntax.reml");
    let expected = concat!(
        "many: ok\n",
        "many1: ng\n",
        "opt: ok\n",
        "repeat: ok\n",
        "sep_by: ok\n",
        "sep_by1: ng\n",
        "many_till: ok\n",
        "between: ng\n",
        "preceded: ok\n",
        "terminated: ok\n",
        "delimited: ng\n",
        "cut: ok\n",
        "attempt: ok\n",
        "lookahead: ok\n",
        "not_followed_by: ok\n",
        "a\n",
        "a\n",
        "a\n",
        "3\n",
    );
    assert_stdout_on_mir_and_aot(&source, expected);
}

#[test]
fn parsing_examples_using_many_match_on_mir_and_aot() {
    for name in ["settings_file", "template_expansion"] {
        let example = repository_root().join("docs/examples/parsing").join(name);
        let expected =
            std::fs::read_to_string(example.join("expected.stdout")).expect("read expected.stdout");
        assert_stdout_on_mir_and_aot(&example.join("main.reml"), &expected);
    }
}

fn assert_stdout_on_mir_and_aot(source: &Path, expected: &str) {
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(repository_root())
            .args(["run", "--engine", engine])
            .arg(source)
            .output()
            .expect("run parser method program");
        assert_eq!(
            output.status.code(),
            Some(0),
            "{} engine={engine} stderr={}",
            source.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{} engine={engine}",
            source.display()
        );
    }
}
