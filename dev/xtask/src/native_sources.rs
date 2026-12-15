use serde::Deserialize;
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Source {
    Imported(Imported),
    Internal { internal: bool },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Imported {
    origin: String,
    revision: String,
    tree: String,
    license: String,
    local_tree: Option<String>,
    // 元のルート全体を持たない場合の取り込み時の部分ツリー。
    subset_tree: Option<String>,
}

impl Imported {
    fn directory(&self, name: &str) -> String {
        if self.subset_tree.is_some() {
            format!("libraries/native/overlays/{name}")
        } else {
            format!("libraries/native/libraries/{name}")
        }
    }

    fn baseline(&self) -> &str {
        self.subset_tree.as_deref().unwrap_or(&self.tree)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_and_partial_imports_use_different_baselines() {
        let base = r#"
            origin = "repo"
            license = "BSD-3-Clause"
            revision = "revision"
            tree = "whole"
        "#;
        let full: Imported = toml::from_str(base).unwrap();
        assert_eq!(
            full.directory("libexample"),
            "libraries/native/libraries/libexample"
        );
        assert_eq!(full.baseline(), "whole");
        let partial: Imported = toml::from_str(&format!(
            "{base}\nsubset_tree = \"part\"\nlocal_tree = \"changed\""
        ))
        .unwrap();
        assert_eq!(
            partial.directory("reskia"),
            "libraries/native/overlays/reskia"
        );
        assert_eq!(partial.baseline(), "part");
        assert_eq!(partial.tree, "whole");
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git").current_dir(dir).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "{}: {}",
            dir.display(),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output.stdout)
}

fn id(dir: &Path, object: &str) -> Result<String> {
    Ok(String::from_utf8(git(
        dir,
        &["rev-parse", "--verify", "--end-of-options", object],
    )?)?
    .trim()
    .to_owned())
}

fn check(root: &Path, sources: &BTreeMap<String, Source>, upstream: Option<&Path>) -> Result<()> {
    for folder in ["libraries/native/libraries", "libraries/native/overlays"] {
        for entry in fs::read_dir(root.join(folder))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let expected = match sources.get(name.to_string_lossy().as_ref()) {
                Some(Source::Imported(s)) if s.subset_tree.is_some() => "libraries/native/overlays",
                Some(_) => "libraries/native/libraries",
                None => "",
            };
            if expected != folder {
                return Err(format!("未登録のライブラリ {}", entry.path().display()).into());
            }
        }
    }
    for (name, source) in sources {
        let partial = matches!(source, Source::Imported(s) if s.subset_tree.is_some());
        if name.is_empty()
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || (!partial
                && (!name.starts_with("lib")
                    || !root
                        .join("libraries/native/libraries")
                        .join(name)
                        .join("CMakeLists.txt")
                        .is_file()))
        {
            return Err(format!("{name} の名前またはディレクトリが不正です").into());
        }
        let source = match source {
            Source::Internal { internal: true } => continue,
            Source::Internal { internal: false } => {
                return Err(format!("{name} の取り込み元が必要です").into())
            }
            Source::Imported(value) => value,
        };
        if source.origin.is_empty()
            || source.license.is_empty()
            || [
                source.tree.as_str(),
                source.revision.as_str(),
                source.baseline(),
            ]
            .iter()
            .any(|s| s.len() != 40 || !s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(format!("{name} の取り込み情報が不正です").into());
        }
        let path = source.directory(name);
        if !git(
            root,
            &[
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--",
                &path,
            ],
        )?
        .is_empty()
        {
            return Err(format!("{name} の欠落または未記録の変更があります").into());
        }
        let tree = id(root, &format!("HEAD:{path}"))?;
        if tree != source.local_tree.as_deref().unwrap_or(source.baseline()) {
            return Err(format!("{name} の登録ツリーと実体 {tree} が一致しません").into());
        }
        if source.local_tree.is_some()
            && !root
                .join(format!("libraries/native/sync/{name}.md"))
                .is_file()
        {
            return Err(format!("{name} の差分に反映台帳が必要です").into());
        }
        if let Some(parent) = upstream {
            let repo = parent.join(name);
            if id(&repo, &format!("{}^{{tree}}", source.revision))? != source.tree {
                return Err(format!("{name} の取り込み元と基準ツリーが一致しません").into());
            }
            if let Some(subset) = &source.subset_tree {
                // 元の実行属性と内容を含むレコードをパスごとに比較する。
                let original = git(&repo, &["ls-tree", "-r", "-z", &source.tree])?;
                let entries: std::collections::HashSet<_> = original.split(|b| *b == 0).collect();
                let copied = git(root, &["ls-tree", "-r", "-z", subset])?;
                if copied.is_empty() || !copied.split(|b| *b == 0).all(|row| entries.contains(row))
                {
                    return Err(
                        format!("{name} の部分取り込みに基準版と異なる項目があります").into(),
                    );
                }
            }
        }
        eprintln!("{name} {tree} {}", source.license);
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let sources: BTreeMap<String, Source> = toml::from_str(&fs::read_to_string(
        root.join("libraries/native/sources.toml"),
    )?)?;
    match args {
        [command] if command == "check" => check(&root, &sources, None),
        [command, dir] if command == "check" => check(&root, &sources, Some(Path::new(dir))),
        [command, name, base] if command == "patch" => {
            let Some(Source::Imported(source)) = sources.get(name) else {
                return Err("取り込み元のあるライブラリを指定してください".into());
            };
            check(&root, &sources, None)?;
            let path = source.directory(name);
            let commit = id(&root, &format!("{base}^{{commit}}"))?;
            // 登録時のコミットは libraries/ 新設より前のことがある。
            // どちらの配置でもライブラリのツリー自体を比較して移動を差分に含めない。
            let previous = path
                .strip_prefix("libraries/")
                .ok_or("取り込み先が不正です")?;
            let base_tree = id(&root, &format!("{commit}:{path}"))
                .or_else(|_| id(&root, &format!("{commit}:{previous}")))?;
            if base_tree != source.baseline() {
                return Err("指定コミットの内容が取り込み基準と異なります".into());
            }
            let head_tree = id(&root, &format!("HEAD:{path}"))?;
            let patch = git(
                &root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--binary",
                    &base_tree,
                    &head_tree,
                ],
            )?;
            io::stdout().write_all(&patch)?;
            Ok(())
        }
        _ => Err("native-sources の引数を確認してください".into()),
    }
}
