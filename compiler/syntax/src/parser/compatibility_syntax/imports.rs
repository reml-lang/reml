//! Finds retired import spellings in syntactically identified use declarations.

use super::{occurrence, CompatibilitySyntaxOccurrence, FixKind};
use crate::parser::ast::{Module, UseTree};
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub(in crate::parser) fn index_import_compatibility(
    module: &Module,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
) -> Vec<CompatibilitySyntaxOccurrence> {
    let mut occurrences = Vec::new();
    for decl in &module.uses {
        let start = tokens.partition_point(|token| token.span.start < decl.span.start);
        let end = tokens.partition_point(|token| token.span.start < decl.span.end);
        let declaration = &tokens[start..end];
        let prefix_length = usize::from(decl.is_pub) + 1;
        let Some(path) = declaration.get(prefix_length..) else {
            continue;
        };
        occurrences.extend(legacy_origin(path, source, parse_complete));
        if matches!(
            decl.tree,
            UseTree::Item { .. } | UseTree::StaticItems { .. }
        ) {
            // The first token can be an absolute-path anchor. A static import's
            // separator is the first `::` after that token.
            if let Some(separator) = path
                .iter()
                .skip(1)
                .find(|token| token.kind == TokenKind::ColonColon)
            {
                occurrences.extend(occurrence(
                    "compat.path.import-slot",
                    separator.span,
                    source,
                    parse_complete,
                ));
            }
        }
    }
    occurrences
}

fn legacy_origin(
    path: &[Token],
    source: &str,
    parse_complete: bool,
) -> Option<CompatibilitySyntaxOccurrence> {
    let anchor = path.first()?;
    let span = anchor.span;
    if anchor.kind == TokenKind::ColonColon {
        return occurrence("compat.path.leading-colons", span, source, parse_complete);
    }
    let [_, separator, first, ..] = path else {
        return None;
    };
    if separator.kind != TokenKind::Dot {
        return None;
    }
    let id = match anchor.lexeme.as_deref()? {
        "root" => "compat.path.root-anchor",
        "builtin" => "compat.path.builtin-anchor",
        _ => return None,
    };
    let starts_with_std = first.lexeme.as_deref() == Some("std");
    let span = if id == "compat.path.builtin-anchor" && starts_with_std {
        Span::new(span.start, first.span.end)
    } else {
        span
    };
    let mut found = occurrence(id, span, source, parse_complete)?;
    // The absolute reader historically has overlapping standard and package paths under `std`.
    // Resolve those paths and a leading `::` before suggesting a concrete origin.
    match id {
        "compat.path.root-anchor" if !starts_with_std => {
            found.fix_kind = FixKind::TokenRewrite;
            found.fixit_safe = parse_complete;
        }
        "compat.path.builtin-anchor" if starts_with_std => {
            if found.spelling == "builtin.std" {
                found.fix_kind = FixKind::TokenRewrite;
                found.fixit_safe = parse_complete;
            }
        }
        _ => found.canonical_replacement = None,
    }
    Some(found)
}
