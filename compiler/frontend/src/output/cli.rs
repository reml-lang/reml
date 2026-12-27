//! Formats CLI and LSP output and builds their diagnostic envelopes.
//!
//! Collects execution results and converts them to the selected output format through
//! [`emit_cli_output`](crate::output::cli::emit_cli_output).

use super::LocalizationKey;
pub use reml_lsp::publish::{build_lsp_publish_diagnostics, build_lsp_diagnostics_for_source};
use reml_lsp::publish::project_catalog_metadata;
#[cfg(test)]
use reml_lsp::publish::convert_to_lsp_diagnostic;
use reml_runtime::lsp::derive::{DeriveModel, LspDeriveEnvelope};
#[cfg(test)]
use reml_runtime_core::ensure::DiagnosticSeverity as Severity;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::{self, Write};
use std::path::Path;
use uuid::Uuid;

pub use crate::diagnostic::{
    is_plugin_input_diagnostic_code, PLUGIN_INPUT_DIAGNOSTIC_PREFIX,
    PLUGIN_INPUT_FLAG_RESERVED_CODE, PLUGIN_INPUT_INVALID_OUTPUT_CODE,
    PLUGIN_INPUT_INVALID_POLICY_CODE, PLUGIN_INPUT_INVALID_STAGE_CODE,
    PLUGIN_INPUT_MISSING_BUNDLE_CODE, PLUGIN_INPUT_RESERVED_CODES,
    PLUGIN_INPUT_UNKNOWN_OPTION_CODE, RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX,
    RUNTIME_PLUGIN_RESERVED_CODES,
};

/// CLI output format.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::OutputFormat;
///
/// let format = OutputFormat::Json;
/// let _ = format;
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub enum OutputFormat {
    /// Plain text for human readers.
    Human,
    /// A diagnostic envelope as a single line of JSON.
    #[default]
    Json,
    /// LSP publishDiagnostics and logMessage output.
    Lsp,
    /// LSP derive output from the parser driver.
    LspDerive,
}

impl OutputFormat {
    /// Parses an output format from a string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::OutputFormat;
    ///
    /// let format = OutputFormat::parse("json").expect("parse output format");
    /// assert!(matches!(format, OutputFormat::Json));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` for values outside the supported set of human, json, lsp, and lsp-derive.
    ///
    /// # Notes
    ///
    /// - Trims leading and trailing whitespace and compares the input in ASCII lowercase.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "human" => Ok(Self::Human),
            "json" => Ok(Self::Json),
            "lsp" => Ok(Self::Lsp),
            "lsp-derive" => Ok(Self::LspDerive),
            other => Err(format!(
                "--output に指定した値 `{other}` は human/json/lsp/lsp-derive のいずれかである必要があります"
            )),
        }
    }
}

/// Kind of CLI command.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::CliCommandKind;
///
/// let command = CliCommandKind::Check;
/// let _ = command;
/// ```
#[derive(Clone, Copy, Default)]
pub enum CliCommandKind {
    /// Run a diagnostic check.
    #[default]
    Check,
}

impl CliCommandKind {
    /// Returns the output label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliCommandKind;
    ///
    /// assert_eq!(CliCommandKind::Check.as_str(), "Check");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            CliCommandKind::Check => "Check",
        }
    }
}

/// Kind of CLI execution phase.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::CliPhaseKind;
///
/// let phase = CliPhaseKind::Reporting;
/// let _ = phase;
/// ```
#[derive(Clone, Copy, Default)]
pub enum CliPhaseKind {
    /// Phase that reports the collected diagnostics.
    #[default]
    Reporting,
}

impl CliPhaseKind {
    /// Returns the output label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliPhaseKind;
    ///
    /// assert_eq!(CliPhaseKind::Reporting.as_str(), "Reporting");
    /// ```
    pub fn as_str(&self) -> &'static str {
        match self {
            CliPhaseKind::Reporting => "Reporting",
        }
    }
}

/// Aggregated diagnostic envelope for the CLI.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::{
///     CliCommandKind, CliDiagnosticEnvelope, CliExitCode, CliPhaseKind, CliSummary,
/// };
/// use serde_json::Map;
/// use uuid::Uuid;
///
/// let summary = CliSummary {
///     inputs: vec!["main.reml".to_string()],
///     started_at: "2026-01-01T00:00:00Z".to_string(),
///     finished_at: "2026-01-01T00:00:01Z".to_string(),
///     artifact: None,
///     stats: Map::new(),
///     dsl_embeddings: Vec::new(),
/// };
/// let envelope = CliDiagnosticEnvelope::new(
///     &CliCommandKind::Check,
///     &CliPhaseKind::Reporting,
///     Uuid::nil(),
///     Vec::new(),
///     summary,
///     CliExitCode::success(),
/// );
/// let _ = envelope;
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliDiagnosticEnvelope {
    /// The CLI command name for display.
    command: String,
    /// The execution phase for display.
    phase: String,
    /// UUID string identifying the run.
    run_id: String,
    /// The collected diagnostics.
    diagnostics: Vec<Value>,
    /// The execution summary.
    summary: CliSummary,
    /// The CLI exit code.
    exit_code: CliExitCode,
}

impl CliDiagnosticEnvelope {
    /// Builds the envelope for CLI output.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::{
    ///     CliCommandKind, CliDiagnosticEnvelope, CliExitCode, CliPhaseKind, CliSummary,
    /// };
    /// use serde_json::Map;
    /// use uuid::Uuid;
    ///
    /// let summary = CliSummary {
    ///     inputs: vec!["main.reml".to_string()],
    ///     started_at: "2026-01-01T00:00:00Z".to_string(),
    ///     finished_at: "2026-01-01T00:00:01Z".to_string(),
    ///     artifact: None,
    ///     stats: Map::new(),
    ///     dsl_embeddings: Vec::new(),
    /// };
    /// let envelope = CliDiagnosticEnvelope::new(
    ///     &CliCommandKind::Check,
    ///     &CliPhaseKind::Reporting,
    ///     Uuid::nil(),
    ///     Vec::new(),
    ///     summary,
    ///     CliExitCode::success(),
    /// );
    /// let value = serde_json::to_value(&envelope).expect("serialize envelope");
    /// assert_eq!(
    ///     value["diagnostics"].as_array().map(|items| items.len()),
    ///     Some(0)
    /// );
    /// ```
    pub fn new(
        command: &CliCommandKind,
        phase: &CliPhaseKind,
        run_id: Uuid,
        diagnostics: Vec<Value>,
        summary: CliSummary,
        exit_code: CliExitCode,
    ) -> Self {
        let diagnostics = diagnostics
            .into_iter()
            .map(project_catalog_metadata)
            .collect();
        Self {
            command: command.as_str().to_string(),
            phase: phase.as_str().to_string(),
            run_id: run_id.to_string(),
            diagnostics,
            summary,
            exit_code,
        }
    }
}

/// Summary of CLI execution.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::CliSummary;
/// use serde_json::Map;
///
/// let summary = CliSummary {
///     inputs: vec!["main.reml".to_string()],
///     started_at: "2026-01-01T00:00:00Z".to_string(),
///     finished_at: "2026-01-01T00:00:01Z".to_string(),
///     artifact: None,
///     stats: Map::new(),
///     dsl_embeddings: Vec::new(),
/// };
/// let _ = summary;
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliSummary {
    /// The input files processed.
    pub inputs: Vec<String>,
    /// The run start time as an ISO 8601 string.
    pub started_at: String,
    /// The run end time as an ISO 8601 string.
    pub finished_at: String,
    /// References to artifacts produced by the run.
    pub artifact: Option<String>,
    /// Optional map of additional statistics.
    pub stats: Map<String, Value>,
    /// The embedded DSL metadata.
    pub dsl_embeddings: Vec<CliDslEmbedding>,
}

/// Exit status used by the CLI.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::CliExitCode;
///
/// let code = CliExitCode::success();
/// assert_eq!(code.value(), 0);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliExitCode {
    /// The exit status label.
    label: String,
    /// The numeric process exit code.
    value: i32,
}

/// Embedded DSL metadata included in CLI output.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::CliDslEmbedding;
///
/// let embedding = CliDslEmbedding {
///     dsl_id: "example".to_string(),
///     span: None,
///     mode: None,
///     parent_id: None,
///     root_id: "example".to_string(),
///     path: vec!["example".to_string()],
///     depth: 0,
///     edges: Vec::new(),
///     has_lsp: false,
/// };
/// let _ = embedding;
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliDslEdge {
    /// The parent DSL identifier.
    pub parent_id: String,
    /// The child DSL identifier.
    pub child_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliDslEmbedding {
    /// The identifier of the embedded DSL.
    pub dsl_id: String,
    /// The span of the embedded source.
    pub span: Option<Value>,
    /// Additional information about the embedding mode.
    pub mode: Option<String>,
    /// The parent DSL identifier.
    pub parent_id: Option<String>,
    /// The root DSL identifier.
    pub root_id: String,
    /// The path from the root to the current DSL.
    pub path: Vec<String>,
    /// The depth from the root.
    pub depth: usize,
    /// The parent-to-child edges.
    pub edges: Vec<CliDslEdge>,
    /// Whether this DSL has an LSP route.
    pub has_lsp: bool,
}

impl CliExitCode {
    /// Returns the exit code for success.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliExitCode;
    ///
    /// let code = CliExitCode::success();
    /// assert_eq!(code.value(), 0);
    /// ```
    pub fn success() -> Self {
        Self {
            label: "success".to_string(),
            value: 0,
        }
    }

    /// Returns the exit code for completion with warnings.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliExitCode;
    ///
    /// let code = CliExitCode::warning();
    /// assert_eq!(code.label(), "warning");
    /// ```
    pub fn warning() -> Self {
        Self {
            label: "warning".to_string(),
            value: reml_contracts::cli::FRONTEND_WARNING_EXIT_CODE,
        }
    }

    /// Returns the exit code for failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliExitCode;
    ///
    /// let code = CliExitCode::failure();
    /// assert_eq!(code.value(), 1);
    /// ```
    pub fn failure() -> Self {
        Self {
            label: "failure".to_string(),
            value: 1,
        }
    }

    /// Returns the numeric exit code.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliExitCode;
    ///
    /// let code = CliExitCode::success();
    /// assert_eq!(code.value(), 0);
    /// ```
    pub fn value(&self) -> i32 {
        self.value
    }

    /// Returns the exit status label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::output::cli::CliExitCode;
    ///
    /// let code = CliExitCode::success();
    /// assert_eq!(code.label(), "success");
    /// ```
    pub fn label(&self) -> &str {
        self.label.as_str()
    }
}

/// Writes CLI output in the requested format.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::{
///     emit_cli_output, CliCommandKind, CliDiagnosticEnvelope, CliExitCode, CliPhaseKind,
///     CliSummary, OutputFormat,
/// };
/// use serde_json::Map;
/// use std::path::Path;
/// use uuid::Uuid;
///
/// let summary = CliSummary {
///     inputs: vec!["main.reml".to_string()],
///     started_at: "2026-01-01T00:00:00Z".to_string(),
///     finished_at: "2026-01-01T00:00:01Z".to_string(),
///     artifact: None,
///     stats: Map::new(),
///     dsl_embeddings: Vec::new(),
/// };
/// let envelope = CliDiagnosticEnvelope::new(
///     &CliCommandKind::Check,
///     &CliPhaseKind::Reporting,
///     Uuid::nil(),
///     Vec::new(),
///     summary,
///     CliExitCode::success(),
/// );
/// emit_cli_output(
///     OutputFormat::Json,
///     &envelope,
///     Path::new("main.reml"),
///     None,
/// )
/// .expect("emit cli output");
/// ```
///
/// # Errors
///
/// Returns `Err` if JSON serialization, LSP output generation, or writing fails.
///
/// # Notes
///
/// - `OutputFormat::LspDerive` requires a value for `lsp_derive`.
pub fn emit_cli_output(
    format: OutputFormat,
    envelope: &CliDiagnosticEnvelope,
    input_path: &Path,
    lsp_derive: Option<&DeriveModel>,
) -> Result<(), Box<dyn std::error::Error>> {
    emit_cli_output_inner(format, envelope, input_path, lsp_derive, None)
}

/// 診断を生成したソースを使ってCLI出力を書き出す。
pub fn emit_cli_output_for_source(
    format: OutputFormat,
    envelope: &CliDiagnosticEnvelope,
    input_path: &Path,
    lsp_derive: Option<&DeriveModel>,
    source: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    emit_cli_output_inner(format, envelope, input_path, lsp_derive, Some(source))
}

fn emit_cli_output_inner(
    format: OutputFormat,
    envelope: &CliDiagnosticEnvelope,
    input_path: &Path,
    lsp_derive: Option<&DeriveModel>,
    source: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    match format {
        OutputFormat::Json => {
            let line = serde_json::to_string(envelope)?;
            println!("{line}");
        }
        OutputFormat::Human => {
            let mut stderr = io::stderr();
            render_human_output(&mut stderr, envelope)?;
        }
        OutputFormat::Lsp => emit_lsp_output(envelope, input_path, source)?,
        OutputFormat::LspDerive => emit_lsp_derive_output(lsp_derive, input_path)?,
    }
    Ok(())
}

/// Formats human-readable output and writes it to the given writer.
fn render_human_output<W: Write>(
    writer: &mut W,
    envelope: &CliDiagnosticEnvelope,
) -> io::Result<()> {
    for diag in &envelope.diagnostics {
        let severity = diag
            .get("severity")
            .and_then(|value| value.as_str())
            .unwrap_or("unknown");
        let message = diag
            .get("message")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        writeln!(writer, "{severity}: {message}")?;
        let location = diagnostic_location_label(diag);
        if !location.is_empty() {
            writeln!(writer, "  --> {location}")?;
        }
        if let Some(code) = diag.get("code").and_then(|value| value.as_str()) {
            if !code.trim().is_empty() {
                writeln!(writer, "  code: {code}")?;
            }
        }
        if let Some(label) = LocalizationKey::from_diagnostic(diag).display_label() {
            writeln!(writer, "  localization: {label}")?;
        }
        writeln!(writer)?;
    }
    writeln!(
        writer,
        "[{}] diagnostics={}, exit={}",
        envelope.command,
        envelope.diagnostics.len(),
        envelope.exit_code.label()
    )?;
    Ok(())
}

/// Returns the human-readable output as a string for tests and snapshots.
///
/// # Examples
///
/// ```
/// use reml_frontend::output::cli::{
///     render_human_output_to_string, CliCommandKind, CliDiagnosticEnvelope, CliExitCode,
///     CliPhaseKind, CliSummary,
/// };
/// use serde_json::Map;
/// use uuid::Uuid;
///
/// let summary = CliSummary {
///     inputs: vec!["main.reml".to_string()],
///     started_at: "2026-01-01T00:00:00Z".to_string(),
///     finished_at: "2026-01-01T00:00:01Z".to_string(),
///     artifact: None,
///     stats: Map::new(),
///     dsl_embeddings: Vec::new(),
/// };
/// let envelope = CliDiagnosticEnvelope::new(
///     &CliCommandKind::Check,
///     &CliPhaseKind::Reporting,
///     Uuid::nil(),
///     Vec::new(),
///     summary,
///     CliExitCode::success(),
/// );
/// let output = render_human_output_to_string(&envelope).expect("render human output");
/// assert!(output.contains("diagnostics=0"));
/// ```
///
/// # Errors
///
/// Returns `Err` if the internal write fails.
pub fn render_human_output_to_string(envelope: &CliDiagnosticEnvelope) -> io::Result<String> {
    let mut buffer = Vec::new();
    render_human_output(&mut buffer, envelope)?;
    Ok(String::from_utf8(buffer).expect("human output must be utf8"))
}

/// Builds JSON output for LSP publishDiagnostics and logMessage.
fn emit_lsp_output(
    envelope: &CliDiagnosticEnvelope,
    input_path: &Path,
    source: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let uri = path_to_uri(input_path);
    let publish = match source {
        Some(source) => build_lsp_diagnostics_for_source(&uri, &envelope.diagnostics, 1, source),
        None => build_lsp_publish_diagnostics(&uri, &envelope.diagnostics, 1),
    };
    println!("{}", serde_json::to_string(&publish)?);
    let log_message = json!({
        "jsonrpc": "2.0",
        "method": "window/logMessage",
        "params": {
            "type": 4,
            "message": format!(
                "[{}] diagnostics={}, exit={}",
                envelope.command,
                envelope.diagnostics.len(),
                envelope.exit_code.label()
            ),
        }
    });
    println!("{}", serde_json::to_string(&log_message)?);
    Ok(())
}

/// Writes the LSP derive envelope as JSON.
fn emit_lsp_derive_output(
    model: Option<&DeriveModel>,
    input_path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let model = model.ok_or("--output lsp-derive は parse driver 実行時のみ利用できます")?;
    let envelope = LspDeriveEnvelope::from_model(input_path.display().to_string(), model);
    println!("{}", serde_json::to_string(&envelope)?);
    Ok(())
}

/// 主診断の位置を端末表示用に整形する。
fn diagnostic_location_label(diag: &Value) -> String {
    if let Some(primary) = diag.get("primary").and_then(|value| value.as_object()) {
        let file = primary
            .get("file")
            .and_then(|value| value.as_str())
            .unwrap_or("<unknown>");
        let highlight = primary.get("highlight");
        let line = highlight
            .and_then(|value| value.get("line"))
            .or_else(|| primary.get("start_line"))
            .and_then(|value| value.as_i64())
            .unwrap_or(0);
        let column = highlight
            .and_then(|value| value.get("column_start"))
            .or_else(|| primary.get("start_col"))
            .and_then(|value| value.as_i64())
            .unwrap_or(0);
        return format!("{file}:{line}:{column}");
    }
    String::new()
}

/// Converts the input path to a file URI.
fn path_to_uri(path: &Path) -> String {
    if path.is_absolute() {
        format!("file://{}", path.display())
    } else if let Ok(absolute) = path.canonicalize() {
        format!("file://{}", absolute.display())
    } else {
        format!("file://{}", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reml_runtime::diagnostics::{
        clear_catalogs, register_catalog, DiagnosticCatalog, DiagnosticTemplate,
    };

    #[test]
    fn localization_is_embedded_in_lsp_data() {
        let diag = json!({
            "message": "expected token",
            "severity": "error",
            "code": "E0001",
            "primary": null,
            "message_key": "parse.expected",
            "locale": "ja-JP",
            "locale_args": ["fn"]
        });
        let value = convert_to_lsp_diagnostic(&diag, None);
        assert_eq!(
            value["data"]["localization"]["message_key"],
            json!("parse.expected")
        );
        assert_eq!(value["data"]["localization"]["locale"], json!("ja-JP"));
    }

    /// The catalog registry is process-wide, so tests that replace it must not overlap.
    fn exclusive_catalogs() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        clear_catalogs();
        guard
    }

    #[test]
    fn envelope_projects_catalog_docs_url() {
        let _catalogs = exclusive_catalogs();
        let mut catalog = DiagnosticCatalog::new();
        catalog.insert(
            "parser.syntax.expected_tokens".into(),
            DiagnosticTemplate::new("expected token", Severity::Warning, "parser")
                .with_docs_url("https://docs.reml.dev/parser/errors#expected_tokens"),
        );
        register_catalog("parser", catalog);

        let summary = CliSummary {
            inputs: vec!["main.reml".to_string()],
            started_at: "2026-01-01T00:00:00Z".to_string(),
            finished_at: "2026-01-01T00:00:01Z".to_string(),
            artifact: None,
            stats: Map::new(),
            dsl_embeddings: Vec::new(),
        };
        let envelope = CliDiagnosticEnvelope::new(
            &CliCommandKind::Check,
            &CliPhaseKind::Reporting,
            Uuid::nil(),
            vec![json!({
                "message": "expected token",
                "severity": "error",
                "code": "parser.syntax.expected_tokens",
                "domain": "parser",
                "primary": null
            })],
            summary,
            CliExitCode::failure(),
        );
        let value = serde_json::to_value(&envelope).expect("serialize envelope");
        assert_eq!(
            value["diagnostics"][0]["docs_url"],
            json!("https://docs.reml.dev/parser/errors#expected_tokens")
        );
        assert_eq!(value["diagnostics"][0]["catalog"]["name"], json!("parser"));
    }

    #[test]
    fn lsp_data_embeds_catalog_projection() {
        let _catalogs = exclusive_catalogs();
        let mut catalog = DiagnosticCatalog::new();
        catalog.insert(
            "parser.syntax.expected_tokens".into(),
            DiagnosticTemplate::new("expected token", Severity::Warning, "parser")
                .with_docs_url("https://docs.reml.dev/parser/errors#expected_tokens"),
        );
        register_catalog("parser", catalog);

        let diag = json!({
            "message": "expected token",
            "severity": "error",
            "code": "parser.syntax.expected_tokens",
            "domain": "parser",
            "primary": null
        });
        let value = convert_to_lsp_diagnostic(&diag, None);
        assert_eq!(
            value["data"]["docs_url"],
            json!("https://docs.reml.dev/parser/errors#expected_tokens")
        );
        assert_eq!(
            value["data"]["catalog"]["default_message"],
            json!("expected token")
        );
    }

    #[test]
    fn plugin_input_reserved_code_namespace_is_exported() {
        assert!(PLUGIN_INPUT_FLAG_RESERVED_CODE.starts_with(PLUGIN_INPUT_DIAGNOSTIC_PREFIX));
        assert!(is_plugin_input_diagnostic_code(
            PLUGIN_INPUT_FLAG_RESERVED_CODE
        ));
    }

    #[test]
    fn plugin_input_codes_do_not_overlap_runtime_codes() {
        for code in PLUGIN_INPUT_RESERVED_CODES {
            assert!(
                !RUNTIME_PLUGIN_RESERVED_CODES.contains(code),
                "plugin input/runtime のコードが衝突しています: {code}"
            );
        }
    }
}
