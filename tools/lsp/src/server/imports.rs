//! 導入された名前の宣言位置と、型検査で確認した参照を扱う。

use super::positions::byte_offset_to_lsp_position;
use crate::parser::{
    ast::{Ident, Module, ModulePath, RelativeHead, UseDecl, UseItem, UseTree},
    path_syntax::{ModulePathAnchorSyntax, PathSyntaxNode},
    ParseResult,
};
use crate::token::{Token, TokenKind};
use crate::typeck::{EditorImport, EditorImportQuery, TypecheckDriver};
use crate::Span;
use reml_api_ids::StdApiId;
use reml_contracts::stdlib_api::{self, StdApiCategory, StdApiManifest};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::LazyLock;

static STD_APIS: LazyLock<StdApiManifest> = LazyLock::new(stdlib_api::manifest);

pub(super) fn standard_api_id_for_path(path: &str) -> Option<StdApiId> {
    STD_APIS
        .entries
        .iter()
        .find(|entry| entry.source_path == path)
        .and_then(|entry| entry.id())
}

pub(super) struct SourceImport<'a> {
    pub(super) declaration: &'a UseDecl,
    pub(super) definition: &'a Ident,
    pub(super) local: &'a Ident,
    pub(super) target: String,
    pub(super) has_alias: bool,
}

pub(super) struct WorkspaceImportPath {
    pub(super) target: String,
    pub(super) qualifiers: Vec<(String, Span)>,
}

pub(super) fn source_imports(module: &Module) -> Vec<SourceImport<'_>> {
    let mut imports = Vec::new();
    for declaration in &module.uses {
        match &declaration.tree {
            UseTree::Path { path, alias } => {
                let definition = match path {
                    ModulePath::Relative {
                        head: RelativeHead::PlainIdent(head),
                        segments,
                    } => segments.last().or(Some(head)),
                    ModulePath::Relative { segments, .. } | ModulePath::Root { segments } => {
                        segments.last()
                    }
                };
                if let Some(definition) = definition {
                    imports.push(SourceImport::new(
                        declaration,
                        definition,
                        alias.as_ref(),
                        path.render().trim_start_matches("::").to_owned(),
                    ));
                }
            }
            UseTree::Item { path, item, alias } => {
                imports.push(SourceImport::new(
                    declaration,
                    item,
                    alias.as_ref(),
                    format!("{}.{}", path.render().trim_start_matches("::"), item.name),
                ));
            }
            UseTree::Brace { path, items } | UseTree::StaticItems { path, items } => {
                for item in items {
                    collect_group(
                        declaration,
                        path.render().trim_start_matches("::"),
                        item,
                        &mut imports,
                    );
                }
            }
        }
    }
    imports
}

impl<'a> SourceImport<'a> {
    fn new(
        declaration: &'a UseDecl,
        definition: &'a Ident,
        alias: Option<&'a Ident>,
        target: String,
    ) -> Self {
        Self {
            declaration,
            definition,
            local: alias.unwrap_or(definition),
            target,
            has_alias: alias.is_some(),
        }
    }

    pub(super) fn workspace_path(
        &self,
        module: &str,
        parsed: &ParseResult<Module>,
    ) -> Option<WorkspaceImportPath> {
        let has_workspace_anchor = parsed.path_syntax.iter().any(|node| {
            matches!(node, PathSyntaxNode::ModulePath(path)
                if self.declaration.span.start <= path.span.start
                && path.span.end <= self.declaration.span.end
                && matches!(path.anchor, ModulePathAnchorSyntax::Root
                    | ModulePathAnchorSyntax::Self_ | ModulePathAnchorSyntax::Super { .. }))
        });
        if !has_workspace_anchor {
            return None;
        }
        let (path, trailing) = match &self.declaration.tree {
            UseTree::Path { path, .. } => (path, Vec::new()),
            UseTree::Item { path, item, .. } => (path, vec![item]),
            UseTree::Brace { path, items } | UseTree::StaticItems { path, items } => {
                (path, grouped_path(items, self.definition.span)?)
            }
        };
        let owner = crate::typeck::resolve_source_module_path(module, path)?;
        let segments = match path {
            ModulePath::Relative { segments, .. } | ModulePath::Root { segments } => segments,
        };
        let mut names = owner.split('.').collect::<Vec<_>>();
        names.truncate(names.len().checked_sub(segments.len())?);
        let mut qualifiers = Vec::new();
        for part in segments.iter().chain(trailing) {
            names.push(&part.name);
            if part.span != self.definition.span {
                qualifiers.push((names.join("."), part.span));
            }
        }
        Some(WorkspaceImportPath {
            target: names.join("."),
            qualifiers,
        })
    }
}

fn grouped_path(items: &[UseItem], leaf: Span) -> Option<Vec<&Ident>> {
    for item in items {
        let Some(name) = item.name.as_ref().filter(|_| !item.glob) else {
            continue;
        };
        if name.span == leaf {
            return Some(vec![name]);
        }
        if let Some(mut path) = grouped_path(&item.nested, leaf) {
            path.insert(0, name);
            return Some(path);
        }
    }
    None
}

fn collect_group<'a>(
    declaration: &'a UseDecl,
    owner: &str,
    item: &'a UseItem,
    imports: &mut Vec<SourceImport<'a>>,
) {
    let Some(definition) = item.name.as_ref().filter(|_| !item.glob) else {
        return;
    };
    let path = format!("{owner}.{}", definition.name);
    if item.nested.is_empty() {
        imports.push(SourceImport::new(
            declaration,
            definition,
            item.alias.as_ref(),
            path,
        ));
    } else {
        for child in &item.nested {
            collect_group(declaration, &path, child, imports);
        }
    }
}

pub(super) struct StandardTarget {
    pub(super) namespace: bool,
    api_ids: BTreeSet<StdApiId>,
    type_names: BTreeSet<String>,
}

impl StandardTarget {
    pub(super) fn editor_query<'a>(&self, definition: &'a str) -> EditorImportQuery<'a> {
        EditorImportQuery::Standard {
            definition,
            namespace: self.namespace,
            api_ids: self.api_ids.clone(),
            type_names: self.type_names.clone(),
        }
    }

    pub(super) fn api_id(&self) -> Option<StdApiId> {
        if self.namespace {
            return None;
        }
        self.api_ids.first().copied()
    }
}

pub(super) struct ImportReferences {
    pub(super) spans: BTreeSet<(u32, u32)>,
    pub(super) precise: bool,
    pub(super) type_origin: Option<(String, String)>,
    constructor_members: BTreeSet<(u32, u32, String)>,
}

impl ImportReferences {
    pub(super) fn constructor_at(&self, (start, end): (u32, u32)) -> Option<&str> {
        let mut definitions = self
            .constructor_members
            .iter()
            .filter(|(left, right, _)| *left == start && *right == end);
        let definition = &definitions.next()?.2;
        definitions.next().is_none().then_some(definition)
    }
}

pub(super) fn standard_target(
    parsed: &ParseResult<Module>,
    binding: &SourceImport<'_>,
) -> Option<StandardTarget> {
    if !parsed.path_syntax.iter().any(|node| {
        matches!(node,
            PathSyntaxNode::ModulePath(path)
                if path.anchor == ModulePathAnchorSyntax::Builtin
                    && path.span.start >= binding.declaration.span.start
                    && path.span.end <= binding.declaration.span.end
        )
    }) {
        return None;
    }
    if let Some(entry) = STD_APIS.entries.iter().find(|entry| {
        entry.source_path == binding.target
            && matches!(entry.category, StdApiCategory::Value | StdApiCategory::Type)
    }) {
        return Some(StandardTarget {
            namespace: false,
            api_ids: entry.id().into_iter().collect(),
            type_names: (entry.category == StdApiCategory::Type)
                .then(|| binding.target.clone())
                .into_iter()
                .collect(),
        });
    }
    let prefix = format!("{}.", binding.target);
    let entries = || {
        STD_APIS
            .entries
            .iter()
            .filter(|entry| entry.source_path.starts_with(&prefix))
    };
    let api_ids: BTreeSet<_> = entries().filter_map(|entry| entry.id()).collect();
    let type_names: BTreeSet<_> = entries()
        .filter(|entry| entry.category == StdApiCategory::Type)
        .map(|entry| entry.source_path.clone())
        .collect();
    (!api_ids.is_empty() || !type_names.is_empty()).then_some(StandardTarget {
        namespace: true,
        api_ids,
        type_names,
    })
}

pub(super) fn standard_references(
    parsed: &ParseResult<Module>,
    binding: &SourceImport<'_>,
    target: &StandardTarget,
) -> Option<ImportReferences> {
    let resolved = TypecheckDriver::inspect_standard_import(
        parsed.value.as_ref(),
        &binding.local.name,
        target.editor_query(&binding.target),
    )?;
    resolved
        .can_rename
        .then(|| import_references(parsed, binding, resolved))
}

pub(super) fn import_references(
    parsed: &ParseResult<Module>,
    binding: &SourceImport<'_>,
    target: EditorImport,
) -> ImportReferences {
    let tokens = reference_tokens(parsed);
    let mut precise = true;
    let spans = target
        .referenced_expressions
        .into_iter()
        .chain(target.referenced_types)
        .filter_map(|expression| {
            let start = expression.start;
            let Ok(index) = tokens.binary_search_by_key(&start, |token| token.span.start) else {
                if tokens.iter().any(|token| {
                    token.kind == TokenKind::StringLiteral
                        && token.span.start <= start
                        && expression.end <= token.span.end
                }) {
                    precise = false;
                }
                return None;
            };
            let first = &tokens[index];
            // 元ソースの位置を復元できなかった補間は編集対象にできない。
            if first.kind == TokenKind::StringLiteral {
                precise = false;
            }
            if first.lexeme.as_deref() != Some(binding.local.name.as_str()) {
                return None;
            }
            let matches = if target.namespace {
                tokens.get(index + 1).is_some_and(|token| {
                    matches!(token.kind, TokenKind::Dot | TokenKind::ColonColon)
                })
            } else {
                expression == first.span
            };
            matches.then_some((first.span.start, first.span.end))
        })
        .collect();
    let constructor_members = target
        .constructor_members
        .into_iter()
        .filter_map(|member| {
            let start = tokens
                .binary_search_by_key(&member.span.start, |token| token.span.start)
                .ok()?;
            let last = tokens[start..]
                .iter()
                .take_while(|token| token.span.start < member.span.end)
                .last()?;
            (last.span.start != member.span.start
                && last.span.end <= member.span.end
                && last.lexeme.as_deref() == Some(&member.spelling))
            .then_some((last.span.start, last.span.end, member.definition))
        })
        .collect();
    ImportReferences {
        spans,
        precise,
        type_origin: target
            .has_types
            .then_some((target.definition, target.package)),
        constructor_members,
    }
}

pub(super) fn reference_tokens(parsed: &ParseResult<Module>) -> Cow<'_, [Token]> {
    if parsed.interpolation_tokens().is_empty() {
        return Cow::Borrowed(&parsed.tokens);
    }
    let mut tokens = parsed.tokens.clone();
    tokens.extend(parsed.interpolation_tokens().iter().cloned());
    tokens.sort_by_key(|token| token.span.start);
    tokens.dedup_by_key(|token| token.span.start);
    Cow::Owned(tokens)
}

pub(super) fn qualified_import_root<'a>(
    tokens: &'a [Token],
    selected: &Token,
) -> Option<&'a Token> {
    let index = tokens
        .binary_search_by_key(&selected.span.start, |token| token.span.start)
        .ok()?;
    let mut root = index;
    while root >= 2
        && matches!(
            tokens[root - 1].kind,
            TokenKind::Dot | TokenKind::ColonColon
        )
        && is_identifier(&tokens[root - 2])
    {
        root -= 2;
    }
    (root != index).then_some(&tokens[root])
}

pub(super) fn identifier_at(tokens: &[Token], offset: usize) -> Option<&Token> {
    let offset = u32::try_from(offset).ok()?;
    tokens
        .iter()
        .find(|token| is_identifier(token) && token.span.start <= offset && offset < token.span.end)
        .or_else(|| {
            tokens
                .iter()
                .find(|token| is_identifier(token) && token.span.end == offset)
        })
}

pub(super) fn is_identifier(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::Identifier | TokenKind::UpperIdentifier
    )
}

pub(super) fn import_lsp_range(source: &str, span: Span) -> Option<Value> {
    let (start_line, start_char) = byte_offset_to_lsp_position(source, span.start as usize)?;
    let (end_line, end_char) = byte_offset_to_lsp_position(source, span.end as usize)?;
    Some(json!({
        "start": { "line": start_line, "character": start_char },
        "end": { "line": end_line, "character": end_char }
    }))
}
