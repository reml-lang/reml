//! Minimal implementation of `std.tools.doc`.
//!
//! Extracts `///` comments from Reml sources, renders basic Markdown and HTML,
//! and records doctest results. Wave B Patch L-1 keeps this module as a separate
//! conformance witness alongside the `std.text` family.
//! Integrates with runtime diagnostics and audit logs using a limited subset of rustdoc behavior.
//!
//! Entry points are [`extract`](crate::doc::extract), [`render_markdown`](crate::doc::render_markdown),
//! [`render_html`](crate::doc::render_html), and [`run_doctest`](crate::doc::run_doctest).

use once_cell::sync::Lazy;
use serde_json::{Map as JsonMap, Value};
use std::sync::Mutex;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::audit::{AuditEnvelope, AuditEvent, AuditEventKind};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};

const DOC_DIAGNOSTIC_DOMAIN: &str = "doc";
const DOCTEST_FAILED_CODE: &str = "doc.doctest.failed";
const DOC_EXTRACT_FAILED_CODE: &str = "doc.extract.failed";
const DOC_RENDER_FAILED_CODE: &str = "doc.render.failed";
const DOCTEST_FAIL_MARKER: &str = "doctest:fail";

static DOC_DIAGNOSTICS: Lazy<Mutex<Vec<GuardDiagnostic>>> = Lazy::new(|| Mutex::new(Vec::new()));
static DOC_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));

/// One documented item.
///
/// Holds the summary, body, and examples extracted from a `///` block and the associated item name.
///
/// # Notes
///
/// - Fields own their strings and vectors.
/// - The value has no borrowed fields and can move between threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocItem {
    /// Associated item name, such as a function name.
    pub name: String,
    /// One-line summary.
    pub summary: String,
    /// Body after the summary.
    pub body: String,
    /// Examples extracted from code blocks.
    pub examples: Vec<String>,
}

/// Collection of documented items.
///
/// [`extract`] groups multiple [`DocItem`] values into a page.
///
/// # Notes
///
/// - The returned page owns all of its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocPage {
    /// Extracted documentation items.
    pub items: Vec<DocItem>,
}

/// Error from processing documentation.
///
/// Classifies extraction, rendering, and doctest failures for diagnostics.
///
/// # Notes
///
/// - The error owns the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocError {
    /// Error kind.
    pub kind: DocErrorKind,
    /// Human-readable description.
    pub message: String,
}

impl DocError {
    /// Builds an error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::doc::{DocError, DocErrorKind};
    ///
    /// let error = DocError::new(DocErrorKind::RenderFailed, "render failed");
    /// assert_eq!(error.kind, DocErrorKind::RenderFailed);
    /// ```
    pub fn new(kind: DocErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn to_diagnostic(&self) -> GuardDiagnostic {
        let code = match self.kind {
            DocErrorKind::ParseFailed => DOC_EXTRACT_FAILED_CODE,
            DocErrorKind::RenderFailed => DOC_RENDER_FAILED_CODE,
            DocErrorKind::DoctestFailed => DOCTEST_FAILED_CODE,
        };
        GuardDiagnostic {
            code,
            domain: DOC_DIAGNOSTIC_DOMAIN,
            severity: DiagnosticSeverity::Error,
            message: self.message.clone(),
            notes: Vec::new(),
            extensions: JsonMap::new(),
            audit_metadata: JsonMap::new(),
        }
    }
}

/// Kind of documentation error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocErrorKind {
    /// Documentation extraction failed.
    ParseFailed,
    /// Documentation rendering failed.
    RenderFailed,
    /// A doctest failed.
    DoctestFailed,
}

/// Builds a page from documentation comments.
///
/// Finds consecutive `///` lines and reads the name from the following function declaration
/// to construct a [`DocItem`].
///
/// # Examples
///
/// ```
/// use reml_runtime::doc::extract;
///
/// let source = "/// Example summary\n/// Details\nfn example() {}";
/// let page = extract(source).expect("extract failed");
/// assert_eq!(page.items.len(), 1);
/// assert_eq!(page.items[0].summary, "Example summary");
/// ```
///
/// # Errors
///
/// The current implementation always succeeds.
pub fn extract(source: impl AsRef<str>) -> Result<DocPage, DocError> {
    let mut items = Vec::new();
    let mut lines = source.as_ref().lines().peekable();

    while let Some(line) = lines.next() {
        if let Some(doc_line) = strip_doc_prefix(line) {
            let mut doc_lines = vec![doc_line];
            while let Some(next) = lines.peek() {
                if let Some(doc_line) = strip_doc_prefix(next) {
                    doc_lines.push(doc_line);
                    lines.next();
                } else {
                    break;
                }
            }

            let mut item_name = String::new();
            while let Some(next) = lines.peek() {
                if next.trim().is_empty() {
                    lines.next();
                    continue;
                }
                let candidate = next.to_string();
                lines.next();
                if let Some(name) = extract_item_name(&candidate) {
                    item_name = name;
                }
                break;
            }

            let (summary, body, examples) = parse_doc_lines(&doc_lines);
            items.push(DocItem {
                name: item_name,
                summary,
                body,
                examples,
            });
        }
    }

    Ok(DocPage { items })
}

/// Renders Markdown.
///
/// Joins a [`DocPage`]'s items into basic Markdown and returns the text.
///
/// # Examples
///
/// ```
/// use reml_runtime::doc::{extract, render_markdown};
///
/// let source = "/// Example summary\n/// Body\nfn example() {}";
/// let page = extract(source).expect("extract failed");
/// let markdown = render_markdown(page);
/// assert!(markdown.contains("Example summary"));
/// ```
///
/// # Notes
///
/// - The caller owns the rendered text.
pub fn render_markdown(page: DocPage) -> String {
    let mut sections = Vec::new();
    for item in page.items {
        let title = if !item.summary.is_empty() {
            item.summary.clone()
        } else {
            item.name.clone()
        };
        let mut block = String::new();
        if !title.is_empty() {
            block.push_str(&title);
        }
        if !item.body.is_empty() {
            if !block.is_empty() {
                block.push('\n');
            }
            block.push_str(&item.body);
        }
        sections.push(block);
    }
    sections.join("\n\n")
}

/// Renders HTML.
///
/// Converts a [`DocPage`] into a basic HTML fragment.
///
/// # Examples
///
/// ```
/// use reml_runtime::doc::{extract, render_html};
///
/// let source = "/// Example summary\n/// Body\nfn example() {}";
/// let page = extract(source).expect("extract failed");
/// let html = render_html(page);
/// assert!(html.contains("<section>"));
/// ```
///
/// # Notes
///
/// - The caller owns the rendered text.
pub fn render_html(page: DocPage) -> String {
    let mut output = String::new();
    for item in page.items {
        let title = if !item.summary.is_empty() {
            item.summary
        } else {
            item.name
        };
        output.push_str("<section>");
        if !title.is_empty() {
            output.push_str("<h1>");
            output.push_str(&escape_html(&title));
            output.push_str("</h1>");
        }
        if !item.body.is_empty() {
            output.push_str("<p>");
            output.push_str(&escape_html(&item.body));
            output.push_str("</p>");
        }
        output.push_str("</section>");
    }
    output
}

/// Runs the doctest check.
///
/// Treats extracted examples containing `doctest:fail` as failures
/// and records diagnostics and audit events.
///
/// # Examples
///
/// ```
/// use reml_runtime::doc::{extract, run_doctest};
///
/// let source = "/// Example summary\n/// ```\n/// let x = 1;\n/// ```\nfn example() {}";
/// let page = extract(source).expect("extract failed");
/// run_doctest(page).expect("doctest should succeed");
/// ```
///
/// # Errors
///
/// Returns `DocErrorKind::DoctestFailed` if any example contains `doctest:fail`.
///
/// # Notes
///
/// - Records diagnostics and audit events in shared internal buffers.
/// - Records the example count in `doc.doctest.examples`.
pub fn run_doctest(page: DocPage) -> Result<(), DocError> {
    let example_count = page
        .items
        .iter()
        .map(|item| item.examples.len())
        .sum::<usize>();
    if page
        .items
        .iter()
        .flat_map(|item| item.examples.iter())
        .any(|example| example.contains(DOCTEST_FAIL_MARKER))
    {
        let error = DocError::new(DocErrorKind::DoctestFailed, "doctest failed");
        record_doc_diagnostic(&error);
        record_doc_audit_event("failed", example_count);
        return Err(error);
    }

    record_doc_audit_event("ok", example_count);
    Ok(())
}

/// Drains documentation diagnostics.
///
/// Returns all recorded diagnostics and clears the internal buffer.
///
/// # Examples
///
/// ```
/// use reml_runtime::doc::{extract, run_doctest, take_doc_diagnostics};
///
/// let source = "/// Example summary\n/// ```\n/// doctest:fail\n/// ```\nfn example() {}";
/// let page = extract(source).expect("extract failed");
/// let _ = run_doctest(page);
/// let diagnostics = take_doc_diagnostics();
/// assert!(!diagnostics.is_empty());
/// ```
///
/// # Notes
///
/// - Each record is returned once. A subsequent call is empty until new diagnostics are recorded.
pub fn take_doc_diagnostics() -> Vec<GuardDiagnostic> {
    DOC_DIAGNOSTICS
        .lock()
        .map(|mut diagnostics| std::mem::take(&mut *diagnostics))
        .unwrap_or_default()
}

/// Drains documentation audit events.
///
/// Returns all recorded audit events and clears the internal buffer.
///
/// # Examples
///
/// ```
/// use reml_runtime::doc::{extract, run_doctest, take_doc_audit_events};
///
/// let source = "/// Example summary\n/// ```\n/// let x = 1;\n/// ```\nfn example() {}";
/// let page = extract(source).expect("extract failed");
/// let _ = run_doctest(page);
/// let events = take_doc_audit_events();
/// assert!(!events.is_empty());
/// ```
///
/// # Notes
///
/// - Each event is returned once. A subsequent call is empty until new events are recorded.
pub fn take_doc_audit_events() -> Vec<AuditEvent> {
    DOC_AUDIT_EVENTS
        .lock()
        .map(|mut events| std::mem::take(&mut *events))
        .unwrap_or_default()
}

/// Extracts the body of a `///` comment.
fn strip_doc_prefix(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with("///") {
        return None;
    }
    let content = trimmed.trim_start_matches("///");
    let content = content.strip_prefix(' ').unwrap_or(content);
    Some(content.to_string())
}

/// Extracts a function name from its declaration line.
fn extract_item_name(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix("fn ") {
        let name = rest
            .split(|ch: char| ch == '(' || ch.is_whitespace())
            .next()
            .unwrap_or("")
            .trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

/// Splits documentation lines into the summary, body, and examples.
fn parse_doc_lines(lines: &[String]) -> (String, String, Vec<String>) {
    let mut summary = String::new();
    let mut body_lines = Vec::new();
    let mut examples = Vec::new();
    let mut in_code = false;
    let mut code_lines = Vec::new();

    for line in lines {
        let trimmed = line.trim_end();
        if trimmed.starts_with("```") {
            if in_code {
                let example = code_lines.join("\n");
                if !example.is_empty() {
                    examples.push(example);
                }
                code_lines.clear();
            }
            in_code = !in_code;
            continue;
        }

        if in_code {
            code_lines.push(trimmed.to_string());
            continue;
        }

        if summary.is_empty() {
            summary = trimmed.to_string();
        } else {
            body_lines.push(trimmed.to_string());
        }
    }

    if in_code {
        let example = code_lines.join("\n");
        if !example.is_empty() {
            examples.push(example);
        }
    }

    (summary, body_lines.join("\n"), examples)
}

/// Escapes HTML special characters.
fn escape_html(input: &str) -> String {
    let mut escaped = String::new();
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Records a documentation error as a diagnostic.
fn record_doc_diagnostic(error: &DocError) {
    let diagnostic = error.to_diagnostic();
    if let Ok(mut diagnostics) = DOC_DIAGNOSTICS.lock() {
        diagnostics.push(diagnostic);
    }
}

/// Records a documentation audit event in the internal buffer.
fn record_doc_audit_event(result: &str, example_count: usize) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(AuditEventKind::DocTest.as_str().into_owned()),
    );
    metadata.insert(
        "doc.doctest.result".into(),
        Value::String(result.to_string()),
    );
    metadata.insert(
        "doc.doctest.examples".into(),
        Value::Number(serde_json::Number::from(example_count as u64)),
    );
    let envelope = AuditEnvelope::from_parts(metadata, None, None, None);
    let event = AuditEvent::new(timestamp, envelope);
    if let Ok(mut events) = DOC_AUDIT_EVENTS.lock() {
        events.push(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_text_doc_extension_lane_root() {
        let source = "/// add\n/// adds numbers\nfn add(a: Int, b: Int) -> Int { a + b }";
        let page = extract(source).expect("extract should succeed");
        let markdown = render_markdown(page.clone());
        let html = render_html(page.clone());
        assert!(markdown.contains("add"));
        assert!(html.contains("<section>"));
        run_doctest(page).expect("doctest should succeed");
    }
}
