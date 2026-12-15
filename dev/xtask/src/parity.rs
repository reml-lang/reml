//! 標準出力・終了値・診断を同じ入力で照合する。
use crate::distribution::Toolchain;
use serde::Deserialize;
use std::{collections::BTreeSet, env, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    source: String,
    status: i32,
    stdout: String,
    diagnostic: Option<String>,
    mir_rejection: Option<String>,
    #[serde(default)]
    jit: bool,
}

fn cases(bytes: &[u8]) -> Result<Vec<Case>> {
    let entries: Vec<Case> = serde_json::from_slice(bytes)?;
    let mut ids = BTreeSet::new();
    if entries.is_empty() {
        return Err("tests/parity の実行対象がありません".into());
    }
    for case in &entries {
        if case.id.is_empty() || !ids.insert(&case.id) {
            return Err(format!("tests/parity の ID が空または重複しています {}", case.id).into());
        }
    }
    Ok(entries)
}

fn check(
    tools: &Toolchain,
    directory: &Path,
    case: &Case,
    engine: &str,
    deny_jit: bool,
) -> Result<()> {
    let mut command = tools.command();
    command
        .current_dir(directory)
        .args(["run", "--engine", engine]);
    if engine == "llvm_jit" && !deny_jit {
        command.args(["--capability", "jit"]);
    }
    let output = command.arg("check.reml").output()?;
    let stdout = String::from_utf8(output.stdout)?.replace("\r\n", "\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let refusal = match engine {
        "mir" => case.mir_rejection.as_deref(),
        "llvm_jit" if deny_jit => Some("execution.capability.denied"),
        _ => None,
    };
    let (status, expected) = if refusal.is_some() {
        (1, "")
    } else {
        (case.status, case.stdout.as_str())
    };
    let diagnostic = refusal.or(case.diagnostic.as_deref());
    if output.status.code() != Some(status)
        || stdout != expected
        || diagnostic.is_some_and(|code| !stderr.contains(code))
    {
        return Err(format!(
            "{} {engine} 期待値 status={status} stdout={expected:?} 診断={diagnostic:?}、実測 {} stdout={stdout:?} stderr={stderr}",
            case.id, output.status
        ).into());
    }
    println!("{} {engine} {}", case.id, refusal.unwrap_or("共通結果"));
    Ok(())
}

pub fn run(repository: &Path) -> Result<()> {
    let tools = Toolchain::development(repository)?;
    let cases = cases(&fs::read(repository.join("tests/parity/propagation.json"))?)?;
    let jit = match env::var("REML_PARITY_JIT").as_deref() {
        Ok("1") => true,
        Ok("0") | Err(env::VarError::NotPresent) => false,
        _ => return Err("REML_PARITY_JIT は 0 または 1 を指定してください".into()),
    };
    if !jit {
        println!("任意試験 LLVM JIT を省略 (REML_PARITY_JIT=1 で ORC 構成を検査)");
    } else if !cases.iter().any(|case| case.jit) {
        return Err("LLVM JIT の比較対象がありません".into());
    }
    for case in cases {
        let directory = tempfile::tempdir()?;
        fs::copy(
            repository.join(&case.source),
            directory.path().join("check.reml"),
        )
        .map_err(|error| format!("{} {} {error}", case.id, case.source))?;
        check(&tools, directory.path(), &case, "mir", false)?;
        check(&tools, directory.path(), &case, "aot", false)?;
        if jit && case.jit {
            check(&tools, directory.path(), &case, "llvm_jit", true)?;
            check(&tools, directory.path(), &case, "llvm_jit", false)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_duplicate_case_ids_fail() {
        assert!(cases(b"[]").is_err());
        let case = r#"{"id":"x","source":"input","status":42,"stdout":""}"#;
        assert!(cases(format!("[{case},{case}]").as_bytes()).is_err());
        assert!(cases(format!("[{case}]").as_bytes()).is_ok());
    }
}
