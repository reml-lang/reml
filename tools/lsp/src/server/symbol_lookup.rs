//! Finds identifiers and AST declarations using only borrowed source and module nodes.
use super::positions::lsp_position_to_byte_offset;
use crate::parser::ast::{
    Decl, DeclKind, EnumDecl, Module, PatternKind, TraitDecl, TraitItemKind, TypeDecl, TypeDeclBody,
};
use crate::typeck::TypecheckDriver;
use crate::Span;

/// Extracts the identifier at the given position.
pub(super) fn extract_identifier_at_position(
    text: &str,
    line_zero_based: u32,
    character_zero_based: u32,
) -> Option<String> {
    let offset = lsp_position_to_byte_offset(text, line_zero_based, character_zero_based)?;
    let (start, end) = selected_identifier_range(text, offset)?;
    Some(text[start..end].to_string())
}

/// 型検査が解決した字句スコープから、選択位置の値束縛を宣言した名前を探す。
///
/// 引数とパターン束縛が対象。最上位の関数や型などは `None` を返すため、
/// 呼び出し側は `find_definition_span` で探す。
pub(super) fn find_local_definition_span(
    module: &Module,
    symbol: &str,
    selected: Span,
) -> Option<Span> {
    let symbols = TypecheckDriver::inspect_local_symbols(module, symbol, true)?;
    let binding = symbols
        .value_references
        .iter()
        .find(|reference| reference.span == selected)?
        .binding;
    symbols
        .value_references
        .iter()
        .filter(|reference| {
            reference.binding == binding
                && binding.start <= reference.span.start
                && reference.span.end <= binding.end
        })
        .map(|reference| reference.span)
        .min_by_key(|span| span.start)
}

/// Finds the definition span for an identifier in the AST.
pub(super) fn find_definition_span(module: &Module, symbol: &str) -> Option<Span> {
    for function in &module.functions {
        if function.binding_key() == symbol || function.name.name == symbol {
            return Some(function.name.span);
        }
    }
    for decl in &module.decls {
        if let Some(span) = declaration_definition_span(decl, symbol) {
            return Some(span);
        }
    }
    None
}

pub(super) fn trait_item_name_span(item: &crate::parser::ast::TraitItem) -> (&str, Span) {
    match &item.kind {
        TraitItemKind::Function { signature, .. } => (&signature.name.name, signature.name.span),
        TraitItemKind::AssociatedConst { name, .. }
        | TraitItemKind::AssociatedType { name, .. } => (&name.name, name.span),
    }
}

/// 識別子の後続に使える文字（`XID_Continue`。`_` を含む）かを調べる。
fn is_ident_char(ch: char) -> bool {
    unicode_ident::is_xid_continue(ch)
}

/// カーソル位置、またはその直前にある識別子のバイト範囲を返す。
pub(super) fn selected_identifier_range(text: &str, offset: usize) -> Option<(usize, usize)> {
    let offset = offset.min(text.len());
    let before = text.get(..offset)?;
    let start = before.trim_end_matches(is_ident_char).len();
    let after = &text[offset..];
    let end = text.len() - after.trim_start_matches(is_ident_char).len();
    let first = text[start..end].chars().next()?;
    (first == '_' || unicode_ident::is_xid_start(first)).then_some((start, end))
}

fn type_definition_span(decl: &TypeDecl, symbol: &str) -> Option<Span> {
    if decl.name.name == symbol {
        return Some(decl.name.span);
    }
    if let Some(TypeDeclBody::Sum { variants }) = &decl.body {
        for variant in variants {
            if variant.name.name == symbol {
                return Some(variant.name.span);
            }
        }
    }

    None
}

fn enum_definition_span(decl: &EnumDecl, symbol: &str) -> Option<Span> {
    if decl.name.name == symbol {
        return Some(decl.name.span);
    }
    for variant in &decl.variants {
        if variant.name.name == symbol {
            return Some(variant.name.span);
        }
    }

    None
}

fn trait_definition_span(decl: &TraitDecl, symbol: &str) -> Option<Span> {
    if decl.name.name == symbol {
        return Some(decl.name.span);
    }
    for item in &decl.items {
        let (name, span) = trait_item_name_span(item);
        if name == symbol {
            return Some(span);
        }
    }

    None
}

fn declaration_definition_span(decl: &Decl, symbol: &str) -> Option<Span> {
    match &decl.kind {
        DeclKind::Let { pattern, .. } | DeclKind::Var { pattern, .. } => {
            if let PatternKind::Var(ident) = &pattern.kind {
                if ident.name == symbol {
                    return Some(ident.span);
                }
            }
        }
        DeclKind::Const { name, .. } => {
            if name.name == symbol {
                return Some(name.span);
            }
        }
        DeclKind::Fn { signature } => {
            if signature.binding_key() == symbol || signature.name.name == symbol {
                return Some(signature.name.span);
            }
        }
        DeclKind::Type { decl } => {
            if let Some(span) = type_definition_span(decl, symbol) {
                return Some(span);
            }
        }
        DeclKind::Struct(decl) => {
            if decl.name.name == symbol {
                return Some(decl.name.span);
            }
        }
        DeclKind::Enum(decl) => {
            if let Some(span) = enum_definition_span(decl, symbol) {
                return Some(span);
            }
        }
        DeclKind::Trait(decl) => {
            if let Some(span) = trait_definition_span(decl, symbol) {
                return Some(span);
            }
        }
        _ => {}
    }
    None
}

/// Extracts identifier words and their starting byte offsets from a line.
pub(super) fn scan_identifier_words(line: &str) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, ch) in line.char_indices() {
        if is_ident_char(ch) {
            start.get_or_insert(index);
        } else if let Some(start) = start.take() {
            words.push((start, &line[start..index]));
        }
    }
    if let Some(start) = start {
        words.push((start, &line[start..]));
    }
    words
}

/// Converts a byte column to a UTF-16 column.
pub(super) fn byte_column_to_utf16_column(line: &str, byte_column: usize) -> usize {
    line[..byte_column.min(line.len())]
        .chars()
        .map(char::len_utf16)
        .sum()
}
