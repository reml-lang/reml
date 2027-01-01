//! Reml で書いた標準モジュールの、ほかのモジュールへの参照と `@link` を調べる。
use super::{Catalog, Layer, Layers, Violation};
use reml_syntax::{lexer::lex_source, TokenKind};
use std::{collections::BTreeSet, error::Error, fs, path::Path};

pub(super) struct SourceModule {
    pub(super) name: String,
    file: String,
    /// 空白とコメントを除いた字句と、その行。
    tokens: Vec<(String, usize)>,
}

/// 標準モジュールのソースを読む。試験と適合例は対象にしない。
pub(super) fn read(repository: &Path) -> Result<Vec<SourceModule>, Box<dyn Error>> {
    let mut modules = Vec::new();
    let mut pending: Vec<_> = ["base", "std", "vendor"]
        .map(|name| repository.join("libraries").join(name))
        .into_iter()
        .filter(|directory| directory.is_dir())
        .collect();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let (path, name) = entry.map(|entry| (entry.path(), entry.file_name()))?;
            if path.is_dir() {
                if !["tests", "cases", "examples", "target"]
                    .contains(&name.to_string_lossy().as_ref())
                {
                    pending.push(path);
                }
            } else if path
                .extension()
                .is_some_and(|extension| extension == "reml")
            {
                let file = path.strip_prefix(repository)?.display().to_string();
                modules.push(SourceModule::new(&file, &fs::read_to_string(&path)?)?);
            }
        }
    }
    modules.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(modules)
}

impl SourceModule {
    pub(super) fn new(file: &str, text: &str) -> Result<Self, Box<dyn Error>> {
        let output = lex_source(text);
        if !output.errors.is_empty() {
            return Err(format!("{file} の字句を読めません").into());
        }
        let tokens: Vec<_> = output
            .tokens
            .iter()
            .filter(|token| {
                !matches!(
                    token.kind,
                    TokenKind::Comment | TokenKind::Whitespace | TokenKind::EndOfFile
                )
            })
            .map(|token| {
                let start = token.span.start as usize;
                let line = text[..start].matches('\n').count() + 1;
                (text[start..token.span.end as usize].to_owned(), line)
            })
            .collect();
        let header = tokens
            .iter()
            .position(|(token, _)| token == "module")
            .ok_or_else(|| format!("{file} に module 宣言がありません"))?;
        Ok(Self {
            name: path_at(&tokens, header + 1).0.join("."),
            file: file.to_owned(),
            tokens,
        })
    }

    pub(super) fn check(
        &self,
        layers: &Layers,
        catalog: &Catalog,
    ) -> (BTreeSet<Violation>, Vec<String>) {
        let (mut violations, mut problems) = (BTreeSet::new(), Vec::new());
        let Some((_, own)) = layers.assignment(&self.name) else {
            problems.push(format!("層の割り当てがないモジュールです: {}", self.name));
            return (violations, problems);
        };
        for (path, line) in self.references(catalog) {
            let place = format!("{}:{line}", self.file);
            let Some((target, layer)) = resolve(layers, catalog, &path) else {
                problems.push(format!("{place}: {path} の層が分かりません"));
                continue;
            };
            if own < layer {
                violations.insert(Violation {
                    from: self.name.clone(),
                    to: target,
                    detail: format!("{place} で {own} から {layer} を使っています"),
                });
            }
        }
        for (kind, name, systems, line) in self.links() {
            if !allowed(layers, own, &self.name, &kind, &name, &systems) {
                problems.push(format!(
                    "{}:{line}: {own} では @link({kind}: \"{name}\") を使えません（{}）",
                    self.file,
                    systems.join("、")
                ));
            }
        }
        (violations, problems)
    }

    /// 標準ライブラリを起点とするパスと、修飾せずに書いた標準の型を集める。
    fn references(&self, catalog: &Catalog) -> BTreeSet<(String, usize)> {
        let text = |index: usize| self.tokens.get(index).map(|(token, _)| token.as_str());
        let mut found = BTreeSet::new();
        let declared: BTreeSet<_> = (0..self.tokens.len())
            .filter(|index| {
                matches!(
                    text(*index),
                    Some("type" | "enum" | "struct" | "trait" | "effect")
                )
            })
            .filter_map(|index| text(index + 1))
            .collect();
        let mut index = 0;
        while let Some(token) = text(index) {
            let line = self.tokens[index].1;
            let previous = index.checked_sub(1).and_then(text);
            if previous == Some(".") || previous == Some("module") {
                index += 1;
                continue;
            }
            if let Some(mut path) = self.anchor(index, previous == Some("use")) {
                let (rest, next) = path_at(&self.tokens, index + path.1);
                path.0.extend(rest);
                index = next;
                if text(index) == Some(".") && text(index + 1) == Some("{") {
                    index = self.group(index + 2, &path.0, &mut found);
                } else {
                    found.insert((path.0.join("."), line));
                }
                continue;
            }
            if catalog.types[0].contains_key(token) && !declared.contains(token) {
                found.insert((token.to_owned(), line));
            }
            index += 1;
        }
        found
    }

    /// 起点を絶対パスにし、読み進める字句の数とともに返す。
    fn anchor(&self, index: usize, import: bool) -> Option<(Vec<String>, usize)> {
        let text = |offset: usize| {
            self.tokens
                .get(index + offset)
                .map(|(token, _)| token.as_str())
        };
        if text(1) != Some(".") {
            return (import && matches!(text(0), Some("base" | "std" | "vendor")))
                .then(|| (Vec::new(), 0));
        }
        match text(0)? {
            "base" | "std" | "vendor" => Some((Vec::new(), 0)),
            "package" => Some((Vec::new(), 2)),
            "self" if import => Some((self.name.split('.').map(Into::into).collect(), 2)),
            "super" if import => {
                let mut module: Vec<_> = self.name.split('.').map(Into::into).collect();
                let mut count = 0;
                while text(count * 2) == Some("super") {
                    module.pop();
                    count += 1;
                }
                Some((module, count * 2))
            }
            _ => None,
        }
    }

    /// `{a, b.c, d.{e}}` を読み、閉じ括弧の次の位置を返す。
    fn group(
        &self,
        mut index: usize,
        owner: &[String],
        found: &mut BTreeSet<(String, usize)>,
    ) -> usize {
        while let Some((token, line)) = self.tokens.get(index) {
            match token.as_str() {
                "}" => return index + 1,
                "," => index += 1,
                "as" => index += 2,
                "*" => {
                    found.insert((owner.join("."), *line));
                    index += 1;
                }
                _ => {
                    let (rest, next) = path_at(&self.tokens, index);
                    let path = [owner, &rest].concat();
                    index = next.max(index + 1);
                    let text =
                        |index: usize| self.tokens.get(index).map(|(token, _)| token.as_str());
                    if text(index) == Some(".") && text(index + 1) == Some("{") {
                        index = self.group(index + 2, &path, found);
                    } else if text(index) == Some("{") {
                        index = self.group(index + 1, &path, found);
                    } else {
                        found.insert((path.join("."), *line));
                    }
                }
            }
        }
        index
    }

    /// `@link` の種類と名前、対象の OS、行。`@cfg` で OS を限っていなければ3つとも対象にする。
    fn links(&self) -> Vec<(String, String, Vec<String>, usize)> {
        let text = |index: usize| self.tokens.get(index).map(|(token, _)| token.as_str());
        let (mut links, mut group) = (Vec::new(), Vec::new());
        let mut systems: Option<Vec<String>> = None;
        let mut index = 0;
        while let Some(token) = text(index) {
            if token != "@" {
                // 属性の並びが宣言で終わったら、`@cfg` の条件をその中の `@link` に当てる。
                let systems = systems
                    .take()
                    .unwrap_or_else(|| ["linux", "macos", "windows"].map(str::to_owned).into());
                links.extend(
                    group
                        .drain(..)
                        .map(|(kind, name, line)| (kind, name, systems.clone(), line)),
                );
                index += 1;
                continue;
            }
            let (name, start) = (text(index + 1), index);
            index += 2;
            if text(index) != Some("(") {
                continue;
            }
            let mut depth = 0;
            loop {
                match text(index) {
                    Some("(") => depth += 1,
                    Some(")") => depth -= 1,
                    None => break,
                    _ => {}
                }
                index += 1;
                if depth == 0 {
                    break;
                }
            }
            let arguments: Vec<_> = (start + 3..index.saturating_sub(1))
                .filter_map(text)
                .collect();
            match (name, arguments.as_slice()) {
                (Some("link"), [kind, ":", library, ..]) => group.push((
                    (*kind).to_owned(),
                    library.trim_matches('"').to_owned(),
                    self.tokens[start].1,
                )),
                (Some("cfg"), ["target_os", ":", system]) => {
                    systems = Some(vec![system.trim_matches('"').to_owned()]);
                }
                _ => {}
            }
        }
        links
    }
}

/// `a.b.c` を読み、部分と次の位置を返す。
fn path_at(tokens: &[(String, usize)], mut index: usize) -> (Vec<String>, usize) {
    let name = |index: usize| {
        tokens.get(index).map(|(token, _)| token).filter(|token| {
            token
                .chars()
                .next()
                .is_some_and(|first| first == '_' || first.is_alphabetic())
        })
    };
    let mut path = Vec::new();
    while let Some(part) = name(index) {
        path.push(part.clone());
        index += 1;
        if tokens.get(index).is_none_or(|(token, _)| token != ".") || name(index + 1).is_none() {
            break;
        }
        index += 1;
    }
    (path, index)
}

/// パスが指すモジュールか型の名前と、その層を返す。
fn resolve(layers: &Layers, catalog: &Catalog, path: &str) -> Option<(String, Layer)> {
    let mut prefix = path;
    loop {
        // 修飾した型は末尾の名前で契約に載る。構成子は、その前の部分が型になる。
        let name = super::simple(prefix);
        if name.starts_with(char::is_uppercase) {
            if let Some(module) = catalog.type_module(0, prefix) {
                return Some((name.to_owned(), layers.type_layer(name, module)?));
            }
        }
        match prefix.rsplit_once('.') {
            Some((owner, _)) => prefix = owner,
            None => break,
        }
    }
    // 関数の名前を除く。モジュールそのものなら、そのまま返す。
    let module = catalog.values.get(path).map_or(path, String::as_str);
    let layer = layers.assignment(module)?.1;
    Some((module.to_owned(), layer))
}

fn allowed(
    layers: &Layers,
    own: Layer,
    module: &str,
    kind: &str,
    name: &str,
    systems: &[String],
) -> bool {
    let listed = |names: &super::Names, system: &String| {
        names
            .get(system)
            .is_some_and(|names| names.iter().any(|known| known == name))
    };
    // OS のライブラリの宣言は `std.sys` に集める。ほかの `std` は、その宣言を使う。
    let declares_system = match own {
        Layer::Base | Layer::Value | Layer::Os => {
            module == "std.sys" || module.starts_with("std.sys.")
        }
        _ => true,
    };
    systems.iter().all(|system| match kind {
        "framework" => declares_system && listed(&layers.system_frameworks, system),
        _ => {
            listed(&layers.c_libraries, system)
                || declares_system && listed(&layers.system_libraries, system)
        }
    }) || own == Layer::Vendor
        && layers
            .external_libraries
            .get(name)
            .is_some_and(|users| users.iter().any(|user| user == module))
}
