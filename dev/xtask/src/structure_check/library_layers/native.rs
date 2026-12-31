//! ランタイムがリンクするライブラリと、依存する外部のクレートを調べる。
use super::Layers;
use proc_macro2::{TokenStream, TokenTree};
use reml_contracts::runtime_link_contract::{linux_gui, windows_gui};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
};

/// ランタイムのリンク引数を組み立てるソース。
const LINKER: &str = "compiler/backend/llvm/src/runtime_link.rs";
/// ランタイムと、`#[path]` で取り込む実装の場所。
const ROOTS: [&str; 7] = [
    "compiler/pattern-table/src",
    "compiler/text-core/src",
    "libraries/std",
    "runtime/core/src",
    "runtime/hosts",
    "runtime/profiles",
    "runtime/src",
];
/// どこで使ってもよいクレートの場所の書き方。
const EVERYWHERE: &str = "*";

pub(super) fn check(repository: &Path, layers: &Layers) -> Result<Vec<String>, Box<dyn Error>> {
    let linker = fs::read_to_string(repository.join(LINKER))?;
    let mut problems = libraries(layers, &linked(production(&linker))?);
    problems.extend(crates(
        layers,
        &dependencies(repository)?,
        &uses(repository, layers)?,
    ));
    Ok(problems)
}

/// リンク引数の文字列リテラルから、ライブラリの名前を集める。
fn linked(source: &str) -> Result<BTreeSet<String>, Box<dyn Error>> {
    fn collect(tokens: TokenStream, names: &mut BTreeSet<String>) {
        for token in tokens {
            match token {
                TokenTree::Group(group) => collect(group.stream(), names),
                TokenTree::Literal(literal) => {
                    let text = literal.to_string();
                    let text = text.trim_matches('"');
                    let name = text
                        .strip_prefix("-l")
                        .or_else(|| text.strip_suffix(".lib"));
                    names.extend(
                        name.filter(|name| {
                            !name.is_empty()
                                && name
                                    .chars()
                                    .all(|c| c.is_ascii_alphanumeric() || "+-._".contains(c))
                        })
                        .map(str::to_owned),
                    );
                }
                _ => {}
            }
        }
    }
    let mut names = BTreeSet::new();
    collect(source.parse()?, &mut names);
    names.extend(linux_gui::shared_libraries(true).map(str::to_owned));
    names.extend(windows_gui::SYSTEM.iter().map(|name| (*name).to_owned()));
    Ok(names)
}

fn libraries(layers: &Layers, linked: &BTreeSet<String>) -> Vec<String> {
    let system: BTreeSet<_> = [&layers.c_libraries, &layers.system_libraries]
        .into_iter()
        .flat_map(BTreeMap::values)
        .flatten()
        .collect();
    let mut problems: Vec<_> = linked
        .iter()
        .filter(|name| !system.contains(name) && !layers.external_libraries.contains_key(*name))
        .map(|name| format!("{LINKER} が、登録のないライブラリ {name} をリンクしています"))
        .collect();
    for (name, users) in &layers.external_libraries {
        if !linked.contains(name) {
            problems.push(format!(
                "[external_libraries] の {name} はリンクしていません"
            ));
        }
        problems.extend(
            users
                .iter()
                .filter(|user| *user != "base" && layers.assignment(user).is_none())
                .map(|user| {
                    format!("[external_libraries] の {name} を使う {user} の層がありません")
                }),
        );
    }
    problems
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    manifest_path: PathBuf,
    dependencies: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
    path: Option<PathBuf>,
}

/// ランタイムと、そこから使うリポジトリ内のクレートの、外部への直接の依存。
fn dependencies(repository: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut external = BTreeSet::new();
    let mut pending = vec![repository.join("runtime")];
    let mut visited = BTreeSet::new();
    while let Some(directory) = pending.pop() {
        let manifest = directory.join("Cargo.toml").canonicalize()?;
        if !visited.insert(manifest.clone()) {
            continue;
        }
        let output = super::super::metadata_json(repository, &manifest.to_string_lossy())?;
        let metadata: Metadata = serde_json::from_slice(&output)?;
        let package = metadata
            .packages
            .into_iter()
            .find(|package| package.manifest_path == manifest)
            .ok_or_else(|| format!("{} のパッケージがありません", manifest.display()))?;
        for dependency in package.dependencies {
            // 実行ファイルに入るのは、通常の依存だけ。
            if dependency.kind.is_some() {
                continue;
            }
            match dependency.path {
                Some(path) => pending.push(path),
                None => {
                    external.insert(dependency.name);
                }
            }
        }
    }
    Ok(external)
}

/// 場所を限ったクレートを使うソースのパス。
fn uses(
    repository: &Path,
    layers: &Layers,
) -> Result<BTreeMap<String, BTreeSet<String>>, Box<dyn Error>> {
    let limited: Vec<_> = layers
        .crates
        .iter()
        .filter(|(_, places)| !places.iter().any(|place| place == EVERYWHERE))
        .map(|(name, _)| (name, format!("{}::", name.replace('-', "_"))))
        .collect();
    let mut found = BTreeMap::<_, BTreeSet<_>>::new();
    let mut pending: Vec<_> = ROOTS.map(|root| repository.join(root)).into();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let (path, name) = entry.map(|entry| (entry.path(), entry.file_name()))?;
            let name = name.to_string_lossy();
            if path.is_dir() {
                if !["api", "tests", "benches", "examples", "target"].contains(&name.as_ref())
                    && !name.ends_with("_tests")
                {
                    pending.push(path);
                }
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
                let source = fs::read_to_string(&path)?;
                let source = production(&source);
                for (name, prefix) in &limited {
                    if mentions(source, prefix) {
                        found
                            .entry((*name).clone())
                            .or_default()
                            .insert(path.strip_prefix(repository)?.display().to_string());
                    }
                }
            }
        }
    }
    Ok(found)
}

/// ファイルの末尾に置いた試験を除く。
fn production(source: &str) -> &str {
    source
        .find("#[cfg(test)]\nmod ")
        .map_or(source, |end| &source[..end])
}

fn mentions(source: &str, prefix: &str) -> bool {
    source
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .any(|line| {
            line.match_indices(prefix).any(|(start, _)| {
                // `crate::time::` のような、内部の同じ名前のモジュールを除く。
                let before = line[..start].trim_end_matches("::");
                let nested = before.len() + 2 == start
                    && before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
                !nested && !line[..start].ends_with(|c: char| c.is_alphanumeric() || c == '_')
            })
        })
}

fn crates(
    layers: &Layers,
    dependencies: &BTreeSet<String>,
    uses: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let mut problems: Vec<_> = dependencies
        .iter()
        .filter(|name| !layers.crates.contains_key(*name))
        .map(|name| format!("ランタイムの外部クレート {name} を [crates] に登録していません"))
        .collect();
    let none = BTreeSet::new();
    for (name, places) in &layers.crates {
        if !dependencies.contains(name) {
            problems.push(format!("[crates] の {name} にランタイムは依存していません"));
        }
        if places.iter().any(|place| place == EVERYWHERE) {
            continue;
        }
        let files = uses.get(name).unwrap_or(&none);
        let within =
            |file: &String, place: &String| file == place || file.starts_with(&format!("{place}/"));
        problems.extend(
            files
                .iter()
                .filter(|file| !places.iter().any(|place| within(file, place)))
                .map(|file| format!("{file} では外部クレート {name} を使えません")),
        );
        problems.extend(
            places
                .iter()
                .filter(|place| !files.iter().any(|file| within(file, place)))
                .map(|place| format!("[crates] の {name} は {place} で使っていません")),
        );
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers(text: &str) -> Layers {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn 登録のないライブラリと使わない登録を拒否する() {
        let source = r#"fn f() { args.push("-lz"); args.push(["c.lib", "-l", "-laudio dir"]); }"#;
        let linked = linked(source).unwrap();
        assert!(linked.contains("z") && linked.contains("c") && linked.contains("reskia"));
        assert!(!linked.contains("audio dir"));
        let layers = layers("[external_libraries]\nold = []\n[c_libraries]\nlinux = [\"c\"]");
        let problems = libraries(&layers, &BTreeSet::from(["c".into(), "z".into()]));
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("ライブラリ z") && problems[1].contains("old"));
    }

    #[test]
    fn 登録のないクレートと場所と使わない登録を拒否する() {
        let layers = layers("[crates]\nserde = [\"*\"]\nregex = [\"a\", \"b.rs\"]\nold = [\"*\"]");
        let dependencies = ["serde", "regex", "new"].map(str::to_owned).into();
        let uses = BTreeMap::from([(
            "regex".into(),
            ["a/x.rs", "ab.rs"].map(str::to_owned).into(),
        )]);
        let problems = crates(&layers, &dependencies, &uses);
        assert_eq!(problems.len(), 4, "{problems:?}");
        for expected in ["クレート new", "の old に", "ab.rs では", "は b.rs で"] {
            assert!(problems.iter().any(|problem| problem.contains(expected)));
        }
    }

    #[test]
    fn 内部の同名のモジュールと試験とコメントは外部のクレートと数えない() {
        for source in [
            "use crate::time::Clock;",
            "// time::now()",
            "let x = lifetime::a;",
        ] {
            assert!(!mentions(source, "time::"), "{source}");
        }
        for source in [
            "use time::Date;",
            "let x = ::time::now();",
            "f(time::now())",
        ] {
            assert!(mentions(source, "time::"), "{source}");
        }
        assert!(!production("a\n#[cfg(test)]\nmod tests { time::now() }").contains("time"));
    }
}
