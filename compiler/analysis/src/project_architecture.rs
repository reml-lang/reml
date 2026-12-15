//! CLIとLSPから共通で使う構造検査の走査と構文インデックス。

use crate::parser::index_adapter::syntax_index_input_from_module;
use crate::parser::ParserDriver;
use crate::{lexer::lex_source, token::TokenKind};
use reml_syntax::architecture::{
    build_project_graph, evaluate_architecture, ArchitectureGraph, ArchitectureGraphStatus,
    ArchitecturePolicy, ArchitectureProblem, ArchitectureReport,
};
use reml_syntax::index::{
    extract_project_items_from_ast, SyntaxIndexDiagnostic, SyntaxIndexFile, SyntaxLineMap,
    SyntaxParseState,
};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_ARCHITECTURE_DEPTH: usize = 18;
pub const MAX_ARCHITECTURE_FILES: usize = 5_000;
pub const MAX_ARCHITECTURE_FILE_BYTES: u64 = 512 * 1024;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".tmp",
    ".next",
    ".turbo",
    "dist",
    "node_modules",
    "out",
    "target",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArchitectureCollection {
    pub graph: ArchitectureGraph,
    pub scanned_file_count: usize,
    pub skipped_large_file_count: usize,
    pub truncated: bool,
}

impl ArchitectureCollection {
    pub fn evaluate(mut self, policy: &ArchitecturePolicy, now: u64) -> ArchitectureReport {
        if self.truncated || self.skipped_large_file_count > 0 {
            self.graph.status = ArchitectureGraphStatus::Incomplete;
            self.graph.problems.push(ArchitectureProblem {
                code: "architecture.graph.incomplete".into(),
                message: format!(
                    "探索範囲を確定できません（上限到達 {}、サイズ超過 {}件）",
                    self.truncated, self.skipped_large_file_count
                ),
                path: None,
                line: None,
                column: None,
                rule_id: None,
            });
        }
        evaluate_architecture(self.graph, policy, now)
    }
}

#[derive(Default)]
struct CollectionState {
    entry_count: usize,
    scanned_file_count: usize,
    skipped_large_file_count: usize,
    truncated: bool,
    files: Vec<SyntaxIndexFile>,
}

pub fn collect_project_architecture(root: &Path) -> Result<ArchitectureCollection, String> {
    collect_architecture_with_overlays(root, BTreeMap::new())
}

pub fn collect_architecture_with_overlays(
    root: &Path,
    mut overlays: BTreeMap<PathBuf, &str>,
) -> Result<ArchitectureCollection, String> {
    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("architecture.input.unavailable: {error}"))?;
    if !canonical_root.is_dir() {
        return Err("architecture.input.invalid: project root must be a directory".into());
    }
    let mut state = CollectionState::default();
    collect_directory(
        &canonical_root,
        &canonical_root,
        0,
        &mut overlays,
        &mut state,
    )?;
    for (path, source) in overlays {
        let Ok(relative) = path.strip_prefix(&canonical_root) else {
            continue;
        };
        if path.exists()
            || relative.components().any(|component| match component {
                Component::Normal(name) => name
                    .to_str()
                    .is_some_and(|name| IGNORED_DIRS.contains(&name)),
                _ => true,
            })
            || path.extension().and_then(|value| value.to_str()) != Some("reml")
        {
            continue;
        }
        if state.entry_count >= MAX_ARCHITECTURE_FILES
            || relative.components().count() > MAX_ARCHITECTURE_DEPTH
        {
            state.truncated = true;
            continue;
        }
        state.entry_count += 1;
        state.scanned_file_count += 1;
        state.add_source(&path, &canonical_root, source)?;
    }
    Ok(ArchitectureCollection {
        graph: build_project_graph(state.files),
        scanned_file_count: state.scanned_file_count,
        skipped_large_file_count: state.skipped_large_file_count,
        truncated: state.truncated,
    })
}

fn collect_directory(
    current: &Path,
    root: &Path,
    depth: usize,
    overlays: &mut BTreeMap<PathBuf, &str>,
    state: &mut CollectionState,
) -> Result<(), String> {
    if depth >= MAX_ARCHITECTURE_DEPTH || state.entry_count >= MAX_ARCHITECTURE_FILES {
        state.truncated = true;
        return Ok(());
    }
    let mut entries = fs::read_dir(current)
        .map_err(|error| format!("architecture.input.unavailable: {error}"))?
        .take(MAX_ARCHITECTURE_FILES - state.entry_count + 1)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("architecture.input.unavailable: {error}"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if state.entry_count >= MAX_ARCHITECTURE_FILES {
            state.truncated = true;
            break;
        }
        state.entry_count += 1;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("architecture.input.unavailable: {error}"))?;
        if metadata.file_type().is_symlink() {
            overlays.remove(&path);
            continue;
        }
        if metadata.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !IGNORED_DIRS.contains(&name.as_str()) {
                collect_directory(&path, root, depth + 1, overlays, state)?;
            }
            continue;
        }
        state.scanned_file_count += 1;
        if !metadata.is_file() || path.extension().and_then(|value| value.to_str()) != Some("reml")
        {
            continue;
        }
        if let Some(source) = overlays.remove(&path) {
            state.add_source(&path, root, source)?;
            continue;
        }
        if metadata.len() > MAX_ARCHITECTURE_FILE_BYTES {
            state.skipped_large_file_count += 1;
            continue;
        }
        let mut source = String::new();
        fs::File::open(&path)
            .and_then(|file| {
                file.take(MAX_ARCHITECTURE_FILE_BYTES + 1)
                    .read_to_string(&mut source)
            })
            .map_err(|error| format!("architecture.input.unavailable: {error}"))?;
        state.add_source(&path, root, &source)?;
    }
    Ok(())
}

impl CollectionState {
    fn add_source(&mut self, path: &Path, root: &Path, source: &str) -> Result<(), String> {
        if source.len() as u64 > MAX_ARCHITECTURE_FILE_BYTES {
            self.skipped_large_file_count += 1;
        } else {
            self.files
                .push(index_source(source, &relative_path(path, root)?));
        }
        Ok(())
    }
}

fn relative_path(path: &Path, root: &Path) -> Result<String, String> {
    path.strip_prefix(root)
        .map(|value| value.to_string_lossy().replace('\\', "/"))
        .map_err(|_| "architecture.input.escape: source path escaped project root".into())
}

pub fn index_source(source: &str, path: &str) -> SyntaxIndexFile {
    let parsed = ParserDriver::parse(source);
    let complete = parsed.value.is_some() && !parsed.recovered && parsed.diagnostics.is_empty();
    let mut input = parsed
        .value
        .as_ref()
        .map(|module| syntax_index_input_from_module(path, module));
    let mut problems = Vec::new();
    if !complete {
        let lines = SyntaxLineMap::new(source);
        let spans: Vec<_> = parsed
            .diagnostics
            .iter()
            .filter_map(|item| item.primary_span())
            .collect();
        for token in lex_source(source)
            .tokens
            .into_iter()
            .filter(|token| token.kind == TokenKind::KeywordUse)
        {
            let before = &source[..token.span.start as usize];
            let prefix = before.rsplit('\n').next().unwrap_or_default().trim();
            if !matches!(prefix, "" | "pub") {
                continue;
            }
            let position = lines.span_position(reml_syntax::index::SyntaxSpan {
                start: token.span.start,
                end: token.span.end,
            });
            let declaration = parsed.value.as_ref().and_then(|module| {
                module.uses.iter().find(|declaration| {
                    declaration.span.start <= token.span.start
                        && token.span.end <= declaration.span.end
                })
            });
            let at_error = declaration.is_none_or(|declaration| {
                spans.iter().any(|span| {
                    declaration.span.start <= span.end && span.start <= declaration.span.end
                })
            });
            if !at_error {
                continue;
            }
            if let (Some(declaration), Some(input)) = (declaration, input.as_mut()) {
                input.imports.retain(|import| {
                    !(declaration.span.start <= import.span.start
                        && import.span.start < declaration.span.end)
                });
            }
            problems.push(SyntaxIndexDiagnostic {
                code: Some("architecture.dependency.pending".into()),
                message: "use の構文が不完全なため依存の判定を保留しました".into(),
                line: position.line.saturating_add(1),
                column: position.column.saturating_add(1),
            });
        }
    }
    let mut indexed = input.map_or_else(
        || SyntaxIndexFile {
            path: path.into(),
            ..Default::default()
        },
        |input| extract_project_items_from_ast(source, input),
    );
    indexed.parse_state = if complete {
        SyntaxParseState::Parsed
    } else if parsed.value.is_some() {
        SyntaxParseState::Partial
    } else {
        SyntaxParseState::Failed
    };
    indexed.diagnostics = problems;
    indexed
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn collection_uses_ast_and_ignores_symlink() {
        let root = tempdir().expect("temp root");
        fs::write(
            root.path().join("main.reml"),
            "module App.Main\nuse package.Domain.Model as DomainModel\nfn main() -> Int = 0\n",
        )
        .expect("main");
        fs::write(
            root.path().join("model.reml"),
            "module Domain.Model\ntype Model = Int\n",
        )
        .expect("model");
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.path().join("main.reml"), root.path().join("link.reml"))
            .expect("symlink");
        let collection = collect_project_architecture(root.path()).expect("collection");
        assert_eq!(collection.graph.modules.len(), 2);
        assert_eq!(collection.graph.edges.len(), 1);
        assert_eq!(
            collection.graph.edges[0].resolved_to_module.as_deref(),
            Some("Domain.Model")
        );
        assert!(collection
            .graph
            .modules
            .iter()
            .all(|module| module.parse_state == SyntaxParseState::Parsed));
    }

    #[test]
    fn parser_failure_is_not_silently_heuristic() {
        let indexed = index_source("module Broken {", "broken.reml");
        assert_ne!(indexed.parse_state, SyntaxParseState::Heuristic);
    }
}
