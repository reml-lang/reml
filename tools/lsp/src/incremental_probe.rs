//! Reuse metrics and an opt-in relative document session for incremental LSP parsing.
//!
//! Retains the original complete-line reuse estimate for compatibility. The opt-in
//! session uses reml_parse_plan relative Green v2 with validated UTF-16 edits, generations, and cache invalidation.

use std::{collections::HashMap, sync::Arc};

use reml_parse_plan::{
    incremental::{CanonicalEdit, EditLimits},
    relative_green::{RelativeEditRoute, RelativeRedSession},
};

use super::session::{
    lsp_range_to_byte_range, DidChangeTextDocumentParams, TextDocumentContentChangeEvent,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IncrementalLspRoute {
    Disabled,
    IncrementalLine,
    FullReplacement,
    InvalidRange,
    ClassifiedFallback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncrementalLspReport {
    pub route: IncrementalLspRoute,
    pub generation: u64,
    pub debug_oracle_checked: bool,
    pub cache_invalidated: bool,
}

#[derive(Clone)]
struct IncrementalLspDocument {
    session: RelativeRedSession,
    version: i64,
    semantic_tokens: Option<(u64, Vec<u32>)>,
    formatter_result: Option<(u64, serde_json::Value)>,
    last_report: IncrementalLspReport,
}

#[derive(Clone, Default)]
pub(crate) struct IncrementalLspStore {
    enabled: bool,
    documents: HashMap<String, IncrementalLspDocument>,
}

impl IncrementalLspStore {
    pub(crate) fn close(&mut self, uri: &str) {
        self.documents.remove(uri);
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.documents.clear();
        }
    }

    pub(crate) fn open(&mut self, uri: &str, version: i64, text: &str) {
        if !self.enabled {
            return;
        }
        let session = RelativeRedSession::from_lossless_lines(uri, Arc::from(text));
        self.documents.insert(
            uri.to_string(),
            IncrementalLspDocument {
                session,
                version,
                semantic_tokens: None,
                formatter_result: None,
                last_report: IncrementalLspReport {
                    route: IncrementalLspRoute::FullReplacement,
                    generation: 1,
                    debug_oracle_checked: true,
                    cache_invalidated: true,
                },
            },
        );
    }

    pub(crate) fn apply_change(
        &mut self,
        params: &DidChangeTextDocumentParams,
    ) -> IncrementalLspReport {
        if !self.enabled {
            return IncrementalLspReport {
                route: IncrementalLspRoute::Disabled,
                generation: 0,
                debug_oracle_checked: false,
                cache_invalidated: false,
            };
        }
        let uri = &params.text_document.uri;
        if !self.documents.contains_key(uri) {
            self.open(uri, params.text_document.version, "");
        }
        let document = self.documents.get_mut(uri).expect("opened above");
        let mut report = document.last_report.clone();
        for change in &params.content_changes {
            report = apply_change_event(&document.session, change);
            if matches!(
                report.route,
                IncrementalLspRoute::IncrementalLine | IncrementalLspRoute::FullReplacement
            ) {
                document.semantic_tokens = None;
                document.formatter_result = None;
            }
        }
        document.version = params.text_document.version;
        document.last_report = report.clone();
        report
    }

    pub(crate) fn synchronize(&mut self, uri: &str, version: i64, text: &str) -> bool {
        if !self.enabled {
            return true;
        }
        let matches = self
            .documents
            .get(uri)
            .is_some_and(|document| document.session.source().as_ref() == text);
        if !matches {
            self.open(uri, version, text);
        }
        matches
    }

    pub(crate) fn semantic_tokens(&self, uri: &str) -> Option<Vec<u32>> {
        let document = self.documents.get(uri)?;
        let generation = document.session.generation();
        document
            .semantic_tokens
            .as_ref()
            .filter(|(cached_generation, _)| *cached_generation == generation)
            .map(|(_, data)| data.clone())
    }

    pub(crate) fn store_semantic_tokens(&mut self, uri: &str, data: Vec<u32>) {
        if let Some(document) = self.documents.get_mut(uri) {
            document.semantic_tokens = Some((document.session.generation(), data));
        }
    }

    pub(crate) fn formatter_result(&self, uri: &str) -> Option<serde_json::Value> {
        let document = self.documents.get(uri)?;
        let generation = document.session.generation();
        document
            .formatter_result
            .as_ref()
            .filter(|(cached_generation, _)| *cached_generation == generation)
            .map(|(_, value)| value.clone())
    }

    pub(crate) fn store_formatter_result(&mut self, uri: &str, value: serde_json::Value) {
        if let Some(document) = self.documents.get_mut(uri) {
            document.formatter_result = Some((document.session.generation(), value));
        }
    }

    #[cfg(test)]
    pub(crate) fn last_report(&self, uri: &str) -> Option<&IncrementalLspReport> {
        self.documents
            .get(uri)
            .map(|document| &document.last_report)
    }
}

fn apply_change_event(
    session: &RelativeRedSession,
    change: &TextDocumentContentChangeEvent,
) -> IncrementalLspReport {
    let Some(range) = change.range else {
        let replacement = RelativeRedSession::from_lossless_lines(
            session.tree_snapshot().source_id.clone(),
            Arc::from(change.text.as_str()),
        );
        let tree = replacement.tree_snapshot();
        return match session.replace_tree(tree) {
            Ok(generation) => IncrementalLspReport {
                route: IncrementalLspRoute::FullReplacement,
                generation,
                debug_oracle_checked: true,
                cache_invalidated: true,
            },
            Err(_) => IncrementalLspReport {
                route: IncrementalLspRoute::ClassifiedFallback,
                generation: session.generation(),
                debug_oracle_checked: false,
                cache_invalidated: true,
            },
        };
    };
    let source = session.source();
    let Some((start, end)) = lsp_range_to_byte_range(&source, range) else {
        return IncrementalLspReport {
            route: IncrementalLspRoute::InvalidRange,
            generation: session.generation(),
            debug_oracle_checked: false,
            cache_invalidated: false,
        };
    };
    match session.apply_line_edit(
        &CanonicalEdit {
            range: reml_parse_plan::ByteSpan { start, end },
            replacement: change.text.clone(),
        },
        EditLimits::default(),
        true,
    ) {
        Ok(outcome) => IncrementalLspReport {
            route: match outcome.route {
                RelativeEditRoute::IncrementalLine => IncrementalLspRoute::IncrementalLine,
            },
            generation: outcome.generation,
            debug_oracle_checked: outcome.debug_oracle_checked,
            cache_invalidated: true,
        },
        Err(_) => IncrementalLspReport {
            route: IncrementalLspRoute::ClassifiedFallback,
            generation: session.generation(),
            debug_oracle_checked: false,
            cache_invalidated: true,
        },
    }
}

/// Byte ranges eligible for safe reuse at line boundaries after a single edit.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineReuseEstimate {
    /// Number of bytes in identical complete lines at the start of both documents.
    pub reusable_prefix_bytes: usize,
    /// Number of bytes in identical complete lines at the end of both documents.
    pub reusable_suffix_bytes: usize,
    /// The byte range to invalidate in the old document.
    pub invalidated_old: (usize, usize),
    /// The byte range to reparse in the new document.
    pub invalidated_new: (usize, usize),
}

#[cfg(test)]
impl LineReuseEstimate {
    /// Returns the fraction of the new document eligible for complete-line reuse.
    pub(crate) fn reusable_ratio(self, new_len: usize) -> f64 {
        if new_len == 0 {
            return 1.0;
        }
        (self.reusable_prefix_bytes + self.reusable_suffix_bytes) as f64 / new_len as f64
    }
}

/// Measures eligible reuse by shrinking the common byte ranges to UTF-8 and complete-line boundaries.
#[cfg(test)]
pub(crate) fn estimate_line_reuse(old: &str, new: &str) -> LineReuseEstimate {
    let raw_prefix = common_prefix_bytes(old, new);
    let prefix = old[..raw_prefix]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);

    let max_suffix = old.len().min(new.len()).saturating_sub(raw_prefix);
    let raw_suffix = common_suffix_bytes(old, new, max_suffix);
    let old_suffix_start = old.len() - raw_suffix;
    let new_suffix_start = new.len() - raw_suffix;
    let boundary_aligned = (old_suffix_start == 0 || old.as_bytes()[old_suffix_start - 1] == b'\n')
        && (new_suffix_start == 0 || new.as_bytes()[new_suffix_start - 1] == b'\n');
    let suffix = if boundary_aligned {
        raw_suffix
    } else {
        old[old_suffix_start..]
            .find('\n')
            .map_or(0, |newline| raw_suffix - newline - 1)
    };

    LineReuseEstimate {
        reusable_prefix_bytes: prefix,
        reusable_suffix_bytes: suffix,
        invalidated_old: (prefix, old.len() - suffix),
        invalidated_new: (prefix, new.len() - suffix),
    }
}

#[cfg(test)]
fn common_prefix_bytes(left: &str, right: &str) -> usize {
    left.char_indices()
        .zip(right.char_indices())
        .take_while(|((_, left), (_, right))| left == right)
        .last()
        .map_or(0, |((offset, ch), _)| offset + ch.len_utf8())
}

#[cfg(test)]
fn common_suffix_bytes(left: &str, right: &str, limit: usize) -> usize {
    let mut bytes = 0;
    for (left, right) in left.chars().rev().zip(right.chars().rev()) {
        if left != right || bytes + left.len_utf8() > limit {
            break;
        }
        bytes += left.len_utf8();
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::{estimate_line_reuse, IncrementalLspRoute, IncrementalLspStore};
    use crate::lsp::session::{
        DidChangeTextDocumentParams, Position, Range, TextDocumentContentChangeEvent,
        VersionedTextDocumentIdentifier,
    };

    #[test]
    fn unicode_edits_reuse_only_unchanged_complete_lines() {
        let old = "module Probe\nfn alpha() = 1\nfn label() = \"a😀b\"\nfn omega() = 3\n";
        let new = "module Probe\nfn alpha() = 1\nfn label() = \"a日本b\"\nfn omega() = 3\n";
        let estimate = estimate_line_reuse(old, new);

        assert_eq!(
            &old[..estimate.reusable_prefix_bytes],
            "module Probe\nfn alpha() = 1\n"
        );
        assert_eq!(
            &old[old.len() - estimate.reusable_suffix_bytes..],
            "fn omega() = 3\n"
        );
        assert_eq!(
            &old[estimate.invalidated_old.0..estimate.invalidated_old.1],
            "fn label() = \"a😀b\"\n"
        );
        assert_eq!(
            &new[estimate.invalidated_new.0..estimate.invalidated_new.1],
            "fn label() = \"a日本b\"\n"
        );
        assert!(estimate.reusable_ratio(new.len()) > 0.6);
    }

    #[test]
    fn identical_input_and_whole_line_replacement_preserve_reuse_boundaries() {
        let same = "fn answer() = 42\n";
        let unchanged = estimate_line_reuse(same, same);
        assert_eq!(unchanged.reusable_prefix_bytes, same.len());
        assert_eq!(unchanged.invalidated_new, (same.len(), same.len()));

        let replaced = estimate_line_reuse("fn a() = 1\n", "fn b() = 2\n");
        assert_eq!(replaced.reusable_prefix_bytes, 0);
        assert_eq!(replaced.reusable_suffix_bytes, 0);
        assert_eq!(replaced.reusable_ratio("fn b() = 2\n".len()), 0.0);
    }

    #[test]
    fn opt_in_session_applies_utf16_edits_to_relative_generations_and_invalidates_caches() {
        let uri = "file:///incremental.reml";
        let mut store = IncrementalLspStore::default();
        store.set_enabled(true);
        store.open(uri, 1, "fn label() = \"a😀b\"\nfn omega() = 3\n");
        store.store_semantic_tokens(uri, vec![1, 2, 3]);
        store.store_formatter_result(uri, serde_json::json!([{"cached":true}]));

        let report = store.apply_change(&DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri.to_string(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 0,
                        character: 15,
                    },
                    end: Position {
                        line: 0,
                        character: 17,
                    },
                }),
                range_length: Some(2),
                text: "日本".into(),
            }],
        });

        assert_eq!(report.route, IncrementalLspRoute::IncrementalLine);
        assert_eq!(report.generation, 2);
        assert!(report.debug_oracle_checked);
        assert!(report.cache_invalidated);
        assert!(store.semantic_tokens(uri).is_none());
        assert!(store.formatter_result(uri).is_none());
        assert!(store.synchronize(uri, 2, "fn label() = \"a日本b\"\nfn omega() = 3\n"));
        assert_eq!(store.last_report(uri), Some(&report));
    }

    #[test]
    fn opt_in_session_rejects_edits_inside_surrogates_without_mutating_state() {
        let uri = "file:///invalid.reml";
        let source = "let e = \"😀\";\n";
        let mut store = IncrementalLspStore::default();
        store.set_enabled(true);
        store.open(uri, 1, source);
        let report = store.apply_change(&DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri.to_string(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 0,
                        character: 10,
                    },
                    end: Position {
                        line: 0,
                        character: 11,
                    },
                }),
                range_length: Some(1),
                text: "X".into(),
            }],
        });
        assert_eq!(report.route, IncrementalLspRoute::InvalidRange);
        assert_eq!(report.generation, 1);
        assert!(!report.cache_invalidated);
        assert!(store.synchronize(uri, 2, source));
    }
}
