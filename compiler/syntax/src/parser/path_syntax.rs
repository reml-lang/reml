//! Syntax index for paths and member selection in RCLP-D013 PMW-1.
//!
//! Preserves separator spans and canonical profile entries while the semantic AST folds
//! qualified names into single identifiers. The PMW-2 resolver uses this structure as input.

use serde::Serialize;

use crate::{
    parser::ast::{Module, UseDecl},
    span::Span,
    token::{Token, TokenKind},
};

pub(super) const LEGACY_TYPE_OWNER_SEPARATOR: &str = "compat.path.generic-type-owner-separator";
pub(super) const LEGACY_SELECTION_SEPARATOR: &str = "compat.path.selection-separator";
pub(super) const LEGACY_IMPLICIT_USE: &str = "compat.path.implicit-domain";
pub(super) const LEGACY_MODULE_COLONS: &str = "compat.path.module-leading-colons";
pub(super) const LEGACY_MODULE_IMPORT_ANCHOR: &str = "compat.path.module-import-anchor";

/// Records whether a syntax node came from canonical or compatibility input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PathSyntaxProvenance {
    /// Canonical syntax.
    Canonical {
        /// The corresponding canonical profile entry.
        canonical_entry_id: String,
    },
    /// Reader-only compatibility syntax.
    Compatibility {
        /// The profile entry for the compatibility spelling.
        compatibility_entry_id: String,
        /// The canonical replacement entry, if it can be determined unambiguously.
        canonical_entry_id: Option<String>,
    },
}

/// Lookup domain of a module path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModulePathAnchorSyntax {
    Root,
    Builtin,
    Package {
        alias: String,
        alias_span: Span,
    },
    Self_,
    Super {
        depth: u32,
    },
    /// A path with no explicit domain that the current reader accepts.
    Implicit,
}

/// A path segment and its source span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathSegmentSyntax {
    pub name: String,
    pub span: Span,
}

/// A module path in a `module` or `use` position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModulePathSyntax {
    pub anchor: ModulePathAnchorSyntax,
    pub anchor_span: Option<Span>,
    pub segments: Vec<PathSegmentSyntax>,
    pub separator_spans: Vec<Span>,
    pub span: Span,
    pub provenance: PathSyntaxProvenance,
}

impl ModulePathSyntax {
    pub fn runtime_profile_package(&self) -> Option<&'static str> {
        let [root, domain, ..] = self.segments.as_slice() else {
            return None;
        };
        reml_contracts::stdlib::v3::runtime_profile_package(&root.name, &domain.name)
    }

    /// モジュール名の修正では、宣言名に付いた旧起点だけを指す。
    pub fn compatibility_span(&self) -> Span {
        if matches!(&self.provenance, PathSyntaxProvenance::Compatibility { compatibility_entry_id, .. }
            if matches!(compatibility_entry_id.as_str(), LEGACY_MODULE_COLONS | LEGACY_MODULE_IMPORT_ANCHOR))
        {
            return self.anchor_span.unwrap_or(self.span);
        }
        self.span
    }
}

/// A selection connecting an owner and an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectionSyntax {
    pub owner_span: Span,
    pub separator_span: Span,
    pub item: PathSegmentSyntax,
    pub span: Span,
    pub provenance: PathSyntaxProvenance,
}

/// The syntactic role of a path or member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "syntax", rename_all = "snake_case")]
pub enum PathSyntaxNode {
    ModulePath(ModulePathSyntax),
    StaticSelect(SelectionSyntax),
    ValueMember(SelectionSyntax),
    TypeOwner(SelectionSyntax),
    WitnessOwner(SelectionSyntax),
    EffectOperation(SelectionSyntax),
}

/// 配布用の宣言に含まれる、項目選択の区切りを正準表記に揃える。
pub fn canonicalize_selection_paths(mut source: String) -> String {
    if !source.contains("::") {
        return source;
    }
    let tokens = crate::lexer::lex_source(&source).tokens;
    let mut spans = index_path_syntax(&tokens, &source)
        .into_iter()
        .filter_map(|path| {
            let selection = match path {
                PathSyntaxNode::StaticSelect(selection) | PathSyntaxNode::TypeOwner(selection) => {
                    selection
                }
                _ => return None,
            };
            match selection.provenance {
                PathSyntaxProvenance::Compatibility {
                    compatibility_entry_id,
                    ..
                } if matches!(
                    compatibility_entry_id.as_str(),
                    LEGACY_SELECTION_SEPARATOR | LEGACY_TYPE_OWNER_SEPARATOR
                ) =>
                {
                    Some(selection.separator_span)
                }
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    spans.sort_unstable_by_key(|span| std::cmp::Reverse(span.start));
    spans.dedup();
    for span in spans {
        source.replace_range(span.start as usize..span.end as usize, ".");
    }
    source
}

/// Returns the use declarations whose explicit origin is a dependency alias.
pub fn dependency_use_declarations<'a>(
    module: &'a Module,
    paths: &'a [PathSyntaxNode],
) -> impl Iterator<Item = (&'a UseDecl, &'a ModulePathSyntax)> + 'a {
    module.uses.iter().filter_map(|declaration| {
        paths.iter().find_map(|node| match node {
            PathSyntaxNode::ModulePath(path)
                if matches!(&path.anchor, ModulePathAnchorSyntax::Package { .. })
                    && path.span.start >= declaration.span.start
                    && path.span.end <= declaration.span.end =>
            {
                Some((declaration, path))
            }
            _ => None,
        })
    })
}

/// Builds a lossless syntax index for paths from lexer tokens.
pub fn index_path_syntax(tokens: &[Token], source: &str) -> Vec<PathSyntaxNode> {
    let mut nodes = Vec::new();
    let mut module_separators = vec![false; tokens.len()];
    let mut effect_owners = vec![None; tokens.len()];

    for index in 0..tokens.len() {
        match tokens[index].kind {
            TokenKind::KeywordModule | TokenKind::KeywordUse => {
                let module_declaration = tokens[index].kind == TokenKind::KeywordModule;
                if let Some((path, separator_indices)) =
                    parse_module_path(tokens, source, index + 1, module_declaration)
                {
                    for separator_index in separator_indices {
                        module_separators[separator_index] = true;
                    }
                    nodes.push(PathSyntaxNode::ModulePath(path));
                }
            }
            TokenKind::KeywordPerform => {
                if let Some(separator) = effect_operation_separator(tokens, index + 1) {
                    effect_owners[separator] = Some(tokens[index + 1].span.start);
                }
            }
            _ => {}
        }
    }

    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::ColonColon if !module_separators[index] => {
                let Some(item) = tokens
                    .get(index + 1)
                    .and_then(|token| segment(token, source))
                else {
                    continue;
                };
                let Some(previous) = index.checked_sub(1).and_then(|i| tokens.get(i)) else {
                    continue;
                };
                if let Some(owner_start) = effect_owners[index] {
                    nodes.push(PathSyntaxNode::EffectOperation(SelectionSyntax {
                        owner_span: Span::new(owner_start, previous.span.end),
                        separator_span: token.span,
                        span: Span::new(owner_start, item.span.end),
                        item,
                        provenance: canonical("path.effect.operation"),
                    }));
                    continue;
                }
                let (owner_start, kind, provenance) = owner_start_and_kind(tokens, source, index);
                let owner_span = Span::new(owner_start, previous.span.end);
                let selection = SelectionSyntax {
                    owner_span,
                    separator_span: token.span,
                    span: Span::new(owner_span.start, item.span.end),
                    item,
                    provenance: match kind {
                        SelectionKind::Type => {
                            compatibility(LEGACY_TYPE_OWNER_SEPARATOR, "path.generic-type.owner")
                        }
                        SelectionKind::Static => {
                            compatibility(LEGACY_SELECTION_SEPARATOR, "path.static.slot")
                        }
                        SelectionKind::Witness => provenance,
                    },
                };
                nodes.push(match kind {
                    SelectionKind::Static => PathSyntaxNode::StaticSelect(selection),
                    SelectionKind::Type => PathSyntaxNode::TypeOwner(selection),
                    SelectionKind::Witness => PathSyntaxNode::WitnessOwner(selection),
                });
            }
            TokenKind::Dot if !module_separators[index] => {
                let (Some(previous), Some(item)) = (
                    index.checked_sub(1).and_then(|i| tokens.get(i)),
                    tokens
                        .get(index + 1)
                        .and_then(|token| segment(token, source)),
                ) else {
                    continue;
                };
                let (owner_start, kind, provenance) = owner_start_and_kind(tokens, source, index);
                let type_owner = matches!(kind, SelectionKind::Type);
                let owner_span = if type_owner {
                    Span::new(owner_start, previous.span.end)
                } else {
                    previous.span
                };
                let selection = SelectionSyntax {
                    owner_span,
                    separator_span: token.span,
                    span: Span::new(owner_span.start, item.span.end),
                    item,
                    provenance: if type_owner {
                        provenance
                    } else {
                        canonical("path.runtime.member")
                    },
                };
                nodes.push(if type_owner {
                    PathSyntaxNode::TypeOwner(selection)
                } else {
                    PathSyntaxNode::ValueMember(selection)
                });
            }
            _ => {}
        }
    }

    nodes.sort_by_key(|node| match node {
        PathSyntaxNode::ModulePath(path) => path.span.start,
        PathSyntaxNode::StaticSelect(selection)
        | PathSyntaxNode::ValueMember(selection)
        | PathSyntaxNode::TypeOwner(selection)
        | PathSyntaxNode::EffectOperation(selection)
        | PathSyntaxNode::WitnessOwner(selection) => selection.span.start,
    });
    nodes
}

fn effect_operation_separator(tokens: &[Token], mut owner: usize) -> Option<usize> {
    // Only the separator immediately before the operation name belongs to `perform`.
    while let Some([_, separator, _, next]) = tokens.get(owner..owner + 4) {
        if !matches!(separator.kind, TokenKind::Dot | TokenKind::ColonColon) {
            break;
        }
        if next.kind == TokenKind::LParen {
            return (separator.kind == TokenKind::ColonColon).then_some(owner + 1);
        }
        owner += 2;
    }
    None
}

fn parse_module_path(
    tokens: &[Token],
    source: &str,
    mut index: usize,
    module_declaration: bool,
) -> Option<(ModulePathSyntax, Vec<usize>)> {
    let first = tokens.get(index)?;
    let mut separator_indices = Vec::new();
    let mut segments = Vec::new();
    let mut anchor_span = None;
    let (anchor, provenance) = if first.kind == TokenKind::ColonColon {
        anchor_span = Some(first.span);
        separator_indices.push(index);
        index += 1;
        (
            ModulePathAnchorSyntax::Root,
            PathSyntaxProvenance::Compatibility {
                compatibility_entry_id: "compat.path.leading-colons".into(),
                canonical_entry_id: None,
            },
        )
    } else if !module_declaration && token_text(first, source) == "std" {
        anchor_span = Some(first.span);
        segments.push(segment(first, source)?);
        index += 1;
        (
            ModulePathAnchorSyntax::Builtin,
            canonical("path.anchor.builtin"),
        )
    } else if !module_declaration
        && token_text(first, source) == "package"
        && matches!(tokens.get(index + 1), Some(token) if token.kind == TokenKind::Dot)
    {
        anchor_span = Some(first.span);
        index += 1;
        (ModulePathAnchorSyntax::Root, canonical("path.anchor.root"))
    } else if !module_declaration
        && token_text(first, source) == "root"
        && matches!(tokens.get(index + 1), Some(token) if token.kind == TokenKind::Dot)
    {
        anchor_span = Some(first.span);
        index += 1;
        (
            ModulePathAnchorSyntax::Root,
            PathSyntaxProvenance::Compatibility {
                compatibility_entry_id: "compat.path.root-anchor".into(),
                canonical_entry_id: Some("path.anchor.root".into()),
            },
        )
    } else if !module_declaration
        && token_text(first, source) == "builtin"
        && matches!(tokens.get(index + 1), Some(token) if token.kind == TokenKind::Dot)
    {
        anchor_span = Some(first.span);
        index += 1;
        (
            ModulePathAnchorSyntax::Builtin,
            PathSyntaxProvenance::Compatibility {
                compatibility_entry_id: "compat.path.builtin-anchor".into(),
                canonical_entry_id: Some("path.anchor.builtin".into()),
            },
        )
    } else if token_text(first, source) == "package"
        && tokens
            .get(index + 1)
            .is_some_and(|token| token.kind == TokenKind::LParen)
    {
        let lparen = tokens.get(index + 1)?;
        let alias_token = tokens.get(index + 2)?;
        let rparen = tokens.get(index + 3)?;
        if lparen.kind != TokenKind::LParen || rparen.kind != TokenKind::RParen {
            return None;
        }
        let alias = segment(alias_token, source)?;
        anchor_span = Some(Span::new(first.span.start, rparen.span.end));
        index += 4;
        (
            ModulePathAnchorSyntax::Package {
                alias: alias.name,
                alias_span: alias.span,
            },
            canonical("path.anchor.package"),
        )
    } else if first.kind == TokenKind::KeywordSelf {
        anchor_span = Some(first.span);
        index += 1;
        (ModulePathAnchorSyntax::Self_, canonical("path.anchor.self"))
    } else if first.kind == TokenKind::KeywordSuper {
        let mut depth = 1;
        anchor_span = Some(first.span);
        index += 1;
        while matches!(tokens.get(index), Some(token) if token.kind == TokenKind::Dot)
            && matches!(tokens.get(index + 1), Some(token) if token.kind == TokenKind::KeywordSuper)
        {
            separator_indices.push(index);
            depth += 1;
            anchor_span = Some(Span::new(first.span.start, tokens[index + 1].span.end));
            index += 2;
        }
        (
            ModulePathAnchorSyntax::Super { depth },
            canonical("path.anchor.super"),
        )
    } else {
        segments.push(segment(first, source)?);
        index += 1;
        let provenance = if module_declaration {
            canonical("path.module.descend")
        } else {
            PathSyntaxProvenance::Compatibility {
                compatibility_entry_id: LEGACY_IMPLICIT_USE.into(),
                canonical_entry_id: None,
            }
        };
        (ModulePathAnchorSyntax::Implicit, provenance)
    };

    if segments.is_empty()
        && anchor_span.is_some()
        && matches!(tokens.get(index), Some(token) if token.kind == TokenKind::Dot)
    {
        separator_indices.push(index);
        index += 1;
    }
    if segments.is_empty() {
        if let Some(item) = tokens.get(index).and_then(|token| segment(token, source)) {
            segments.push(item);
            index += 1;
        } else if !module_declaration
            || !matches!(
                anchor,
                ModulePathAnchorSyntax::Self_ | ModulePathAnchorSyntax::Super { .. }
            )
        {
            return None;
        }
    }
    while matches!(tokens.get(index), Some(token) if token.kind == TokenKind::Dot) {
        let Some(next) = tokens
            .get(index + 1)
            .and_then(|token| segment(token, source))
        else {
            break;
        };
        separator_indices.push(index);
        segments.push(next);
        index += 2;
    }
    let import_separator = (!module_declaration
        && tokens
            .get(index)
            .is_some_and(|token| token.kind == TokenKind::ColonColon))
    .then_some(index);

    let start = anchor_span
        .map(|span| span.start)
        .or_else(|| segments.first().map(|segment| segment.span.start))?;
    let end = segments
        .last()
        .map(|segment| segment.span.end)
        .or(anchor_span.map(|span| span.end))?;
    let provenance = if module_declaration && anchor_span.is_some() {
        PathSyntaxProvenance::Compatibility {
            compatibility_entry_id: if first.kind == TokenKind::ColonColon {
                LEGACY_MODULE_COLONS
            } else {
                LEGACY_MODULE_IMPORT_ANCHOR
            }
            .into(),
            canonical_entry_id: None,
        }
    } else {
        provenance
    };
    let separator_spans = separator_indices
        .iter()
        .map(|index| tokens[*index].span)
        .collect();
    // Import diagnostics track this slot separately from expression selection.
    separator_indices.extend(import_separator);
    Some((
        ModulePathSyntax {
            anchor,
            anchor_span,
            segments,
            separator_spans,
            span: Span::new(start, end),
            provenance,
        },
        separator_indices,
    ))
}

#[derive(Clone, Copy)]
enum SelectionKind {
    Static,
    Type,
    Witness,
}

fn owner_start_and_kind(
    tokens: &[Token],
    source: &str,
    separator_index: usize,
) -> (u32, SelectionKind, PathSyntaxProvenance) {
    let previous_index = separator_index - 1;
    if tokens[previous_index].kind == TokenKind::RParen {
        if let Some(open_index) = matching_open_paren(tokens, previous_index) {
            if let Some(keyword_index) = open_index.checked_sub(1) {
                let keyword = token_text(&tokens[keyword_index], source);
                if keyword == "type" {
                    return (
                        tokens[keyword_index].span.start,
                        SelectionKind::Type,
                        canonical("path.generic-type.owner"),
                    );
                }
                if keyword == "via" {
                    return (
                        tokens[keyword_index].span.start,
                        SelectionKind::Witness,
                        canonical("path.witness.owner"),
                    );
                }
            }
        }
    }
    if tokens[previous_index].kind == TokenKind::Gt {
        if let Some(open_index) = matching_open_angle(tokens, previous_index) {
            if tokens[open_index..=previous_index]
                .iter()
                .any(|token| token.kind == TokenKind::KeywordAs)
            {
                return (
                    tokens[open_index].span.start,
                    SelectionKind::Witness,
                    PathSyntaxProvenance::Compatibility {
                        compatibility_entry_id: "compat.path.rust-projection".into(),
                        canonical_entry_id: Some("path.witness.owner".into()),
                    },
                );
            }
        }
    }
    (
        tokens[previous_index].span.start,
        SelectionKind::Static,
        canonical("path.static.slot"),
    )
}

fn matching_open_paren(tokens: &[Token], close_index: usize) -> Option<usize> {
    matching_open(tokens, close_index, TokenKind::LParen, TokenKind::RParen)
}

fn matching_open_angle(tokens: &[Token], close_index: usize) -> Option<usize> {
    matching_open(tokens, close_index, TokenKind::Lt, TokenKind::Gt)
}

fn matching_open(
    tokens: &[Token],
    close_index: usize,
    open: TokenKind,
    close: TokenKind,
) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..=close_index).rev() {
        if tokens[index].kind == close {
            depth += 1;
        } else if tokens[index].kind == open {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn segment(token: &Token, source: &str) -> Option<PathSegmentSyntax> {
    matches!(
        token.kind,
        TokenKind::Identifier
            | TokenKind::UpperIdentifier
            | TokenKind::KeywordSelf
            | TokenKind::KeywordSuper
            | TokenKind::KeywordMut
            | TokenKind::KeywordActor
            | TokenKind::KeywordUse
            | TokenKind::KeywordNew
            | TokenKind::KeywordThen
            | TokenKind::KeywordMatch
            | TokenKind::KeywordJoin
            | TokenKind::KeywordAwait
            | TokenKind::KeywordSpawn
            | TokenKind::KeywordYield
            | TokenKind::KeywordTest
            | TokenKind::KeywordExpect
            | TokenKind::KeywordRequire
    )
    .then(|| PathSegmentSyntax {
        name: token_text(token, source).to_string(),
        span: token.span,
    })
}

fn token_text<'a>(token: &Token, source: &'a str) -> &'a str {
    source
        .get(token.span.start as usize..token.span.end as usize)
        .unwrap_or_default()
}

fn canonical(entry_id: &str) -> PathSyntaxProvenance {
    PathSyntaxProvenance::Canonical {
        canonical_entry_id: entry_id.into(),
    }
}

fn compatibility(alias_id: &str, canonical_id: &str) -> PathSyntaxProvenance {
    PathSyntaxProvenance::Compatibility {
        compatibility_entry_id: alias_id.into(),
        canonical_entry_id: Some(canonical_id.into()),
    }
}
