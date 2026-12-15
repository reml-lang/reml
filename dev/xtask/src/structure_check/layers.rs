//! 既定の機能で組み立てた実際の依存を検査する。開発依存を経由するテストは別に扱う。
use std::{collections::BTreeSet, error::Error, path::Path, process::Command};

const EXECUTION: &[&str] = &[
    "reml_runtime",
    "reml_runtime_ffi",
    "reml_interpreter",
    "reml-llvm-backend",
    "reml_execution",
    "reml_driver",
    "reml_frontend",
    "reml",
];

fn validate(root: &str, tree: &str) -> Result<(), String> {
    let packages: BTreeSet<_> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    if !packages.contains(root) {
        return Err(format!("{root} の依存を取得できませんでした"));
    }
    let upper: &[&str] = match root {
        "reml_syntax" => &["reml_analysis", "reml_fmt", "reml_lsp"],
        "reml_analysis" => &["reml_fmt", "reml_lsp"],
        "reml_fmt" => &["reml_lsp"],
        "reml_lsp" => &[],
        _ => return Err(format!("未登録の依存検査対象 {root}")),
    };
    let forbidden = EXECUTION
        .iter()
        .chain(upper)
        .copied()
        .filter(|name| packages.contains(name))
        .collect::<Vec<_>>();
    if forbidden.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{root} が禁止されたクレートに依存しています。{}",
            forbidden.join(", ")
        ))
    }
}

pub(super) fn check(repository: &Path) -> Result<(), Box<dyn Error>> {
    for (directory, package) in [
        ("compiler/syntax", "reml_syntax"),
        ("compiler/analysis", "reml_analysis"),
        ("tools/fmt", "reml_fmt"),
        ("tools/lsp", "reml_lsp"),
    ] {
        let output = Command::new("cargo")
            .current_dir(repository.join(directory))
            .args([
                "tree",
                "--locked",
                "--package",
                package,
                "--edges",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ])
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "{package} の依存検査に失敗しました。{}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        validate(package, std::str::from_utf8(&output.stdout)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 構文解析への実行系やツールの間接依存を拒否する() {
        let base = "reml_syntax v0.0.0\nreml_runtime_core v0.1.0\n";
        assert!(validate("reml_syntax", base).is_ok());
        for package in EXECUTION
            .iter()
            .copied()
            .chain(["reml_lsp", "reml_fmt", "reml_analysis"])
        {
            let tree = format!("{base}{package} v0.1.0 (*)\n");
            assert!(validate("reml_syntax", &tree)
                .unwrap_err()
                .contains(package));
        }
    }

    #[test]
    fn 補完から整形への依存は許し逆方向と空の検査は拒否する() {
        let tree = "reml_lsp v0.0.0\nreml_fmt v0.0.0";
        assert!(validate("reml_lsp", tree).is_ok());
        assert!(validate("reml_fmt", tree).is_err());
        assert!(validate("reml_analysis", "").is_err());
    }
}
