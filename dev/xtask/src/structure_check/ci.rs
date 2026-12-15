//! ローカル検査と CI が直接指定する統合試験名を Cargo の登録と照合する。
//! パスの存在だけでは、試験の移管後に古い --test が残っても分からない。
use std::{collections::BTreeMap, error::Error, fs, path::Path};

fn selections(line: &str) -> Option<(&str, Vec<&str>)> {
    let (_, args) = line.split_once("cargo test ")?;
    let args: Vec<_> = args.split_whitespace().take_while(|s| *s != "--").collect();
    let value = |key| args.windows(2).find(|p| p[0] == key).map(|p| p[1]);
    let manifest = value("--manifest-path")?;
    let tests: Vec<_> = args
        .windows(2)
        .filter(|p| p[0] == "--test")
        .map(|p| p[1])
        .filter(|name| {
            name.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
        .collect();
    (!tests.is_empty() && !manifest.contains('$')).then_some((manifest, tests))
}

fn registered(root: &Path, manifest: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let file = root.join(manifest).canonicalize()?;
    let metadata = super::cargo_metadata(root, manifest)?;
    let package = metadata
        .packages
        .into_iter()
        .find(|p| p.manifest_path.canonicalize().as_ref().ok() == Some(&file))
        .ok_or_else(|| format!("パッケージを確認できません。{manifest}"))?;
    Ok(package
        .targets
        .into_iter()
        .filter(|t| t.kind.iter().any(|k| k == "test"))
        .map(|t| t.name)
        .collect())
}

pub(super) fn check(root: &Path) -> Result<(), Box<dyn Error>> {
    let mut targets = BTreeMap::new();
    let mut scripts = Vec::new();
    for (dir, extensions) in [
        (".github/workflows", &["yml", "yaml"][..]),
        ("dev/ci", &["sh"][..]),
    ] {
        for entry in fs::read_dir(root.join(dir))? {
            let file = entry?.path();
            if file
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| extensions.contains(&ext))
            {
                scripts.push(file);
            }
        }
    }
    for file in scripts {
        for (line, source) in fs::read_to_string(&file)?.lines().enumerate() {
            if source.trim_start().starts_with('#') {
                continue;
            }
            let Some((manifest, names)) = selections(source) else {
                continue;
            };
            if !targets.contains_key(manifest) {
                targets.insert(manifest.to_owned(), registered(root, manifest)?);
            }
            for name in names {
                if !targets[manifest].iter().any(|t| t == name) {
                    return Err(format!(
                        "{} の {} 行目で指定した試験 {name} は {manifest} にありません",
                        file.display(),
                        line + 1
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 移管前の試験名が残るワークフローを拒否する() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join(".github/workflows")).unwrap();
        fs::create_dir_all(root.join("tests")).unwrap();
        fs::create_dir_all(root.join("dev/ci")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\n[package]\nname='sample'\nversion='0.1.0'\nedition='2021'\n",
        )
        .unwrap();
        fs::write(root.join("tests/current.rs"), "#[test] fn check() {}").unwrap();
        let file = root.join(".github/workflows/ci.yml");
        let run = "run: cargo test --manifest-path Cargo.toml --test current";
        fs::write(&file, run).unwrap();
        check(root).unwrap();
        let local = root.join("dev/ci/check-local.sh");
        fs::write(
            &local,
            "cargo test --manifest-path Cargo.toml --test removed",
        )
        .unwrap();
        assert!(check(root).unwrap_err().to_string().contains("removed"));
        fs::write(
            local,
            "cargo test --manifest-path Cargo.toml --test current",
        )
        .unwrap();
        fs::write(file, format!("{run} --test retired")).unwrap();
        assert!(check(root).unwrap_err().to_string().contains("retired"));
    }

    #[test]
    fn 統合試験だけを複数読み取り試験側の引数を含めない() {
        assert_eq!(selections("run: cargo test --locked --manifest-path a/Cargo.toml --test foo --test bar -- --test baz"),
            Some(("a/Cargo.toml", vec!["foo", "bar"])));
        assert!(selections("cargo test --manifest-path a/Cargo.toml --tests").is_none());
        assert!(
            selections("cargo test --manifest-path a/Cargo.toml --test ${{ matrix.name }}")
                .is_none()
        );
    }
}
