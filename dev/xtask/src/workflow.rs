//! 日常の検査と CI の共通入口。分野別の判定はそれぞれの担当に委ねる。
use std::{
    env,
    error::Error,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn invoke(id: &str, command: &mut Command) -> Result<()> {
    eprintln!("[{id}] {command:?}");
    let status = command
        .status()
        .map_err(|err| format!("{id} に必要なコマンドを起動できません。{err}"))?;
    if !status.success() {
        return Err(format!("{id} が失敗しました。{status}").into());
    }
    Ok(())
}

fn node(root: &Path, script: &str, args: &[&str]) -> Result<()> {
    invoke(
        script,
        Command::new("node")
            .current_dir(root)
            .arg(script)
            .args(args),
    )
}

fn check_count(id: &str, report: &str) -> Result<()> {
    let passed: usize = report
        .lines()
        .filter_map(|line| line.strip_prefix("test result: ok. "))
        .filter_map(|rest| rest.split_whitespace().next()?.parse::<usize>().ok())
        .sum();
    if passed == 0 {
        return Err(format!("{id} の実行件数が 0 です。試験名と対象を確認してください").into());
    }
    eprintln!("[{id}] {passed} 件成功");
    Ok(())
}

fn cargo_test(root: &Path, id: &str, args: &[&str]) -> Result<()> {
    eprintln!("[{id}] cargo test --locked {}", args.join(" "));
    let mut child = Command::new("cargo")
        .args(["test", "--locked"])
        .args(args)
        .current_dir(root)
        .stdout(Stdio::piped())
        .env("CARGO_TERM_COLOR", "never")
        .spawn()?;
    // 長い試験も進捗を表示し、集計に必要な行だけを保存する。
    let mut summary = String::new();
    let stream = child.stdout.take().expect("標準出力はパイプに接続済み");
    let mut out = io::stdout().lock();
    let result = BufReader::new(stream).split(b'\n').try_for_each(|line| {
        let line = line?;
        out.write_all(&line)?;
        out.write_all(b"\n")?;
        if line.starts_with(b"test result: ") {
            summary.push_str(&String::from_utf8_lossy(&line));
            summary.push('\n');
        }
        Ok::<_, io::Error>(())
    });
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err(format!("{id} が失敗しました。{status}").into());
    }
    check_count(id, &summary)
}

fn basic_docs(root: &Path) -> Result<()> {
    node(
        root,
        "dev/scripts/docs_link_integrity/check.mjs",
        &["--check"],
    )?;
    node(root, "dev/scripts/repository_hygiene/check.mjs", &[])?;
    node(root, "dev/scripts/spec_audit/audit.mjs", &["--check"])?;
    node(root, "dev/scripts/examples_audit/audit.mjs", &["--check"])?;
    node(
        root,
        "dev/scripts/examples_audit/docs_examples.mjs",
        &["--check"],
    )?;
    node(
        root,
        "dev/scripts/examples_audit/site_examples.mjs",
        &["--check", "--no-run"],
    )?;
    node(root, "dev/book_examples/check.mjs", &["--sync-only"])?;
    invoke(
        "適合例の索引",
        Command::new("python3")
            .current_dir(root)
            .args(["dev/examples/check_conformance.py", "--check-index"]),
    )
}

pub(crate) fn binary(root: &Path, variable: &str, owner: &str, name: &str) -> Result<PathBuf> {
    let path = env::var_os(variable).map(PathBuf::from).unwrap_or_else(|| {
        let dir = env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join(owner).join("target"));
        dir.join("debug")
            .join(format!("{name}{}", env::consts::EXE_SUFFIX))
    });
    if !path.is_file() {
        return Err(format!("必須の {name} がありません。{variable} を指定するか cargo build --locked --manifest-path {owner}/Cargo.toml --bin {name} を実行してください。対象 {}", path.display()).into());
    }
    Ok(path.canonicalize()?)
}

fn parse(root: &Path) -> Result<()> {
    crate::parse_evidence::run(&["check".into()])?;
    cargo_test(
        root,
        "std.parse/計画",
        &["--manifest-path", "libraries/std/parse/plan/Cargo.toml"],
    )?;
    cargo_test(
        root,
        "std.parse/契約",
        &[
            "-p",
            "reml_contracts",
            "--lib",
            "--",
            "std_parse_availability",
        ],
    )?;
    cargo_test(
        root,
        "std.parse/補完",
        &[
            "--manifest-path",
            "tools/lsp/Cargo.toml",
            "--lib",
            "--",
            "std_parse_completion_and_hover_expose_generated_availability",
        ],
    )?;
    cargo_test(
        root,
        "std.parse/型検査",
        &[
            "--manifest-path",
            "compiler/frontend/Cargo.toml",
            "--test",
            "typeck_portable",
            "--",
            "typeck_p50_parse_portable_boundaries::parse_test_only_slice_16",
        ],
    )?;
    match env::var("REML_PARSE_RUNTIME").as_deref() {
        Ok("1") => cargo_test(
            root,
            "std.parse/実行時の全試験",
            &[
                "--manifest-path",
                "runtime/Cargo.toml",
                "--lib",
                "--",
                "parse::",
            ],
        ),
        Err(env::VarError::NotPresent) | Ok("0") => {
            eprintln!(
                "任意のランタイム全試験は省略しました。REML_PARSE_RUNTIME=1 で追加できます。"
            );
            Ok(())
        }
        _ => Err("REML_PARSE_RUNTIME は 0 または 1 を指定してください".into()),
    }
}

fn spec(root: &Path, area: &str) -> Result<()> {
    if area.is_empty()
        || !area
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c == b'-' || c.is_ascii_digit())
        || (area != "effects" && !root.join("spec").join(area).join("cases").is_dir())
    {
        return Err(format!("未登録の仕様分野です。spec/{area}").into());
    }
    let mut command = Command::new("python3");
    command
        .current_dir(root)
        .args(["dev/examples/check_conformance.py", "--area", area]);
    let frontend = binary(root, "REML_FRONTEND", "compiler/frontend", "reml_frontend")?;
    command.arg("--frontend").arg(frontend);
    let cli = binary(root, "REML_CLI", "tools/reml", "reml")?;
    invoke(&format!("spec/{area}"), command.arg("--reml").arg(cli))
}

fn docs(root: &Path, action: &str) -> Result<()> {
    match action {
        "check" => {
            basic_docs(root)?;
            invoke(
                "文書検査の回帰試験",
                Command::new("node").current_dir(root).args([
                    "--test",
                    "dev/scripts/tests/spec_audit.test.mjs",
                    "dev/scripts/tests/document_cases.test.mjs",
                    "dev/scripts/tests/docs_link_integrity.test.mjs",
                    "dev/scripts/tests/repository_hygiene.test.mjs",
                    "dev/scripts/tests/fixture_paths.test.mjs",
                ]),
            )?;
            invoke(
                "適合例検査の回帰試験",
                Command::new("python3").current_dir(root).args([
                    "-B",
                    "-m",
                    "unittest",
                    "discover",
                    "-s",
                    "dev/examples",
                    "-p",
                    "test_check_conformance.py",
                ]),
            )?;
            node(root, "dev/books/check.mjs", &[])
        }
        "build" => invoke(
            "公式サイト",
            Command::new(if cfg!(windows) { "npm.cmd" } else { "npm" })
                .current_dir(root.join("docs/site/generator"))
                .args(["run", "build"])
                .env("ASTRO_TELEMETRY_DISABLED", "1"),
        ),
        "test" => {
            let cli = binary(root, "REML_CLI", "tools/reml", "reml")?;
            for script in [
                "dev/scripts/examples_audit/site_examples.mjs",
                "dev/book_examples/check.mjs",
            ] {
                invoke(
                    script,
                    Command::new("node")
                        .current_dir(root)
                        .args([script, "--check", "--reml-bin"])
                        .arg(&cli),
                )?;
            }
            Ok(())
        }
        _ => Err(format!("未知の文書操作です。{action}").into()),
    }
}

pub(super) fn run(root: &Path, action: &str, args: &[String]) -> Result<()> {
    match (action, args) {
        ("check", []) => {
            crate::local_info::run(root)?;
            crate::structure_check::run()?;
            basic_docs(root)?;
            cargo_test(root, "既定の試験", &[])
        }
        ("docs", [operation]) => docs(root, operation),
        ("test", [mode, rest @ ..]) if matches!(mode.as_str(), "changed" | "all") => {
            crate::test_selection::run(root, mode, rest)
        }
        ("test", [target]) => match target.as_str() {
            "libraries/std/parse" => parse(root),
            "tests/parity" => crate::parity::run(root),
            "tests/compatibility/documents" => node(
                root,
                "dev/scripts/examples_audit/document_cases.mjs",
                &["compatibility"],
            ),
            "compiler/frontend/tests/regression/documents" => node(
                root,
                "dev/scripts/examples_audit/document_cases.mjs",
                &["regression"],
            ),
            "tools/fmt" | "tools/lsp" | "compiler/analysis" => cargo_test(
                root,
                target,
                &["--manifest-path", &format!("{target}/Cargo.toml")],
            ),
            _ if target.starts_with("spec/") => spec(root, &target[5..]),
            _ => Err(format!("未知の試験対象です。{target}").into()),
        },
        ("distribution", [verb]) if verb == "check" => crate::distribution::run(root),
        _ => Err(format!(
            "操作または引数を確認してください。{action} {}",
            args.join(" ")
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 未登録の対象や余分な引数は実行しない() {
        let root = Path::new(".");
        for target in [
            "spec/",
            "spec/../",
            "spec/unknown",
            "tools/none",
            "tests/parity/missing",
        ] {
            assert!(run(root, "test", &[target.into()]).is_err());
        }
        assert!(run(root, "check", &["余分".into()]).is_err());
        assert!(run(root, "docs", &["unknown".into()]).is_err());
    }
    #[test]
    fn 全試験が除外された対象を成功扱いしない() {
        assert!(check_count("空", "test result: ok. 0 passed; 0 failed; 2 ignored;").is_err());
        assert!(check_count("空", "").is_err());
        assert!(check_count(
            "実行",
            "test result: ok. 0 passed; 0 failed;\ntest result: ok. 2 passed; 0 failed;"
        )
        .is_ok());
    }
}
