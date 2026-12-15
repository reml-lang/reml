//! IDEのテスト実行を公開CLIへ委譲する。

use super::{resolve_reml_invocation, resolve_working_directory, validate_target_file_path};
use reml_contracts::testing::summary::{read_test_run, TestRunSummary};
use std::path::Path;
use std::process::Command;

pub(crate) fn run_tests(
    target_path: &str,
    working_directory: Option<&str>,
    compat_main: bool,
    test_id: Option<&str>,
) -> Result<TestRunSummary, String> {
    let target = validate_target_file_path(target_path)?;
    let directory = working_directory
        .map(|directory| Path::new(directory).canonicalize())
        .transpose()
        .map_err(|error| format!("テストの作業ディレクトリを開けません: {error}"))?
        .unwrap_or_else(|| resolve_working_directory(&target));
    let invocation = resolve_reml_invocation()?;
    let mut command = Command::new(invocation.program);
    command
        .args(invocation.args)
        .args(["test", "--engine", "mir", "--report", "json"])
        .current_dir(directory);
    if compat_main {
        command.arg("--compat-main");
    }
    if let Some(test_id) = test_id {
        command.args(["--id", test_id]);
    }
    let output = command
        .arg(target)
        .output()
        .map_err(|error| format!("テストCLIを起動できません: {error}"))?;
    let stdout = std::str::from_utf8(&output.stdout).map_err(|error| error.to_string())?;
    read_test_run(stdout, output.status.code()).map_err(|error| {
        format!(
            "{error} (exit={:?})\n{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
    })
}
