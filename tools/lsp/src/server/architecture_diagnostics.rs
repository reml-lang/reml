//! 開いているバッファを重ねて構造検査を行い、ファイルごとの診断を返す。

use super::dsl_diagnostics::publish_document_diagnostics;
use super::project::{canonical_open_path, file_path, ProjectContext};
use crate::diagnostic::json::{primary_map_from_span, LineIndex};
use crate::lsp::session::{DocumentStore, OpenDocument};
use crate::project_architecture::collect_architecture_with_overlays;
use crate::Span;
use reml_syntax::architecture::{ArchitecturePolicy, ArchitectureProblem, ArchitectureReport};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn publish(
    documents: &DocumentStore,
    project: &ProjectContext,
    changed: &str,
) -> Vec<Value> {
    let scope = file_path(changed).and_then(|file| project.architecture_scope(&file));
    let Some((root, policy)) = scope else {
        return documents
            .get(changed)
            .map(|document| vec![publish_document_diagnostics(document, project, Vec::new())])
            .unwrap_or_default();
    };
    let root = root.canonicalize().unwrap_or(root);
    let opened: Vec<_> = documents
        .iter()
        .filter_map(|(uri, document)| {
            let file = file_path(uri).and_then(|path| canonical_open_path(&path))?;
            file.starts_with(&root).then_some((file, document))
        })
        .collect();
    let report = check(&root, &policy, &opened);
    opened.iter().map(|(file, document)| {
        let relative = file.strip_prefix(&root).expect("探索対象のソース")
            .to_string_lossy().replace('\\', "/");
        let diagnostics = match &report {
            Ok(report) => report.problems.iter().filter(|problem| {
                problem.path.as_deref().is_none_or(|path| path == relative)
            }).map(|problem| to_diagnostic(problem, document, file)).collect(),
            Err(message) => vec![json!({
                "code":"architecture.policy.unavailable", "domain":"config", "severity":"error",
                "message":message, "primary":primary_map_from_span(Span::new(0,0), &LineIndex::new(&document.text), file, &document.text)
            })],
        };
        publish_document_diagnostics(document, project, diagnostics)
    }).collect()
}

fn check(
    root: &Path,
    policy: &Path,
    opened: &[(PathBuf, &OpenDocument)],
) -> Result<ArchitectureReport, String> {
    let contents = fs::read(policy)
        .map_err(|error| format!("構造ポリシー {} を読み込めません {error}", policy.display()))?;
    let policy: ArchitecturePolicy = serde_json::from_slice(&contents)
        .map_err(|error| format!("構造ポリシーを解釈できません {error}"))?;
    let overlays = opened
        .iter()
        .map(|(path, document)| (path.clone(), document.text.as_str()))
        .collect();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    Ok(collect_architecture_with_overlays(root, overlays)?.evaluate(&policy, now))
}

fn to_diagnostic(problem: &ArchitectureProblem, document: &OpenDocument, file: &Path) -> Value {
    let text = &document.text;
    let start = problem
        .line
        .map_or(0, |line| {
            text.split_inclusive('\n')
                .take(line.saturating_sub(1) as usize)
                .map(str::len)
                .sum::<usize>()
                + problem.column.unwrap_or(1).saturating_sub(1) as usize
        })
        .min(text.len());
    let end = start
        + text
            .get(start..)
            .and_then(|tail| tail.split(char::is_whitespace).next().map(str::len))
            .unwrap_or(0);
    let informational = matches!(
        problem.code.as_str(),
        "architecture.dependency.pending" | "architecture.graph.incomplete"
    );
    json!({
        "code":problem.code,
        "domain":"architecture",
        "severity":if informational { "info" } else { "error" },
        "message":problem.message,
        "primary":primary_map_from_span(Span::new(start as u32,end as u32), &LineIndex::new(text), file, text),
        "extensions":{"architecture":{"rule_id":problem.rule_id}},
    })
}
