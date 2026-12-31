//! 自パッケージの公開名を、導入元と利用側の別名を保って編集する。

use super::imports::{
    import_lsp_range, import_references, is_identifier, reference_tokens, source_imports,
    SourceImport, WorkspaceImportPath,
};
use super::local_rename::type_declaration;
use super::project::{ProjectContext, WorkspaceSource};
use crate::lsp::session::DocumentStore;
use crate::token::{Token, TokenKind};
use crate::typeck::env::EditorTypeReference;
use crate::typeck::EditorImport;
use crate::Span;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type Edits = BTreeMap<(u32, u32), String>;

struct Binding<'a> {
    source: SourceImport<'a>,
    path: Option<WorkspaceImportPath>,
}

impl Binding<'_> {
    fn target(&self) -> Option<&str> {
        self.path.as_ref().map(|path| path.target.as_str())
    }
}

struct WorkspacePaths<'a> {
    modules: BTreeSet<&'a str>,
    public_targets: BTreeMap<String, &'a str>,
}

impl WorkspacePaths<'_> {
    fn module(&self, written: &str) -> Option<String> {
        let mut path = written.to_owned();
        let mut visited = BTreeSet::new();
        loop {
            if self.modules.contains(path.as_str()) {
                return Some(path);
            }
            let (alias, target) = self
                .public_targets
                .iter()
                .filter(|(alias, _)| {
                    path == **alias
                        || path
                            .strip_prefix(alias.as_str())
                            .is_some_and(|tail| tail.starts_with('.'))
                })
                .max_by_key(|(alias, _)| alias.len())?;
            if !visited.insert(alias) {
                return None;
            }
            path = format!("{target}{}", &path[alias.len()..]);
        }
    }

    fn item(&self, written: &str) -> Option<String> {
        let (owner, name) = written.rsplit_once('.')?;
        Some(format!("{}.{name}", self.module(owner)?))
    }
}

pub(super) fn build_public_reexport_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    selected: Span,
    local_name: &str,
    new_name: &str,
) -> Option<Value> {
    build_workspace_edit(
        project,
        documents,
        uri,
        Origin::Reexport(selected),
        local_name,
        new_name,
    )
}

pub(super) fn build_public_type_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    declaration: Span,
    local_name: &str,
    new_name: &str,
) -> Option<Value> {
    build_workspace_edit(
        project,
        documents,
        uri,
        Origin::Type(declaration),
        local_name,
        new_name,
    )
}

#[derive(Clone, Copy)]
enum Origin {
    Reexport(Span),
    Type(Span),
}

fn build_workspace_edit(
    project: &ProjectContext,
    documents: &DocumentStore,
    uri: &str,
    origin: Origin,
    local_name: &str,
    new_name: &str,
) -> Option<Value> {
    let (scope, sources, entry) = project.workspace_sources(documents, uri)?;
    let bindings = sources
        .iter()
        .map(|source| {
            source_imports(source.module())
                .into_iter()
                .map(|binding| Binding {
                    path: binding.workspace_path(&source.name, &source.parsed),
                    source: binding,
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let owner = &sources[0];
    let initial = match origin {
        Origin::Reexport(selected) => {
            let mut selected_bindings = bindings[0].iter().filter(|binding| {
                binding.source.declaration.is_pub && binding.source.local.name == local_name
            });
            let binding = selected_bindings.next()?;
            if selected_bindings.next().is_some()
                || (binding.source.has_alias && selected == binding.source.definition.span)
            {
                return None;
            }
            Some((binding, selected))
        }
        Origin::Type(_) => {
            if type_declaration(owner.module(), new_name).is_some() {
                return None;
            }
            None
        }
    };
    let paths = WorkspacePaths {
        modules: sources.iter().map(|source| source.name.as_str()).collect(),
        public_targets: sources
            .iter()
            .zip(&bindings)
            .flat_map(|(source, bindings)| {
                bindings
                    .iter()
                    .filter(|binding| binding.source.declaration.is_pub)
                    .filter_map(|binding| {
                        Some((
                            format!("{}.{}", source.name, binding.source.local.name),
                            binding.target()?,
                        ))
                    })
            })
            .collect(),
    };
    let exported = format!("{}.{local_name}", owner.name);
    let mut renamed_paths = BTreeSet::from([exported.clone()]);
    loop {
        let additional = sources
            .iter()
            .zip(&bindings)
            .flat_map(|(source, bindings)| {
                let paths = &paths;
                bindings.iter().filter_map(move |binding| {
                    let imported = paths.item(binding.target()?)?;
                    (binding.source.declaration.is_pub && !binding.source.has_alias)
                        .then_some((source, binding, imported))
                })
            })
            .filter(|(_, _, imported)| renamed_paths.contains(imported))
            .map(|(source, binding, _)| format!("{}.{}", source.name, binding.source.local.name))
            .collect::<Vec<_>>();
        let count = renamed_paths.len();
        renamed_paths.extend(additional);
        if count == renamed_paths.len() {
            break;
        }
    }

    let mut changes = Map::new();
    let mut updated = Vec::with_capacity(sources.len());
    let type_references = match origin {
        Origin::Type(_) => Some(workspace_type_sites(
            project, &scope, &sources, entry, local_name, &exported,
        )?),
        Origin::Reexport(_) => None,
    };
    let mut expected_types = Vec::new();
    for (index, (source, bindings)) in sources.iter().zip(&bindings).enumerate() {
        let tokens = reference_tokens(&source.parsed);
        let mut edits = Edits::new();
        let type_sites = type_references
            .as_ref()
            .map(|references| &references[index]);
        if let (Origin::Type(declaration), Some(sites)) = (origin, type_sites) {
            if index == 0 {
                add_edit(&mut edits, declaration, new_name.to_owned())?;
            }
            for (span, (spelling, local)) in sites {
                if (*local && spelling == local_name)
                    || workspace_type_path(spelling, bindings, &paths)
                        .is_some_and(|path| renamed_paths.contains(&path))
                {
                    add_edit(&mut edits, Span::new(span.0, span.1), new_name.to_owned())?;
                }
            }
        }
        for path in bindings.iter().filter_map(|binding| binding.path.as_ref()) {
            for (written, span) in &path.qualifiers {
                if paths
                    .item(written)
                    .is_some_and(|path| renamed_paths.contains(&path))
                {
                    add_edit(&mut edits, *span, new_name.to_owned())?;
                }
            }
        }
        let candidates = bindings
            .iter()
            .filter_map(|binding| {
                let qualified = binding.target();
                let direct = qualified
                    .and_then(|path| paths.item(path))
                    .is_some_and(|path| renamed_paths.contains(&path));
                let namespace = qualified.and_then(|path| paths.module(path));
                let seed =
                    initial.filter(|(original, _)| index == 0 && std::ptr::eq(binding, *original));
                (direct || namespace.is_some() || seed.is_some())
                    .then_some((binding, direct, namespace, seed))
            })
            .collect::<Vec<_>>();
        if let Some(sites) = type_sites {
            for (binding, direct, _, _) in candidates {
                if direct {
                    add_edit(
                        &mut edits,
                        binding.source.definition.span,
                        new_name.to_owned(),
                    )?;
                    if !binding.source.has_alias {
                        for (&(start, end), (spelling, _)) in sites {
                            if spelling == &binding.source.local.name {
                                add_edit(&mut edits, Span::new(start, end), new_name.to_owned())?;
                            }
                        }
                    }
                }
            }
        } else if !candidates.is_empty() {
            let resolved = project.inspect_workspace_imports(&scope, &sources, index)?;
            for (binding, direct, namespace, seed) in candidates {
                let binding = &binding.source;
                if direct || seed.is_some() {
                    let resolved = resolved.get(&binding.local.name)?;
                    if !resolved.can_rename && !resolved.namespace {
                        return None;
                    }
                    if direct {
                        add_edit(&mut edits, binding.definition.span, new_name.to_owned())?;
                    }
                    if seed.is_some() || !binding.has_alias {
                        if tokens.iter().any(|token| {
                            is_identifier(token) && token.lexeme.as_deref() == Some(new_name)
                        }) {
                            return None;
                        }
                        let references =
                            import_references(&source.parsed, binding, resolved.clone());
                        if !references.precise
                            || seed.is_some_and(|(_, selected)| {
                                selected != binding.local.span
                                    && !references.spans.contains(&(selected.start, selected.end))
                            })
                        {
                            return None;
                        }
                        if seed.is_some() {
                            let public_name = if binding.has_alias {
                                new_name.to_owned()
                            } else {
                                format!("{local_name} as {new_name}")
                            };
                            add_edit(&mut edits, binding.local.span, public_name)?;
                        }
                        for (start, end) in references.spans {
                            add_edit(&mut edits, Span::new(start, end), new_name.to_owned())?;
                        }
                    }
                }
                if let Some(namespace) = namespace {
                    if let Some(import) = resolved
                        .get(&binding.local.name)
                        .filter(|import| import.namespace)
                    {
                        edit_namespace_members(
                            &mut edits,
                            &tokens,
                            binding,
                            import,
                            &namespace,
                            &paths,
                            &renamed_paths,
                            new_name,
                        )?;
                    }
                }
            }
        }
        if let Some(sites) = type_sites {
            expected_types.push(translated_sites(sites.keys().copied(), &edits)?);
        }
        let mut text = source.text.clone();
        if !edits.is_empty() {
            let requested = edits
                .iter()
                .map(|(&(start, end), new_text)| {
                    Some(json!({
                        "range": import_lsp_range(&source.text, Span::new(start, end))?,
                        "newText": new_text,
                    }))
                })
                .collect::<Option<Vec<_>>>()?;
            for ((start, end), replacement) in edits.into_iter().rev() {
                let range = start as usize..end as usize;
                text.get(range.clone())?;
                text.to_mut().replace_range(range, &replacement);
            }
            changes.insert(source.uri.clone(), json!(requested));
        }
        updated.push(WorkspaceSource::new(source.uri.clone(), text)?);
    }
    if changes.is_empty() {
        return None;
    }
    if type_references.is_some() {
        let renamed = format!("{}.{new_name}", owner.name);
        let actual = workspace_type_sites(project, &scope, &updated, entry, new_name, &renamed)?;
        if !actual
            .iter()
            .map(|sites| sites.keys().copied())
            .zip(expected_types)
            .all(|(sites, expected)| sites.eq(expected))
        {
            return None;
        }
    } else if !project.check_workspace(&scope, &sources, entry)
        || !project.check_workspace(&scope, &updated, entry)
    {
        return None;
    }
    Some(json!({ "changes": changes }))
}

type TypeSites = BTreeMap<(u32, u32), (String, bool)>;

fn workspace_type_sites(
    project: &ProjectContext,
    scope: &std::path::Path,
    sources: &[WorkspaceSource<'_>],
    entry: usize,
    local_name: &str,
    definition: &str,
) -> Option<Vec<TypeSites>> {
    let local_declaration = type_declaration(sources.first()?.module(), local_name)?;
    let definition = crate::typeck::source_visible_name(definition.to_owned());
    project
        .inspect_workspace_types(scope, sources, entry)?
        .into_iter()
        .zip(sources)
        .enumerate()
        .map(|(index, (references, source))| {
            let tokens = reference_tokens(&source.parsed);
            references
                .into_iter()
                .filter_map(|reference| {
                    let local = index == 0
                        && reference.definition == local_name
                        && reference.definition_span == local_declaration.body;
                    (local || reference.definition == definition).then(|| {
                        let span = type_name_token(&tokens, &reference)?;
                        Some(((span.start, span.end), (reference.spelling, local)))
                    })
                })
                .collect()
        })
        .collect()
}

fn type_name_token(tokens: &[Token], reference: &EditorTypeReference) -> Option<Span> {
    let span = reference.path_span();
    let mut index = tokens
        .binary_search_by_key(&span.start, |token| token.span.start)
        .ok()?;
    let mut names = reference
        .spelling
        .split(['.', ':'])
        .filter(|name| !name.is_empty());
    if tokens[index].lexeme.as_deref() != names.next() {
        return None;
    }
    for name in names {
        let separator = tokens.get(index + 1)?;
        let member = tokens.get(index + 2)?;
        if !matches!(separator.kind, TokenKind::Dot | TokenKind::ColonColon)
            || member.lexeme.as_deref() != Some(name)
        {
            return None;
        }
        index += 2;
    }
    let token = &tokens[index];
    (token.span.end <= span.end && is_identifier(token)).then_some(token.span)
}

fn workspace_type_path(
    spelling: &str,
    bindings: &[Binding<'_>],
    paths: &WorkspacePaths<'_>,
) -> Option<String> {
    let spelling = spelling.replace("::", ".");
    if let Some(path) = spelling
        .strip_prefix("package.")
        .or_else(|| spelling.strip_prefix("root."))
    {
        return paths.item(path);
    }
    let (root, member) = spelling.split_once('.')?;
    if let Some(namespace) = bindings
        .iter()
        .find(|binding| binding.source.local.name == root)
        .and_then(Binding::target)
        .and_then(|path| paths.module(path))
    {
        return paths.item(&format!("{namespace}.{member}"));
    }
    paths.item(&spelling)
}

fn translated_sites(
    sites: impl Iterator<Item = (u32, u32)>,
    edits: &Edits,
) -> Option<Vec<(u32, u32)>> {
    let mut changes = edits.iter().peekable();
    let mut shift = 0;
    let mut translated = Vec::new();
    for (start, end) in sites {
        while let Some(&(&(left, right), replacement)) = changes.peek() {
            if right > start {
                break;
            }
            shift += i64::try_from(replacement.len()).ok()? - i64::from(right - left);
            changes.next();
        }
        let after_start = i64::from(start) + shift;
        let width = match changes.peek() {
            Some(&(&(left, right), replacement)) if (left, right) == (start, end) => {
                i64::try_from(replacement.len()).ok()?
            }
            Some(&(&(left, _), _)) if left < end => return None,
            _ => i64::from(end - start),
        };
        translated.push((
            u32::try_from(after_start).ok()?,
            u32::try_from(after_start + width).ok()?,
        ));
    }
    Some(translated)
}

#[expect(
    clippy::too_many_arguments,
    reason = "導入の型検査結果と同じ文書のトークンを照合する"
)]
fn edit_namespace_members(
    edits: &mut Edits,
    tokens: &[Token],
    binding: &SourceImport<'_>,
    import: &EditorImport,
    namespace: &str,
    paths: &WorkspacePaths<'_>,
    renamed_paths: &BTreeSet<String>,
    new_name: &str,
) -> Option<()> {
    for span in import
        .referenced_expressions
        .iter()
        .chain(&import.referenced_types)
    {
        let Ok(start) = tokens.binary_search_by_key(&span.start, |token| token.span.start) else {
            continue;
        };
        if tokens[start].lexeme.as_deref() != Some(&binding.local.name) {
            continue;
        }
        let mut written = namespace.to_owned();
        for selection in tokens[start + 1..].chunks_exact(2) {
            let [dot, member] = selection else {
                unreachable!()
            };
            if dot.kind != TokenKind::Dot || member.span.end > span.end || !is_identifier(member) {
                break;
            }
            written.push('.');
            written.push_str(member.lexeme.as_deref()?);
            if paths
                .item(&written)
                .is_some_and(|path| renamed_paths.contains(&path))
            {
                add_edit(edits, member.span, new_name.to_owned())?;
                break;
            }
        }
    }
    Some(())
}

fn add_edit(edits: &mut Edits, span: Span, replacement: String) -> Option<()> {
    if let Some(previous) = edits.insert((span.start, span.end), replacement.clone()) {
        if previous != replacement {
            return None;
        }
    }
    Some(())
}
