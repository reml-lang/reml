//! Text document state for an LSP session.
//!
//! Synchronizes document contents through `didOpen`, `didChange`, and `didSave`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde::Deserialize;

use crate::diagnostic::json::source_utf8_offset;
use crate::parser::{ast::Module, ParseResult, ParserOptions, RunConfig, SyntaxRecoveryLimits};
use crate::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

const TYPECHECK_CACHE_MAX_ENTRIES: usize = 64;

#[derive(Clone)]
struct CachedTypecheckEntry {
    version: i64,
    text_len: usize,
    text_hash: (u64, u64),
    syntax_limits: SyntaxRecoveryLimits,
    report: Rc<TypecheckReport>,
}

thread_local! {
    static TYPECHECK_CACHE: RefCell<HashMap<String, CachedTypecheckEntry>> =
        RefCell::new(HashMap::new());
}

fn double_fnv1a(text: &str) -> (u64, u64) {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for &b in text.as_bytes() {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= u64::from(b.rotate_left(3));
        h2 = h2.wrapping_mul(0x9e3779b97f4a7c15);
    }
    (h1, h2)
}

/// Parameters for `textDocument/didOpen`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DidOpenTextDocumentParams {
    /// The opened document.
    pub text_document: TextDocumentItem,
}

/// The document item received by `didOpen`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDocumentItem {
    /// The document URI.
    pub uri: String,
    /// The language identifier.
    pub language_id: String,
    /// The document version.
    pub version: i64,
    /// The document text.
    pub text: String,
}

/// Parameters for `textDocument/didChange`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DidChangeTextDocumentParams {
    /// The identifier of the changed document.
    pub text_document: VersionedTextDocumentIdentifier,
    /// The change events in order.
    pub content_changes: Vec<TextDocumentContentChangeEvent>,
}

/// A versioned document identifier.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionedTextDocumentIdentifier {
    /// The document URI.
    pub uri: String,
    /// The document version after the change.
    pub version: i64,
}

/// A change event from `didChange`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDocumentContentChangeEvent {
    /// The replaced range. `None` replaces the entire document.
    pub range: Option<Range>,
    /// Length of the original range in UTF-16 code units, accepted for compatibility.
    pub range_length: Option<u32>,
    /// The replacement text.
    pub text: String,
}

/// Parameters for `textDocument/didSave`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DidSaveTextDocumentParams {
    /// The identifier of the saved document.
    pub text_document: TextDocumentIdentifier,
    /// The full text supplied by some clients. Replaces the stored text when present.
    pub text: Option<String>,
}

/// A document identifier containing only its URI.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TextDocumentIdentifier {
    /// The document URI.
    pub uri: String,
}

/// Parameters for `textDocument/hover`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
    /// The cursor position.
    pub position: Position,
}

/// Parameters for `textDocument/completion`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
    /// The cursor position.
    pub position: Position,
}

/// Parameters for `textDocument/definition`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
    /// The cursor position.
    pub position: Position,
}

/// Parameters for `textDocument/rename`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
    /// The cursor position.
    pub position: Position,
    /// The new identifier name.
    pub new_name: String,
}

/// Parameters for `textDocument/formatting`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormattingParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
}

/// Parameters for `textDocument/rangeFormatting`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeFormattingParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
    /// The range to format.
    pub range: Range,
}

/// Parameters for `textDocument/codeAction`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeActionParams {
    /// The target document identifier.
    pub text_document: TextDocumentIdentifier,
    /// The range for the code action.
    pub range: Range,
}

/// Parameters for `workspace/executeCommand`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteCommandParams {
    /// The ID of the command to execute.
    pub command: String,
    /// The command arguments.
    pub arguments: Option<Vec<serde_json::Value>>,
}

/// A zero-based LSP position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Position {
    /// The line number.
    pub line: u32,
    /// The column in UTF-16 code units.
    pub character: u32,
}

/// An LSP range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Range {
    /// The start position.
    pub start: Position,
    /// The end position.
    pub end: Position,
}

/// Document state held in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenDocument {
    /// The document URI.
    pub uri: String,
    /// The language identifier.
    pub language_id: Option<String>,
    /// The current document version.
    pub version: i64,
    /// The current document text.
    pub text: String,
    /// The last version for which a save notification was accepted.
    pub last_saved_version: Option<i64>,
    /// この文書の構文診断と回復の上限。
    pub syntax_limits: SyntaxRecoveryLimits,
}

impl OpenDocument {
    /// 現在の文書をセッションの構文解析上限で解析する。
    pub fn parse(&self) -> ParseResult<Module> {
        let run_config = RunConfig::default();
        let mut options = ParserOptions::from_run_config(&run_config);
        options.syntax_limits = self.syntax_limits;
        crate::analysis::analyze_with_options(&self.text, options, run_config, None)
    }

    /// Reuses the single-module `TypecheckReport` for unchanged `(uri, version, text, syntax_limits)`.
    pub(crate) fn infer_module_cached(&self, module: &Module) -> Rc<TypecheckReport> {
        let text_hash = double_fnv1a(&self.text);
        let text_len = self.text.len();
        if let Some(hit) = TYPECHECK_CACHE.with(|cache| {
            let cache = cache.borrow();
            let entry = cache.get(&self.uri)?;
            if entry.version == self.version
                && entry.text_len == text_len
                && entry.text_hash == text_hash
                && entry.syntax_limits == self.syntax_limits
            {
                Some(Rc::clone(&entry.report))
            } else {
                None
            }
        }) {
            return hit;
        }
        let report = Rc::new(TypecheckDriver::infer_module(
            Some(module),
            &TypecheckConfig::default(),
        ));
        TYPECHECK_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.len() >= TYPECHECK_CACHE_MAX_ENTRIES && !cache.contains_key(&self.uri) {
                cache.clear();
            }
            cache.insert(
                self.uri.clone(),
                CachedTypecheckEntry {
                    version: self.version,
                    text_len,
                    text_hash,
                    syntax_limits: self.syntax_limits,
                    report: Rc::clone(&report),
                },
            );
        });
        report
    }
}

/// Store of document states indexed by URI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocumentStore {
    documents: HashMap<String, OpenDocument>,
    revision: u64,
    syntax_limits: SyntaxRecoveryLimits,
}

impl DocumentStore {
    /// Creates an empty document store.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set_syntax_limits(&mut self, limits: SyntaxRecoveryLimits) {
        self.syntax_limits = limits;
        for document in self.documents.values_mut() {
            document.syntax_limits = limits;
        }
    }

    /// Handles `didOpen` and initializes the document state.
    pub fn apply_did_open(&mut self, params: DidOpenTextDocumentParams) {
        self.revision += 1;
        let doc = params.text_document;
        self.documents.insert(
            doc.uri.clone(),
            OpenDocument {
                uri: doc.uri,
                language_id: Some(doc.language_id),
                version: doc.version,
                text: doc.text,
                last_saved_version: None,
                syntax_limits: self.syntax_limits,
            },
        );
    }

    pub(crate) fn accepts_change(&self, uri: &str, version: i64) -> bool {
        self.documents
            .get(uri)
            .is_none_or(|document| version > document.version)
    }

    /// 新しい文書版の `didChange` を適用する。
    pub fn apply_did_change(&mut self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri;
        let version = params.text_document.version;
        if !self.accepts_change(&uri, version) {
            return;
        }
        self.revision += 1;
        let entry = self
            .documents
            .entry(uri.clone())
            .or_insert_with(|| OpenDocument {
                uri,
                language_id: None,
                version,
                text: String::new(),
                last_saved_version: None,
                syntax_limits: self.syntax_limits,
            });

        for change in params.content_changes {
            apply_content_change(&mut entry.text, &change);
        }
        entry.version = version;
    }

    /// Handles `didSave` and updates the saved version.
    pub fn apply_did_save(&mut self, params: DidSaveTextDocumentParams) {
        self.revision += 1;
        let uri = params.text_document.uri;
        let entry = self
            .documents
            .entry(uri.clone())
            .or_insert_with(|| OpenDocument {
                uri,
                language_id: None,
                version: 0,
                text: String::new(),
                last_saved_version: None,
                syntax_limits: self.syntax_limits,
            });
        if let Some(text) = params.text {
            entry.text = text;
        }
        entry.last_saved_version = Some(entry.version);
    }

    /// Returns the document state for the URI.
    pub fn get(&self, uri: &str) -> Option<&OpenDocument> {
        self.documents.get(uri)
    }

    pub(crate) fn close(&mut self, uri: &str) {
        self.documents.remove(uri);
        self.revision += 1;
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Lists the stored documents in ascending URI order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &OpenDocument)> {
        let mut entries = self.documents.iter().collect::<Vec<_>>();
        entries.sort_by(|(left, _), (right, _)| left.cmp(right));
        entries.into_iter()
    }

    /// Returns the number of stored documents.
    pub fn len(&self) -> usize {
        self.documents.len()
    }

    /// Returns whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty()
    }
}

/// Applies a single change event to the document text.
fn apply_content_change(text: &mut String, change: &TextDocumentContentChangeEvent) {
    match change.range {
        Some(range) => {
            if let Some((start, end)) = lsp_range_to_byte_range(text, range) {
                text.replace_range(start..end, &change.text);
            }
        }
        None => {
            *text = change.text.clone();
        }
    }
}

/// Converts an LSP range with UTF-16 columns to a UTF-8 byte range.
pub(crate) fn lsp_range_to_byte_range(text: &str, range: Range) -> Option<(usize, usize)> {
    let start = source_utf8_offset(text, range.start.line, range.start.character)?;
    let end = source_utf8_offset(text, range.end.line, range.end.character)?;
    if start > end {
        return None;
    }
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::{
        apply_content_change, DidChangeTextDocumentParams, DidOpenTextDocumentParams,
        DidSaveTextDocumentParams, DocumentStore, Position, Range, TextDocumentContentChangeEvent,
        VersionedTextDocumentIdentifier,
    };
    use crate::{lsp::incremental_probe::estimate_line_reuse, parser::ParserDriver};

    #[test]
    fn document_store_updates_open_change_and_save() {
        let mut store = DocumentStore::new();
        let open: DidOpenTextDocumentParams = serde_json::from_str(
            r#"{
                "textDocument":{
                    "uri":"file:///main.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"let name = \"Reml\";\n"
                }
            }"#,
        )
        .expect("didOpen params should decode");
        store.apply_did_open(open);

        store.apply_did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: "file:///main.reml".to_string(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 0,
                        character: 12,
                    },
                    end: Position {
                        line: 0,
                        character: 16,
                    },
                }),
                range_length: None,
                text: "LSP".to_string(),
            }],
        });
        store.apply_did_save(DidSaveTextDocumentParams {
            text_document: super::TextDocumentIdentifier {
                uri: "file:///main.reml".to_string(),
            },
            text: None,
        });

        let doc = store
            .get("file:///main.reml")
            .expect("document should exist after didOpen");
        assert_eq!(doc.version, 2);
        assert_eq!(doc.text, "let name = \"LSP\";\n");
        assert_eq!(doc.last_saved_version, Some(2));
    }

    #[test]
    fn did_change_range_supports_utf16_column() {
        let mut store = DocumentStore::new();
        let open: DidOpenTextDocumentParams = serde_json::from_str(
            r#"{
                "textDocument":{
                    "uri":"file:///emoji.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"let e = \"😀\";\n"
                }
            }"#,
        )
        .expect("didOpen params should decode");
        store.apply_did_open(open);

        store.apply_did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: "file:///emoji.reml".to_string(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 0,
                        character: 9,
                    },
                    end: Position {
                        line: 0,
                        character: 11,
                    },
                }),
                range_length: None,
                text: "A".to_string(),
            }],
        });

        let doc = store
            .get("file:///emoji.reml")
            .expect("document should exist after didChange");
        assert_eq!(doc.text, "let e = \"A\";\n");
    }

    #[test]
    fn invalid_utf16_range_preserves_document_text() {
        let original = "let e = \"😀\";\n";
        let mut text = original.to_string();
        apply_content_change(
            &mut text,
            &TextDocumentContentChangeEvent {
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
                text: "X".to_string(),
            },
        );
        assert_eq!(
            text, original,
            "surrogate pair内部の範囲はfail closedにする"
        );

        for range in [
            Range {
                start: Position {
                    line: 4,
                    character: 0,
                },
                end: Position {
                    line: 4,
                    character: 1,
                },
            },
            Range {
                start: Position {
                    line: 0,
                    character: 11,
                },
                end: Position {
                    line: 0,
                    character: 9,
                },
            },
        ] {
            apply_content_change(
                &mut text,
                &TextDocumentContentChangeEvent {
                    range: Some(range),
                    range_length: None,
                    text: "broken".to_string(),
                },
            );
            assert_eq!(text, original);
        }
    }

    #[test]
    fn parsing_after_utf16_edits_matches_batch_parsing() {
        let old = "module Probe\nfn alpha() = 1\nfn label() = \"a😀b\"\nfn omega() = 3\n";
        let expected = "module Probe\nfn alpha() = 1\nfn label() = \"a日本b\"\nfn omega() = 3\n";
        let mut store = DocumentStore::new();
        store.apply_did_open(DidOpenTextDocumentParams {
            text_document: super::TextDocumentItem {
                uri: "file:///incremental-probe.reml".to_string(),
                language_id: "reml".to_string(),
                version: 1,
                text: old.to_string(),
            },
        });
        store.apply_did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: "file:///incremental-probe.reml".to_string(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: Some(Range {
                    start: Position {
                        line: 2,
                        character: 15,
                    },
                    end: Position {
                        line: 2,
                        character: 17,
                    },
                }),
                range_length: Some(2),
                text: "日本".to_string(),
            }],
        });

        let document = store
            .get("file:///incremental-probe.reml")
            .expect("edited document should exist");
        let edited = &document.text;
        assert_eq!(edited, expected);
        let session_parse = document.parse();
        let batch_parse = ParserDriver::parse(expected);
        assert_eq!(
            format!("{:?}", session_parse.value),
            format!("{:?}", batch_parse.value)
        );
        assert_eq!(
            format!("{:?}", session_parse.diagnostics),
            format!("{:?}", batch_parse.diagnostics)
        );

        let estimate = estimate_line_reuse(old, edited);
        assert!(estimate.reusable_prefix_bytes > 0);
        assert!(estimate.reusable_suffix_bytes > 0);
        assert!(estimate.reusable_ratio(edited.len()) > 0.6);
    }

    #[test]
    fn did_change_preserves_the_document_and_revision_for_stale_versions() {
        let uri = "file:///versioned.reml";
        let mut store = DocumentStore::new();
        store.apply_did_open(DidOpenTextDocumentParams {
            text_document: super::TextDocumentItem {
                uri: uri.to_string(),
                language_id: "reml".to_string(),
                version: 3,
                text: "let value = 3".to_string(),
            },
        });
        let revision = store.revision();
        for version in [2, 3] {
            store.apply_did_change(DidChangeTextDocumentParams {
                text_document: VersionedTextDocumentIdentifier {
                    uri: uri.to_string(),
                    version,
                },
                content_changes: vec![TextDocumentContentChangeEvent {
                    range: None,
                    range_length: None,
                    text: "let value = 0".to_string(),
                }],
            });
        }
        let document = store.get(uri).expect("文書は開いたまま");
        assert_eq!(document.version, 3);
        assert_eq!(document.text, "let value = 3");
        assert_eq!(store.revision(), revision);
    }

    #[test]
    fn infer_module_cached_reuses_report_until_document_changes() {
        let uri = "file:///typecheck_cache_test.reml";
        let mut store = DocumentStore::new();
        store.apply_did_open(DidOpenTextDocumentParams {
            text_document: super::TextDocumentItem {
                uri: uri.to_string(),
                language_id: "reml".to_string(),
                version: 1,
                text: "pub fn add(x: Int, y: Int) -> Int = x + y\n".to_string(),
            },
        });
        let doc_v1 = store.get(uri).unwrap();
        let mod_v1 = doc_v1.parse().value.unwrap();
        let first = doc_v1.infer_module_cached(&mod_v1);
        let second = doc_v1.infer_module_cached(&mod_v1);
        assert!(std::rc::Rc::ptr_eq(&first, &second));

        store.apply_did_change(DidChangeTextDocumentParams {
            text_document: VersionedTextDocumentIdentifier {
                uri: uri.to_string(),
                version: 2,
            },
            content_changes: vec![TextDocumentContentChangeEvent {
                range: None,
                range_length: None,
                text: "pub fn add(x: Int, y: Int) -> Int = x + y + 1\n".to_string(),
            }],
        });
        let doc_v2 = store.get(uri).unwrap();
        let mod_v2 = doc_v2.parse().value.unwrap();
        let third = doc_v2.infer_module_cached(&mod_v2);
        assert!(!std::rc::Rc::ptr_eq(&first, &third));
    }
}
