//! 型と同じ綴りの値を、型検査で解決した宣言ごとに名前変更する。

use super::{
    imports::{import_lsp_range, is_identifier},
    is_reml_keyword,
    project::{ProjectContext, WorkspaceSource},
};
use crate::{
    lsp::session::DocumentStore,
    parser::{
        ast::{DeclKind, ImplItem, Module, Param, PatternKind, TraitItemKind, Visibility},
        ParseResult,
    },
    token::Token,
    typeck::EditorLocalSymbols,
    Span,
};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) struct TypeDeclaration {
    pub(super) span: Span,
    pub(super) body: Span,
    public: bool,
}

pub(super) fn type_declaration(module: &Module, spelling: &str) -> Option<TypeDeclaration> {
    module.decls.iter().find_map(|decl| {
        let (name, body) = match &decl.kind {
            DeclKind::Type { decl } => (&decl.name, decl.span),
            DeclKind::Struct(decl) => (&decl.name, decl.span),
            DeclKind::Enum(decl) => (&decl.name, decl.span),
            _ => return None,
        };
        (name.name == spelling).then_some(TypeDeclaration {
            span: name.span,
            body,
            public: decl.visibility == Visibility::Public,
        })
    })
}

#[derive(PartialEq, Eq)]
enum Selection {
    Type,
    Value,
    ArgumentLabel,
}

pub(super) fn has_explicit_parameter_name(module: &Module, spelling: &str) -> bool {
    let matches = |parameters: &[Param]| {
        parameters.iter().any(|parameter| {
            parameter.external_label.as_ref().is_some_and(|label| {
                label.name == spelling
                    || matches!(&parameter.pattern.kind, PatternKind::Var(name) if name.name == spelling)
            })
        })
    };
    module.functions.iter().any(|function| matches(&function.params))
        || module.decls.iter().any(|decl| match &decl.kind {
            DeclKind::Fn { signature } => matches(&signature.params),
            DeclKind::Trait(declaration) => declaration.items.iter().any(|item| {
                matches!(&item.kind, TraitItemKind::Function { signature, .. } if matches(&signature.params))
            }),
            DeclKind::Impl(implementation) => implementation.items.iter().any(|item| match item {
                ImplItem::Function(function) => matches(&function.params),
                ImplItem::Decl(decl) => matches!(&decl.kind, DeclKind::Fn { signature } if matches(&signature.params)),
            }),
            _ => false,
        })
}

fn occurrences(
    symbols: EditorLocalSymbols,
    declaration: Option<TypeDeclaration>,
    selected: Span,
    spelling: &str,
) -> Option<(Selection, Vec<(Span, bool)>)> {
    if let Some(label) = symbols
        .argument_labels
        .iter()
        .find(|label| label.span == selected && label.definition_module.is_none())
    {
        return Some((
            Selection::ArgumentLabel,
            symbols
                .argument_labels
                .iter()
                .filter(|reference| {
                    reference.definition_module.is_none() && reference.binding == label.binding
                })
                .map(|reference| (reference.span, false))
                .collect(),
        ));
    }
    let type_references = declaration.map_or_else(HashSet::new, |declaration| {
        symbols
            .type_references
            .into_iter()
            .filter(|reference| {
                reference.definition_span == declaration.body
                    && reference.spelling == spelling
                    && reference.definition == spelling
            })
            .map(|reference| reference.span)
            .chain([declaration.span])
            .collect()
    });
    let mut local = symbols
        .value_references
        .iter()
        .filter(|reference| reference.span == selected);
    let binding = local.next();
    if local.any(|reference| Some(reference.binding) != binding.map(|reference| reference.binding))
    {
        return None;
    }
    let type_selected = type_references.contains(&selected);
    match (type_selected, binding) {
        (true, None) => Some((
            Selection::Type,
            type_references
                .into_iter()
                .map(|span| (span, false))
                .collect(),
        )),
        (false, Some(binding)) => Some((
            Selection::Value,
            symbols
                .value_references
                .iter()
                .filter(|reference| reference.binding == binding.binding)
                .map(|reference| (reference.span, reference.shorthand_field))
                .collect(),
        )),
        _ => None,
    }
}

pub(super) fn build_workspace_argument_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    token: &Token,
    new_name: &str,
) -> Option<Value> {
    let spelling = token.lexeme.as_deref()?;
    let (scope, sources, entry) = project.workspace_sources(documents, uri)?;
    let references = project.inspect_workspace_labels(&scope, &sources, entry, spelling)?;
    let selected = references
        .first()?
        .iter()
        .find(|reference| reference.span == token.span)?;
    let owner = selected
        .definition_module
        .as_deref()
        .unwrap_or(&sources[0].name);
    let binding = selected.binding;
    let edit = (|| {
        if spelling == new_name || !valid_replacement(new_name) {
            return None;
        }
        let mut updated_sources = Vec::with_capacity(sources.len());
        let mut expected = Vec::with_capacity(sources.len());
        let mut changes = serde_json::Map::new();
        let mut renamed_binding = None;
        for (source, sites) in sources.iter().zip(&references) {
            let mut spans = sites
                .iter()
                .filter(|reference| {
                    reference.binding == binding
                        && reference
                            .definition_module
                            .as_deref()
                            .unwrap_or(&source.name)
                            == owner
                })
                .map(|reference| reference.span)
                .collect::<Vec<_>>();
            spans.sort_unstable_by_key(|span| (span.start, span.end));
            spans.dedup();
            let mut text = String::new();
            let mut start = 0;
            let mut edits = Vec::with_capacity(spans.len());
            let mut renamed_spans = HashSet::new();
            for span in spans {
                let range = span.start as usize..span.end as usize;
                if source.text.get(range.clone())? != spelling {
                    return None;
                }
                text.push_str(source.text.get(start..range.start)?);
                let renamed_start = u32::try_from(text.len()).ok()?;
                text.push_str(new_name);
                let renamed = Span::new(renamed_start, u32::try_from(text.len()).ok()?);
                if source.name == owner && span == binding {
                    renamed_binding = Some(renamed);
                }
                renamed_spans.insert(renamed);
                edits.push(
                    json!({"range": import_lsp_range(&source.text, span)?, "newText": new_name}),
                );
                start = range.end;
            }
            text.push_str(source.text.get(start..)?);
            updated_sources.push(WorkspaceSource::new(source.uri.clone(), Cow::Owned(text))?);
            expected.push(renamed_spans);
            if !edits.is_empty() {
                changes.insert(source.uri.clone(), json!(edits));
            }
        }
        let renamed_binding = renamed_binding?;
        let resolved =
            project.inspect_workspace_labels(&scope, &updated_sources, entry, new_name)?;
        for ((source, sites), expected) in updated_sources.iter().zip(resolved).zip(expected) {
            let actual = sites
                .into_iter()
                .filter(|reference| {
                    reference.binding == renamed_binding
                        && reference
                            .definition_module
                            .as_deref()
                            .unwrap_or(&source.name)
                            == owner
                })
                .map(|reference| reference.span)
                .collect::<HashSet<_>>();
            if actual != expected {
                return None;
            }
        }
        Some(json!({"changes": changes}))
    })();
    Some(edit.unwrap_or(Value::Null))
}

fn valid_replacement(name: &str) -> bool {
    let lexed = crate::lexer::lex_source(name);
    let [token, _] = lexed.tokens.as_slice() else {
        return false;
    };
    name != "_"
        && !is_reml_keyword(name)
        && lexed.errors.is_empty()
        && is_identifier(token)
        && token.lexeme.as_deref() == Some(name)
}

pub(super) fn build_shorthand_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    parsed: &ParseResult<Module>,
    token: &Token,
    new_name: &str,
) -> Option<Value> {
    let source = &documents.get(uri)?.text;
    let spelling = token.lexeme.as_deref()?;
    let symbols = project.inspect_local_symbols(documents, uri, parsed, source, spelling)?;
    let (selection, ranges) = occurrences(symbols, None, token.span, spelling)?;
    if !ranges.iter().any(|(_, shorthand)| *shorthand) {
        return None;
    }
    // 同名衝突などで検査に失敗した場合、単純な一括置換には戻さない。
    if spelling == new_name || !parsed.diagnostics.is_empty() || !valid_replacement(new_name) {
        return Some(Value::Null);
    }
    Some(
        checked_edit(project, documents, uri, token, new_name, selection, ranges)
            .unwrap_or(Value::Null),
    )
}

pub(super) fn build_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    parsed: &ParseResult<Module>,
    token: &Token,
    declaration: Option<TypeDeclaration>,
    new_name: &str,
) -> Option<Value> {
    let source = &documents.get(uri)?.text;
    let spelling = token.lexeme.as_deref()?;
    if spelling == new_name || !parsed.diagnostics.is_empty() || !valid_replacement(new_name) {
        return None;
    }
    let symbols = project.inspect_local_symbols(documents, uri, parsed, source, spelling)?;
    let (selection, ranges) = occurrences(symbols, declaration, token.span, spelling)?;
    if let Some(declaration) =
        declaration.filter(|decl| selection == Selection::Type && decl.public)
    {
        return super::reexport_rename::build_public_type_edit(
            project,
            documents,
            uri,
            declaration.span,
            spelling,
            new_name,
        );
    }
    checked_edit(project, documents, uri, token, new_name, selection, ranges)
}

fn checked_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    token: &Token,
    new_name: &str,
    selection: Selection,
    mut ranges: Vec<(Span, bool)>,
) -> Option<Value> {
    let source = &documents.get(uri)?.text;
    let spelling = token.lexeme.as_deref()?;
    ranges.sort_unstable_by_key(|(span, _)| (span.start, span.end));

    let mut updated = String::new();
    let mut previous = 0;
    let mut renamed_selection = None;
    let mut renamed_spans = HashSet::new();
    let mut edits = Vec::new();
    for (span, shorthand) in ranges {
        let start = span.start as usize;
        let end = span.end as usize;
        if start < previous || source.get(start..end) != Some(spelling) {
            return None;
        }
        updated.push_str(source.get(previous..start)?);
        let replacement = if shorthand {
            format!("{spelling}: {new_name}")
        } else {
            new_name.to_owned()
        };
        updated.push_str(&replacement);
        let renamed = Span::new(
            u32::try_from(updated.len() - new_name.len()).ok()?,
            u32::try_from(updated.len()).ok()?,
        );
        if span == token.span {
            renamed_selection = Some(renamed);
        }
        renamed_spans.insert(renamed);
        edits.push(json!({"range": import_lsp_range(source, span)?, "newText": replacement}));
        previous = end;
    }
    updated.push_str(source.get(previous..)?);

    let parsed = crate::analysis::analyze_source(&updated);
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let declared = type_declaration(parsed.value.as_ref()?, new_name);
    let resolved = project.inspect_local_symbols(documents, uri, &parsed, &updated, new_name)?;
    let (renamed_kind, actual) = occurrences(resolved, declared, renamed_selection?, new_name)?;
    (selection == renamed_kind
        && renamed_spans == actual.into_iter().map(|(span, _)| span).collect())
    .then(|| json!({"changes": { uri: edits }}))
}
