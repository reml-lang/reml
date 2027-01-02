//! 外部ライブラリの置き場所と、標準ライブラリからの参照を調べる。
use super::{Layer, Layers, Violation};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::Path,
};

const VENDOR: &str = "libraries/vendor";
const NATIVE: &str = "libraries/native/libraries";

/// 自作の C ライブラリが取り込む、外部ライブラリのヘッダー。
struct Include {
    library: String,
    file: String,
    header: String,
}

/// `vendor` のモジュールの名前。1つのディレクトリが1つのモジュールになる。
pub(super) fn modules(repository: &Path) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(repository.join(VENDOR))? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.path().join("README.md").is_file() {
            return Err(format!("{VENDOR}/{name} に README.md がありません").into());
        }
        names.insert(format!("vendor.{name}"));
    }
    Ok(names)
}

pub(super) fn check(
    repository: &Path,
    layers: &Layers,
    modules: &BTreeSet<String>,
) -> Result<(BTreeSet<Violation>, Vec<String>), Box<dyn Error>> {
    Ok(references(layers, modules, &includes(repository)?))
}

fn references(
    layers: &Layers,
    modules: &BTreeSet<String>,
    includes: &[Include],
) -> (BTreeSet<Violation>, Vec<String>) {
    let mut problems = Vec::new();
    let mut placed = BTreeSet::new();
    for (section, entries) in [
        ("external_libraries", &layers.external_libraries),
        ("external_headers", &layers.external_headers),
    ] {
        for (name, module) in entries {
            placed.insert(module);
            if !modules.contains(module) {
                problems.push(format!("[{section}] の {name} の {module} がありません"));
            }
        }
    }
    problems.extend(
        modules
            .iter()
            .filter(|module| !placed.contains(module))
            .map(|module| format!("{module} を使うライブラリもヘッダーも登録していません")),
    );

    let mut violations = BTreeSet::new();
    let (mut libraries, mut headers) = (BTreeSet::new(), BTreeSet::new());
    for include in includes {
        let Some((key, module)) = placement(&layers.external_headers, &include.header) else {
            continue;
        };
        headers.insert(key);
        let Some(owner) = layers.native_libraries.get(&include.library) else {
            problems.push(format!(
                "{} が {module} を使いますが、{} は [native_libraries] にありません",
                include.file, include.library
            ));
            continue;
        };
        libraries.insert(&include.library);
        match layers.assignment(owner) {
            Some((_, layer)) if layer < Layer::Vendor => {
                violations.insert(Violation {
                    from: owner.clone(),
                    to: module.to_owned(),
                    detail: format!(
                        "{layer} は vendor を使えません（{} の {}）",
                        include.file, include.header
                    ),
                });
            }
            Some(_) => {}
            None => problems.push(format!(
                "[native_libraries] の {} を使う {owner} の層がありません",
                include.library
            )),
        }
    }
    problems.extend(
        layers
            .native_libraries
            .keys()
            .filter(|name| !libraries.contains(name))
            .map(|name| format!("[native_libraries] の {name} は外部のヘッダーを使っていません")),
    );
    problems.extend(
        layers
            .external_headers
            .keys()
            .filter(|name| !headers.contains(name.as_str()))
            .map(|name| format!("[external_headers] の {name} は使っていません")),
    );
    (violations, problems)
}

/// ヘッダーに当たる登録の行と `vendor` のモジュールを返す。
fn placement<'a>(
    entries: &'a BTreeMap<String, String>,
    header: &str,
) -> Option<(&'a str, &'a str)> {
    entries
        .iter()
        .find(|(name, _)| {
            if name.ends_with('/') {
                header.starts_with(name.as_str())
            } else {
                header == name.as_str()
            }
        })
        .map(|(name, module)| (name.as_str(), module.as_str()))
}

fn includes(repository: &Path) -> Result<Vec<Include>, Box<dyn Error>> {
    let root = repository.join(NATIVE);
    let mut found = Vec::new();
    let mut pending = vec![root.clone()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let (path, name) = entry.map(|entry| (entry.path(), entry.file_name()))?;
            let name = name.to_string_lossy();
            if path.is_dir() {
                if !["tests", "examples", "build"].contains(&name.as_ref()) {
                    pending.push(path);
                }
            } else if [".c", ".h", ".cpp", ".m", ".mm"]
                .iter()
                .any(|extension| name.ends_with(extension))
            {
                let source = fs::read_to_string(&path)?;
                let library = path.strip_prefix(&root)?.components().next();
                let library = library.ok_or("ライブラリのディレクトリがありません")?;
                found.extend(headers(&source).map(|header| {
                    Include {
                        library: library.as_os_str().to_string_lossy().into_owned(),
                        file: path
                            .strip_prefix(repository)
                            .unwrap_or(&path)
                            .display()
                            .to_string(),
                        header: header.to_owned(),
                    }
                }));
            }
        }
    }
    Ok(found)
}

fn headers(source: &str) -> impl Iterator<Item = &str> {
    source.lines().filter_map(|line| {
        let rest = line.trim_start().strip_prefix('#')?;
        let rest = rest.trim_start().strip_prefix("include")?.trim_start();
        let (close, rest) = match rest.chars().next()? {
            '<' => ('>', &rest[1..]),
            '"' => ('"', &rest[1..]),
            _ => return None,
        };
        Some(rest.split_once(close)?.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGISTRY: &str = r#"
[modules]
"std.gui" = "std.app"
"vendor" = "vendor"
[external_headers]
"capi/" = "vendor.skia"
[native_libraries]
libdraw = "std.gui"
"#;

    fn include(library: &str, header: &str) -> Include {
        Include {
            library: library.into(),
            file: format!("{library}/a.c"),
            header: header.into(),
        }
    }

    #[test]
    fn ヘッダーの取り込みを読む() {
        let source = "#include <capi/a.h> // x\n  # include \"b.h\"\n#define A <c.h>\n#include X";
        assert_eq!(headers(source).collect::<Vec<_>>(), ["capi/a.h", "b.h"]);
    }

    #[test]
    fn 標準モジュールから外部ライブラリへの参照を集める() {
        let layers = toml::from_str(REGISTRY).unwrap();
        let modules = BTreeSet::from(["vendor.skia".to_owned()]);
        let includes = [
            include("libdraw", "capi/sk_canvas.h"),
            include("libdraw", "stdio.h"),
        ];
        let (violations, problems) = references(&layers, &modules, &includes);
        assert!(problems.is_empty(), "{problems:?}");
        let found: Vec<_> = violations.iter().map(|v| (&*v.from, &*v.to)).collect();
        assert_eq!(found, [("std.gui", "vendor.skia")]);
    }

    #[test]
    fn 持ち主のないライブラリと使わない登録を拒否する() {
        let layers = toml::from_str(REGISTRY).unwrap();
        let modules = BTreeSet::from(["vendor.old".to_owned()]);
        let includes = [include("libother", "capi/sk_canvas.h")];
        let (violations, problems) = references(&layers, &modules, &includes);
        assert!(violations.is_empty());
        for expected in [
            "の vendor.skia がありません",
            "vendor.old を使う",
            "libother は [native_libraries] にありません",
            "の libdraw は外部のヘッダーを使っていません",
        ] {
            assert!(
                problems.iter().any(|problem| problem.contains(expected)),
                "{expected}: {problems:?}"
            );
        }
    }
}
