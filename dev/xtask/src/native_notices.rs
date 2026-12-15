//! 移設試験に使う Rust 依存物の一覧。公開可否の判定はこの集計に含めない。
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}
#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    source: Option<String>,
    manifest_path: PathBuf,
    repository: Option<String>,
    license: Option<String>,
    license_file: Option<PathBuf>,
    authors: Vec<String>,
}
#[derive(Deserialize)]
struct Resolve {
    root: String,
    nodes: Vec<Node>,
}
#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Edge>,
}
#[derive(Deserialize)]
struct Edge {
    pkg: String,
    dep_kinds: Vec<Kind>,
}
#[derive(Deserialize)]
struct Kind {
    kind: Option<String>,
}
#[derive(Deserialize)]
struct Supplement {
    revision: String,
    from_package: Option<String>,
    also_archive_sha256: Option<String>,
    path: PathBuf,
    source: String,
    sha256: String,
}

impl Supplement {
    fn matches(&self, revision: Option<&str>, checksum: &str) -> bool {
        match revision {
            Some(value) => value == self.revision,
            None => self.also_archive_sha256.as_deref() == Some(checksum),
        }
    }
}

impl Resolve {
    fn normal(&self) -> Result<BTreeSet<&str>> {
        let nodes: BTreeMap<_, _> = self.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut todo = vec![self.root.as_str()];
        let mut seen = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if !seen.insert(id) {
                continue;
            }
            let node = nodes.get(id).ok_or("依存グラフの節がありません")?;
            for edge in &node.deps {
                if edge.dep_kinds.iter().any(|k| k.kind.is_none()) {
                    todo.push(edge.pkg.as_str());
                }
            }
        }
        Ok(seen)
    }
}

fn notice_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    [
        "license",
        "licence",
        "copying",
        "notice",
        "copyright",
        "unlicense",
        "third_party",
        "third-party",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

// Cargo のアーカイブ内の相対パスに限定する。リンクを経由した別の文書は収録しない。
fn documents(root: &Path, explicit: Option<&Path>) -> Result<BTreeSet<PathBuf>> {
    let mut found = BTreeSet::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let relative = path.strip_prefix(root)?;
            if dir == root && !notice_name(&path) {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() {
                found.insert(relative.to_owned());
            }
        }
    }
    if let Some(path) = explicit {
        let file = root.join(path).canonicalize()?;
        if !file.is_file() {
            return Err("指定されたライセンス文書がありません".into());
        }
        found.insert(file.strip_prefix(root.canonicalize()?)?.to_owned());
    }
    Ok(found)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn record(out: &Path, path: &Path, bytes: &[u8]) -> Result<Value> {
    let file = out.join(path);
    fs::create_dir_all(file.parent().ok_or("出力先の親がありません")?)?;
    fs::write(file, bytes)?;
    Ok(json!({"path":path,"sha256":digest(bytes)}))
}

fn revision(root: &Path) -> Result<Option<String>> {
    let vcs = root.join(".cargo_vcs_info.json");
    if !vcs.try_exists()? {
        return Ok(None);
    }
    let data: Value = serde_json::from_slice(&fs::read(vcs)?)?;
    Ok(data["git"]["sha1"].as_str().map(str::to_owned))
}

pub fn run(args: &[String]) -> Result<()> {
    let [mode, target, dest, extra @ ..] = args else {
        return Err("native-notices <cli|gui|accesskit> <ターゲット> <新規ディレクトリ> [AccessKit C ソース]".into());
    };
    let (component, dir) =
        match (mode.as_str(), extra) {
            ("gui", []) => ("runtime", PathBuf::from("runtime")),
            ("cli", []) => ("execution", PathBuf::from("compiler/execution")),
            ("accesskit", [src]) if target == "aarch64-unknown-linux-gnu" => {
                let dir = PathBuf::from(src);
                if digest(&fs::read(dir.join("Cargo.lock"))?)
                    != "e1b09ccedaca800c7a3e418005b012e38b0f31a071a80c021e32137965b68500"
                {
                    return Err("AccessKit C の固定版と Cargo.lock が一致しません".into());
                }
                ("accesskit-c", dir)
            }
            _ => return Err(
                "構成と引数を確認してください。accesskit には Linux GNU arm64 とソースが必要です"
                    .into(),
            ),
        };
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .args([
            "metadata",
            "--locked",
            "--offline",
            "--format-version",
            "1",
            "--filter-platform",
            target,
            "--manifest-path",
        ])
        .arg(dir.join("Cargo.toml"));
    if mode == "cli" {
        cargo.args(["--features", "orc-jit"]);
    }
    let result = cargo.output()?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
    }
    let metadata: Metadata = serde_json::from_slice(&result.stdout)?;
    let normal = metadata.resolve.normal()?;
    let lock = fs::read_to_string(dir.join("Cargo.lock"))?;
    let data: toml::Value = toml::from_str(&lock)?;
    let mut checksums = BTreeMap::new();
    for entry in data["package"]
        .as_array()
        .ok_or("Cargo.lock に package がありません")?
    {
        if let Some(hash) = entry.get("checksum").and_then(|v| v.as_str()) {
            let field = |name: &str| {
                entry
                    .get(name)
                    .and_then(|v| v.as_str())
                    .ok_or("ロック情報の不足")
            };
            checksums.insert((field("name")?, field("version")?, field("source")?), hash);
        }
    }
    let deps: BTreeMap<_, _> = metadata
        .packages
        .iter()
        .filter(|p| normal.contains(p.id.as_str()) && p.source.is_some())
        .map(|p| (format!("{}-{}", p.name, p.version), p))
        .collect();
    let supplies: Vec<Supplement> = serde_json::from_slice(include_bytes!(
        "../../../libraries/native/notices/supplements.json"
    ))?;
    let out = Path::new(dest);
    fs::create_dir(out)?;
    let mut packages = BTreeMap::new();
    let mut missing = Vec::new();
    for (key, p) in &deps {
        let source = p.source.as_deref().ok_or("取得元がありません")?;
        let checksum = checksums
            .get(&(p.name.as_str(), p.version.as_str(), source))
            .ok_or("取得元とチェックサムを照合できません")?;
        let root = p
            .manifest_path
            .parent()
            .ok_or("パッケージの場所がありません")?;
        let rev = revision(root)?;
        let mut files = Vec::new();
        for path in documents(root, p.license_file.as_deref())? {
            files.push(record(
                out,
                &Path::new(key).join(&path),
                &fs::read(root.join(&path))?,
            )?);
        }
        let mut supplements = Vec::new();
        if files.is_empty() {
            for extra in supplies
                .iter()
                .filter(|x| x.matches(rev.as_deref(), checksum))
            {
                // AccessKit C のソースと Wasmtime のパッケージからも照合済みの文書を補える。
                let path = if extra.from_package.as_deref() == Some(component) {
                    dir.join(&extra.path)
                } else if let Some(package) = &extra.from_package {
                    deps.get(package)
                        .and_then(|p| p.manifest_path.parent())
                        .ok_or("指定された補足文書のパッケージが必要です")?
                        .join(&extra.path)
                } else {
                    Path::new("libraries/native/notices").join(&extra.path)
                };
                let bytes = fs::read(path)?;
                if digest(&bytes) != extra.sha256 {
                    return Err(format!("{key} の補足文書のハッシュが不一致です").into());
                }
                files.push(record(
                    out,
                    &Path::new(key).join(extra.path.file_name().ok_or("補足文書名がありません")?),
                    &bytes,
                )?);
                supplements.push(json!({
                    "url":extra.source,
                    "matched_by": if rev.is_some() {"revision"} else {"archive_sha256"}
                }));
            }
        }
        if files.is_empty() {
            missing.push(key);
        }
        packages.insert(key,json!({
            "source":source, "repository":p.repository, "revision":rev, "archive_sha256":checksum,
            "license":p.license, "authors":p.authors, "supplements":supplements, "files":files
        }));
    }
    let index = json!({
        "component":component, "target":target, "lock_sha256":digest(lock.as_bytes()),
        "scope":"通常依存の候補。リンク結果と配布条件は別途照合する。",
        "missing":missing, "packages":packages
    });
    fs::write(out.join("index.json"), serde_json::to_vec_pretty(&index)?)?;
    println!(
        "Rust の外部依存 {} 件、表示文書の未収録 {} 件",
        deps.len(),
        missing.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_normal_dependencies_are_followed() {
        let graph: Resolve = serde_json::from_value(json!({"root":"root","nodes":[
            {"id":"root","deps":[
                {"pkg":"dev","dep_kinds":[{"kind":"dev"}]},
                {"pkg":"build","dep_kinds":[{"kind":"build"}]},
                {"pkg":"shared","dep_kinds":[{"kind":"build"},{"kind":null}]}
            ]},
            {"id":"shared","deps":[{"pkg":"leaf","dep_kinds":[{"kind":null}]}]},
            {"id":"leaf","deps":[]}
        ]}))
        .unwrap();
        assert_eq!(
            graph.normal().unwrap(),
            BTreeSet::from(["root", "shared", "leaf"])
        );
    }
    #[test]
    fn names_and_fixed_notices() {
        assert!(notice_name(Path::new("LICENCE-MIT")));
        assert!(!notice_name(Path::new("README.md")));
        let entries: Vec<Supplement> = serde_json::from_slice(include_bytes!(
            "../../../libraries/native/notices/supplements.json"
        ))
        .unwrap();
        for item in entries {
            assert!(item.source.contains(&item.revision));
            assert!(item.matches(Some(&item.revision), "unused"));
            assert!(!item.matches(None, "unknown"));
            if let Some(hash) = &item.also_archive_sha256 {
                assert!(item.matches(None, hash));
                assert!(!item.matches(Some("different"), hash));
            }
            if item.from_package.is_none() {
                let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../libraries/native/notices")
                    .join(item.path);
                assert_eq!(digest(&fs::read(path).unwrap()), item.sha256);
            }
        }
    }
}
