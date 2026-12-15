//! Projects diagnostics from an immutable parser snapshot to public values and LSP.

use super::{Snapshot, ToolingError};
use crate::diagnostics::{from_parse_error, Diagnostic, Recoverability, Severity, SpanLabel};
use crate::lsp::{self, LspDiagnostic, RelatedInformation};
use crate::parse::{ParseError, Span};
use reml_parse_plan::{
    lexer::SourcePosition, ByteSpan, DiagnosticSeverity, PlanDiagnostic, SecondarySpan,
};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::c_void;

fn source_span(text: &str, span: &ByteSpan) -> Option<Span> {
    text.get(span.start..span.end)?;
    Some(Span::new(
        SourcePosition::at(text, span.start).into(),
        SourcePosition::at(text, span.end).into(),
    ))
}

fn project(snapshot: &Snapshot, error: &ParseError) -> (Diagnostic, Vec<SecondarySpan>) {
    let mut diagnostic = from_parse_error(error);
    let plan = error
        .extensions
        .get("parse.plan.diagnostic")
        .and_then(|value| PlanDiagnostic::deserialize(value).ok());
    let mut related = Vec::new();
    if let Some(plan) = plan {
        diagnostic.code = Some(plan.code.into_owned());
        diagnostic.codes = diagnostic.code.iter().cloned().collect();
        diagnostic.severity = match plan.severity {
            DiagnosticSeverity::Error => Severity::Error,
            DiagnosticSeverity::Warning => Severity::Warning,
            DiagnosticSeverity::Info => Severity::Info,
        };
        if let Some(message) = plan.message {
            diagnostic.message = message;
        }
        if let Some(primary) = plan
            .primary_span
            .as_ref()
            .and_then(|span| source_span(&snapshot.text, span))
        {
            diagnostic.primary = primary;
        }
        if plan.action.is_some() {
            diagnostic.recoverability = Recoverability::Recoverable;
        }
        related = plan.secondary_spans;
        diagnostic
            .secondary
            .extend(related.iter().filter_map(|label| {
                if label
                    .source_id
                    .as_deref()
                    .is_some_and(|id| id != snapshot.source_id)
                {
                    return None;
                }
                Some(SpanLabel {
                    span: source_span(&snapshot.text, &label.span)?,
                    message: Some(label.label.clone()),
                })
            }));
    }
    (diagnostic, related)
}

pub(super) unsafe fn public_payload(snapshot: &Snapshot, error: &ParseError) -> *mut c_void {
    let (diagnostic, _) = project(snapshot, error);
    let mut guard = error.to_guard_diagnostic();
    guard.extensions.insert(
        "parse.document".into(),
        serde_json::json!({ "source_id": snapshot.source_id, "version": snapshot.version }),
    );
    unsafe {
        crate::diagnostic_payload_abi::runtime_build_parser_diagnostic_payload(&guard, &diagnostic)
    }
}

fn lsp_range(text: &str, start: usize, end: usize) -> Result<lsp::Range, ToolingError> {
    text.get(start..end).ok_or(ToolingError::InvalidDocument)?;
    let position = |offset| {
        let prefix = &text[..offset];
        let start = prefix.rfind(['\r', '\n']).map_or(0, |newline| newline + 1);
        lsp::position(
            SourcePosition::at(text, offset).line as i64 - 1,
            prefix[start..].encode_utf16().count() as i64,
        )
    };
    Ok(lsp::Range {
        start: position(start),
        end: position(end),
    })
}

pub(super) fn encode_publish(
    snapshot: &Snapshot,
    additional: Vec<LspDiagnostic>,
    documents: &[(String, usize, String)],
) -> Result<String, ToolingError> {
    let mut sources = BTreeMap::from([(snapshot.source_id.as_str(), snapshot.text.as_str())]);
    for (id, _, text) in documents {
        if sources.insert(id, text).is_some() {
            return Err(ToolingError::InvalidDocument);
        }
    }
    let mut output = Vec::with_capacity(snapshot.diagnostics.len() + additional.len());
    for error in snapshot.diagnostics.iter() {
        let (diagnostic, related) = project(snapshot, error);
        let range = lsp_range(
            &snapshot.text,
            diagnostic.primary.start.byte,
            diagnostic.primary.end.byte,
        )?;
        let mut value = lsp::diagnostic(range, diagnostic.severity.into(), diagnostic.message);
        value.code = diagnostic.code;
        for label in related {
            let uri = label.source_id.as_deref().unwrap_or(&snapshot.source_id);
            let text = sources.get(uri).ok_or(ToolingError::InvalidDocument)?;
            value.related_information.push(RelatedInformation {
                uri: uri.to_owned(),
                range: lsp_range(text, label.span.start, label.span.end)?,
                message: label.label,
            });
        }
        value
            .related_information
            .extend(diagnostic.notes.into_iter().map(|note| RelatedInformation {
                uri: snapshot.source_id.clone(),
                range,
                message: note.message,
            }));
        output.push(value);
    }
    output.extend(additional);
    let version = i64::try_from(snapshot.version).map_err(|_| ToolingError::InvalidDocument)?;
    Ok(lsp::encode_publish_versioned(
        &snapshot.source_id,
        version,
        output,
    ))
}
