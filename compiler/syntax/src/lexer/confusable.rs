//! 同じソースに出現する異なる識別子の字形を比較する。

use std::collections::{hash_map::Entry, HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

use crate::diagnostic::{
    DiagnosticDomain, DiagnosticSeverity, DiagnosticSpanLabel, FrontendDiagnostic,
};
use crate::span::Span;
use crate::token::{Token, TokenKind};

use super::CONFUSABLE_WARN_CODE;

#[path = "confusable_tables.rs"]
mod tables;

pub(super) fn warn_confusable_names(tokens: &[Token], warnings: &mut Vec<FrontendDiagnostic>) {
    let mut seen_names = HashSet::new();
    let mut first_by_skeleton = HashMap::new();
    for token in tokens {
        if !matches!(
            token.kind,
            TokenKind::Identifier | TokenKind::UpperIdentifier
        ) {
            continue;
        }
        let Some(name) = token.lexeme.as_deref() else {
            continue;
        };
        if !seen_names.insert(name) {
            continue;
        }
        match first_by_skeleton.entry(skeleton(name)) {
            Entry::Vacant(entry) => {
                entry.insert((name, token.span));
            }
            Entry::Occupied(entry) => {
                let &(other, other_span) = entry.get();
                warnings.push(confusable_name_warning(name, token.span, other, other_span));
            }
        }
    }
}

fn confusable_name_warning(
    name: &str,
    span: Span,
    other: &str,
    other_span: Span,
) -> FrontendDiagnostic {
    let mut diagnostic = FrontendDiagnostic::new(format!(
        "`{name}` は別の識別子 `{other}` と字形がよく似ています"
    ))
    .with_severity(DiagnosticSeverity::Warning)
    .with_domain(DiagnosticDomain::Security)
    .with_code(CONFUSABLE_WARN_CODE)
    .with_span(span);
    diagnostic.push_code("unicode.confusable");
    diagnostic.add_secondary_span(DiagnosticSpanLabel::new(
        Some(other_span),
        Some(format!("比較対象の識別子 `{other}`")),
    ));
    diagnostic
}

// UTS #39 の internalSkeleton。名前解決では元の NFC の綴りを使う。
fn skeleton(name: &str) -> String {
    let mut mapped = String::with_capacity(name.len());
    for scalar in name.nfd().filter(|&scalar| !is_default_ignorable(scalar)) {
        match tables::CONFUSABLES.binary_search_by_key(&scalar, |&(source, _)| source) {
            Ok(index) => mapped.push_str(tables::CONFUSABLES[index].1),
            Err(_) => mapped.push(scalar),
        }
    }
    mapped.nfd().collect()
}

fn is_default_ignorable(scalar: char) -> bool {
    let ranges = tables::DEFAULT_IGNORABLE;
    let index = ranges.partition_point(|&(_, end)| end < scalar);
    ranges.get(index).is_some_and(|&(start, _)| start <= scalar)
}
