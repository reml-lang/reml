//! APIリファレンスの公開項目を、通常補完と導入候補に投影する。
use super::{
    imports::{source_imports, SourceImport},
    positions::{byte_offset_to_lsp_position, lsp_position_to_byte_offset},
    project::ProjectContext,
};
use crate::{
    parser::{
        ast::Module,
        path_syntax::{ModulePathAnchorSyntax, PathSyntaxNode},
        ParseResult,
    },
    token::TokenKind,
};
use reml_api_ids::StdApiId;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::LazyLock};

static REFERENCE: LazyLock<ApiReference> = LazyLock::new(|| {
    let mut reference: ApiReference = serde_json::from_str(include_str!(
        "../../../../docs/reference/stdlib-api/api-reference.json"
    ))
    .expect("公開APIリファレンスが有効である");
    reference.entries.append(&mut reference.published_calls);
    reference
});

#[derive(Deserialize)]
struct ApiReference {
    entries: Vec<Api>,
    #[serde(rename = "publishedCalls", default)]
    published_calls: Vec<Api>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Api {
    canonical_name: String,
    source_path: Option<String>,
    availability: BTreeMap<String, String>,
    #[serde(default)]
    discovery: Discovery,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Discovery {
    definition: Option<String>,
    module: Option<String>,
    alias: Option<String>,
    package: Option<String>,
    dependency_alias: Option<String>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    legacy_names: Vec<String>,
    #[serde(default)]
    related: Vec<String>,
}

pub(super) struct ApiCompletion {
    pub(super) qualified: bool,
    pub(super) items: Vec<Value>,
}

struct Cursor<'a> {
    source: &'a str,
    word: &'a str,
    start: usize,
    end: usize,
}

impl<'a> Cursor<'a> {
    fn new(source: &'a str, line: u32, character: u32) -> Option<Self> {
        let end = lsp_position_to_byte_offset(source, line, character)?;
        let line_start = source[..end].rfind('\n').map_or(0, |offset| offset + 1);
        let before = &source[line_start..end];
        if before.trim_start().starts_with("use ") {
            return None;
        }
        let start = before
            .char_indices()
            .rev()
            .find_map(|(index, ch)| (!is_path_character(ch)).then_some(index + ch.len_utf8()))
            .unwrap_or(0)
            + line_start;
        if source[..start].ends_with('@') {
            return None;
        }
        let end_of_word = source[end..]
            .char_indices()
            .find_map(|(index, ch)| (!is_path_character(ch)).then_some(index + end))
            .unwrap_or(source.len());
        Some(Self {
            source,
            word: &source[start..end],
            start,
            end: end_of_word,
        })
    }

    fn range(&self) -> Value {
        range(self.source, self.start, self.end)
    }
}

fn is_path_character(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | ':')
}

pub(super) fn complete(
    source: &str,
    parsed: &ParseResult<Module>,
    line: u32,
    character: u32,
    project: &ProjectContext,
) -> Option<ApiCompletion> {
    let cursor = Cursor::new(source, line, character)?;
    if cursor.word.is_empty()
        || parsed.tokens.iter().any(|token| {
            matches!(token.kind, TokenKind::StringLiteral | TokenKind::Comment)
                && token.span.start < cursor.start as u32
                && cursor.start < token.span.end as usize
        })
    {
        return None;
    }

    let prefix = parsed.value.is_none().then(|| {
        let before = source[..cursor.start]
            .rfind('\n')
            .map_or("", |end| &source[..end]);
        crate::analysis::analyze_source(before)
    });
    let parsed = prefix.as_ref().unwrap_or(parsed);
    let module = parsed.value.as_ref()?;
    let imports = source_imports(module);

    let label = cursor.word.replace("::", ".");
    if let Some((owner, leaf)) = label.rsplit_once('.') {
        let items = qualified_items(&cursor, owner, leaf, &imports, parsed, project)?;
        return Some(ApiCompletion {
            qualified: true,
            items,
        });
    }
    if label.chars().count() < 2 {
        return None;
    }
    let items = import_items(&cursor, module, &imports, parsed, project);
    Some(ApiCompletion {
        qualified: false,
        items,
    })
}

fn qualified_items(
    cursor: &Cursor<'_>,
    owner: &str,
    leaf: &str,
    imports: &[SourceImport<'_>],
    parsed: &ParseResult<Module>,
    project: &ProjectContext,
) -> Option<Vec<Value>> {
    let (head, suffix) = owner.split_once('.').unwrap_or((owner, ""));
    let binding = imports.iter().find(|binding| binding.local.name == head);
    let (module, dependency) = if let Some(binding) = binding {
        let (base, package) = public_import_path(parsed, binding)?;
        let module = if suffix.is_empty() {
            base.to_owned()
        } else {
            format!("{base}.{suffix}")
        };
        (module, package)
    } else if owner.starts_with("std.") {
        (owner.to_owned(), None)
    } else {
        return None;
    };
    if !REFERENCE.entries.iter().any(|api| {
        api.discovery.module.as_deref().is_some_and(|path| {
            path == module
                || path
                    .strip_prefix(&module)
                    .is_some_and(|suffix| suffix.starts_with('.'))
        })
    }) {
        return None;
    }
    let items = REFERENCE
        .entries
        .iter()
        .filter_map(|api| {
            if api.discovery.module.as_deref() != Some(module.as_str()) {
                return None;
            }
            match (api.discovery.package.as_deref(), dependency) {
                (Some(package), Some(alias)) if project.dependency_matches(alias, package) => {}
                (None, None) => {}
                _ => return None,
            }
            let source_path = api.source_path.as_deref()?;
            let (_, name) = source_path.rsplit_once('.')?;
            if !name.starts_with(leaf) {
                return None;
            }
            let replacement = format!("{owner}.{name}");
            let mut item = item_for(
                api,
                name,
                source_path,
                project,
                None,
                None,
                Some(&replacement),
            );
            item["filterText"] = json!(format!("{} {replacement}", cursor.word));
            item["textEdit"] = text_edit(cursor.range(), &replacement);
            Some(item)
        })
        .collect();
    Some(items)
}

fn public_import_path<'a>(
    parsed: &'a ParseResult<Module>,
    binding: &'a SourceImport<'_>,
) -> Option<(&'a str, Option<&'a str>)> {
    let anchor = parsed.path_syntax.iter().find_map(|node| match node {
        PathSyntaxNode::ModulePath(path)
            if binding.declaration.span.start <= path.span.start
                && path.span.end <= binding.declaration.span.end =>
        {
            Some(&path.anchor)
        }
        _ => None,
    })?;
    match anchor {
        ModulePathAnchorSyntax::Package { alias, .. } => {
            let target = binding.target.strip_prefix(alias)?.strip_prefix('.')?;
            Some((target, Some(alias)))
        }
        ModulePathAnchorSyntax::Builtin | ModulePathAnchorSyntax::Implicit => {
            Some((&binding.target, None))
        }
        _ => None,
    }
}

fn import_items(
    cursor: &Cursor<'_>,
    module: &Module,
    imports: &[SourceImport<'_>],
    parsed: &ParseResult<Module>,
    project: &ProjectContext,
) -> Vec<Value> {
    let query = cursor.word.to_lowercase();
    let mut results: Vec<_> = REFERENCE
        .entries
        .iter()
        .filter_map(|api| {
            let source_path = api.source_path.as_deref()?;
            let owner = api.discovery.module.as_deref()?;
            let name = source_path.rsplit('.').next()?;
            let (rank, legacy) = relevance(api, source_path, name, &query)?;
            Some((rank, source_path, api, owner, name, legacy))
        })
        .collect();
    results.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    results
        .into_iter()
        .take(24)
        .map(|(rank, source_path, api, owner, name, legacy)| {
            let discovery = &api.discovery;
            let dependency = discovery
                .package
                .as_deref()
                .and_then(|package| project.dependency_alias(package));
            let missing = discovery
                .package
                .as_deref()
                .filter(|_| dependency.is_none());
            let existing = imports.iter().find(|binding| {
                public_import_path(parsed, binding).is_some_and(|(target, alias)| {
                    target == owner
                        && match (alias, discovery.package.as_deref()) {
                            (None, None) => true,
                            (Some(alias), Some(package)) => {
                                project.dependency_matches(alias, package)
                            }
                            _ => false,
                        }
                })
            });
            let alias = existing.map_or_else(
                || free_alias(discovery.alias.as_deref().unwrap_or("Api"), cursor.source),
                |binding| binding.local.name.clone(),
            );
            let module_path = match dependency.or(discovery.dependency_alias.as_deref()) {
                Some(alias) => format!("package({alias}).{owner}"),
                None => owner.to_owned(),
            };
            let import = format!("use {module_path} as {alias}");
            let replacement = format!("{alias}.{name}");
            let mut item = item_for(
                api,
                source_path,
                source_path,
                project,
                Some(&import),
                legacy,
                Some(&replacement),
            );
            item["sortText"] = json!(format!("{rank:02}-{source_path}"));
            item["filterText"] = json!(format!("{} {source_path}", cursor.word));
            let unsupported =
                target_availability(api, project).is_some_and(|(_, state)| state == "unsupported");
            let mut new_text = cursor.source[cursor.start..cursor.end].to_owned();
            if missing.is_none() && !unsupported {
                new_text = replacement;
                if existing.is_none() {
                    let offset = import_offset(cursor, module);
                    let newline = if cursor.source.contains("\r\n") {
                        "\r\n"
                    } else {
                        "\n"
                    };
                    if offset == cursor.start {
                        new_text = format!("{import}{newline}{new_text}");
                    } else {
                        item["additionalTextEdits"] = json!([text_edit(
                            range(cursor.source, offset, offset),
                            &format!("{import}{newline}"),
                        )]);
                    }
                }
            }
            item["textEdit"] = text_edit(cursor.range(), &new_text);
            item
        })
        .collect()
}

fn relevance<'a>(
    api: &'a Api,
    path: &str,
    name: &str,
    query: &str,
) -> Option<(u8, Option<&'a str>)> {
    if name.eq_ignore_ascii_case(query) || path.eq_ignore_ascii_case(query) {
        return Some((0, None));
    }
    if let Some(legacy) = api.discovery.legacy_names.iter().find(|legacy| {
        legacy.eq_ignore_ascii_case(query)
            || legacy
                .rsplit('.')
                .next()
                .is_some_and(|leaf| leaf.eq_ignore_ascii_case(query))
    }) {
        return Some((1, Some(legacy)));
    }
    if api
        .discovery
        .keywords
        .iter()
        .any(|term| term.to_lowercase() == query)
    {
        return Some((1, None));
    }
    if name.starts_with(query) || path.starts_with(query) {
        return Some((2, None));
    }
    if path.contains(query)
        || api
            .discovery
            .keywords
            .iter()
            .any(|term| term.to_lowercase().contains(query))
    {
        return Some((3, None));
    }
    None
}

fn item_for(
    api: &Api,
    label: &str,
    path: &str,
    project: &ProjectContext,
    import: Option<&str>,
    legacy: Option<&str>,
    call: Option<&str>,
) -> Value {
    let discovery = &api.discovery;
    let mut lines = vec![format!("推奨パス {path}")];
    if let Some(definition) = discovery.definition.as_deref() {
        lines.push(format!(
            "定義元 docs/{}",
            definition.trim_start_matches("../../")
        ));
    }
    if let Some(legacy) = legacy {
        lines.push(format!("互換名 {legacy} の移行先 {path}"));
    }
    let dependency_detail = discovery.package.as_deref().map(|package| {
        let state = if project.dependency_alias(package).is_some() {
            "解決済み"
        } else {
            "未解決。依存ロックに明示的に追加してください。"
        };
        lines.push(format!("必要な依存 {package}（{state}）"));
        format!("{package} {state}")
    });
    if let Some(import) = import {
        lines.push(import.to_owned());
    }
    if let Some(call) = call {
        lines.push(format!("呼び出し {call}"));
    }
    let target = target_availability(api, project).map(|(target, state)| {
        let status = match state {
            "supported" => "対応",
            "unsupported" => "対象外",
            "not-audited" | "not_audited" => "未検証",
            _ => "情報なし",
        };
        format!("{target} {status}")
    });
    if let Some(target) = &target {
        lines.push(target.clone());
    }
    if !discovery.related.is_empty() {
        lines.push(format!("関連API {}", discovery.related.join("、")));
    }
    let mut detail = path.to_owned();
    if let Some(dependency) = dependency_detail {
        detail.push_str(&format!(" · {dependency}"));
    }
    if let Some(target) = target {
        detail.push_str(&format!(" · {target}"));
    }
    json!({
        "label": label,
        "kind": 3,
        "detail": detail,
        "documentation": { "kind": "markdown", "value": lines.join("\n\n") },
        "data": {
            "canonicalPath": path,
            "stdApiId": StdApiId::from_canonical_path(&api.canonical_name),
            "importKind": if import.is_some() { "api_import" } else { "api_member" },
            "use": import,
            "dependency": discovery.package,
            "availability": api.availability,
        }
    })
}

fn target_availability<'a>(
    api: &'a Api,
    project: &'a ProjectContext,
) -> Option<(&'a str, &'a str)> {
    let requested = project.target().unwrap_or("native");
    let key = match requested {
        "WASI" | "wasi" | "wasm32-wasip2" => "wasm_wasi",
        "native" => std::env::consts::OS,
        "aarch64-macos" | "x86_64-macos" => "macos",
        "aarch64-linux" | "x86_64-linux" => "linux",
        "x86_64-windows" => "windows",
        other => other,
    };
    if requested == "native" && !api.availability.contains_key(key) {
        return Some((
            "LLVM AOT",
            api.availability
                .get("llvm_aot")
                .map_or("unknown", String::as_str),
        ));
    }
    Some((
        if requested == "native" {
            key
        } else {
            requested
        },
        api.availability.get(key).map_or("unknown", String::as_str),
    ))
}

fn free_alias(base: &str, source: &str) -> String {
    let mut alias = base.to_owned();
    let identifiers = || source.split(|ch: char| !(ch.is_alphanumeric() || ch == '_'));
    let mut suffix = 2;
    while identifiers().any(|identifier| identifier == alias) {
        alias = format!("{base}{suffix}");
        suffix += 1;
    }
    alias
}

fn import_offset(cursor: &Cursor<'_>, module: &Module) -> usize {
    let last = module
        .uses
        .iter()
        .map(|declaration| declaration.span)
        .chain(module.header.iter().map(|header| header.span))
        .filter_map(|span| {
            let end = span.end as usize;
            let next_line = cursor.source.get(end..)?.find('\n')? + end + 1;
            (next_line <= cursor.start).then_some(next_line)
        })
        .max();
    last.unwrap_or_else(|| {
        usize::from(cursor.source.starts_with('\u{feff}')) * '\u{feff}'.len_utf8()
    })
}

fn text_edit(range: Value, new_text: &str) -> Value {
    json!({ "range": range, "newText": new_text })
}

fn range(text: &str, start: usize, end: usize) -> Value {
    let (start_line, start_character) =
        byte_offset_to_lsp_position(text, start).expect("有効な編集開始位置");
    let (end_line, end_character) =
        byte_offset_to_lsp_position(text, end).expect("有効な編集終了位置");
    json!({
        "start": {"line": start_line, "character": start_character},
        "end": {"line": end_line, "character": end_character},
    })
}
