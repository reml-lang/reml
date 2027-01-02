use serde::Deserialize;
use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

const LIBRARIES: &str = "libraries/native/libraries";
const VENDOR: &str = "libraries/vendor";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Source {
    Imported(Imported),
    Internal { internal: bool },
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Imported {
    origin: String,
    // 共通リポジトリからディレクトリ全体を取り込む場合だけ指定する。
    path: Option<String>,
    revision: String,
    tree: String,
    license: String,
    local_tree: Option<String>,
    // 元のルート全体を持たない場合の取り込み時の部分ツリー。
    subset_tree: Option<String>,
    // 部分ツリーを使う `vendor` のモジュール。
    vendor: Option<String>,
}

impl Imported {
    fn directory(&self, name: &str) -> String {
        match &self.vendor {
            Some(module) => format!("{VENDOR}/{module}/{name}"),
            None => format!("{LIBRARIES}/{name}"),
        }
    }

    /// 取り込み元との差分を記録する台帳。
    fn ledger(&self, name: &str) -> String {
        match &self.vendor {
            Some(module) => format!("{VENDOR}/{module}/sync.md"),
            None => format!("libraries/native/sync/{name}.md"),
        }
    }

    fn baseline(&self) -> &str {
        self.subset_tree.as_deref().unwrap_or(&self.tree)
    }

    fn validate(&self, name: &str) -> Result<()> {
        if self.vendor.is_some() != self.subset_tree.is_some()
            || self
                .vendor
                .iter()
                .any(|module| module.is_empty() || !module.bytes().all(|c| c.is_ascii_lowercase()))
        {
            return Err(format!("{name} は vendor と subset_tree を組で指定してください").into());
        }
        if let Some(path) = &self.path {
            if self.subset_tree.is_some() || path != &format!("libraries/{name}") {
                return Err(format!(
                    "{name} の path は libraries/{name} のみ指定でき、subset_tree と併用できません"
                )
                .into());
            }
        }
        if self.origin.trim().is_empty()
            || self.license.trim().is_empty()
            || [&self.tree, &self.revision]
                .into_iter()
                .chain(&self.subset_tree)
                .chain(&self.local_tree)
                .any(|s| s.len() != 40 || !s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(format!("{name} の取り込み情報が不正です").into());
        }
        if self.local_tree.as_deref() == Some(self.baseline()) {
            return Err(format!("{name} に差分がないため local_tree を外してください").into());
        }
        Ok(())
    }

    fn check_upstream(&self, root: &Path, name: &str, parent: &Path) -> Result<()> {
        let repo = parent.join(if self.path.is_some() { "native" } else { name });
        // 空のディレクトリから親リポジトリを暗黙に参照しない。
        if git(&repo, &["rev-parse", "--show-prefix"])? != b"\n"
            || String::from_utf8(git(&repo, &["config", "--get", "remote.origin.url"])?)?.trim_end()
                != self.origin
        {
            return Err(format!("{name} の origin と {} が一致しません", repo.display()).into());
        }
        let commit = id(&repo, &format!("{}^{{commit}}", self.revision))?;
        let object = match &self.path {
            Some(path) => format!("{commit}:{path}"),
            None => format!("{commit}^{{tree}}"),
        };
        if commit != self.revision
            || id(&repo, &object)? != self.tree
            || git(&repo, &["cat-file", "-t", &self.tree])? != b"tree\n"
        {
            return Err(format!("{name} の取り込み元と基準ツリーが一致しません").into());
        }
        if let Some(subset) = &self.subset_tree {
            // 元の実行属性と内容を含むレコードをパスごとに比較する。
            let original = git(&repo, &["ls-tree", "-r", "-z", &self.tree])?;
            let entries: std::collections::HashSet<_> = original.split(|b| *b == 0).collect();
            let copied = git(root, &["ls-tree", "-r", "-z", subset])?;
            if copied.is_empty() || !copied.split(|b| *b == 0).all(|row| entries.contains(row)) {
                return Err(format!("{name} の部分取り込みに基準版と異なる項目があります").into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

fn git(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(args)
        .output()?;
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
    for entry in fs::read_dir(root.join(LIBRARIES))? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        match sources.get(name.to_string_lossy().as_ref()) {
            Some(Source::Imported(source)) if source.subset_tree.is_some() => {}
            Some(_) => continue,
            None => {}
        }
        return Err(format!("未登録のライブラリ {}", entry.path().display()).into());
    }
    for (name, source) in sources {
        let partial = matches!(source, Source::Imported(s) if s.subset_tree.is_some());
        if name.is_empty()
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || (!partial
                && (!name.starts_with("lib")
                    || !root
                        .join(LIBRARIES)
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
        source.validate(name)?;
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
        if source.local_tree.is_some() {
            let ledger = root.join(source.ledger(name));
            if !ledger.is_file() || fs::read_to_string(ledger)?.trim().is_empty() {
                return Err(format!("{name} の差分に反映台帳が必要です").into());
            }
        }
        if let Some(parent) = upstream {
            source.check_upstream(root, name, parent)?;
        }
        eprintln!("{name} {tree} {}", source.license);
    }
    Ok(())
}

fn patch(root: &Path, source: &Imported, name: &str, base: &str) -> Result<Vec<u8>> {
    let path = source.directory(name);
    let commit = id(root, &format!("{base}^{{commit}}"))?;
    // 登録時のコミットは libraries/ や vendor の新設より前のことがある。
    // どの配置でもライブラリのツリー自体を比較して移動を差分に含めない。
    let directory = if source.vendor.is_some() {
        "overlays"
    } else {
        "libraries"
    };
    let base_tree = id(root, &format!("{commit}:{path}"))
        .or_else(|_| {
            id(
                root,
                &format!("{commit}:libraries/native/{directory}/{name}"),
            )
        })
        .or_else(|_| id(root, &format!("{commit}:native/{directory}/{name}")))?;
    if base_tree != source.baseline() {
        return Err("指定コミットの内容が取り込み基準と異なります".into());
    }
    let head_tree = id(root, &format!("HEAD:{path}"))?;
    git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--binary",
            &base_tree,
            &head_tree,
        ],
    )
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
            io::stdout().write_all(&patch(&root, source, name, base)?)?;
            Ok(())
        }
        _ => Err("native-sources の引数を確認してください".into()),
    }
}
