//! Telemetry input types, default paths, dispatch, constraint graph construction, and host output.
use super::artifact_output::write_json_file;
use reml_frontend::typeck::{telemetry::TraitResolutionTelemetry, TypecheckReport};
use std::{
    fmt,
    path::{Path, PathBuf},
};
#[derive(Clone)]
/// One telemetry output request.
pub(super) struct TelemetryRequest {
    kind: TelemetryKind,
    pub(super) destination: Option<PathBuf>,
}

impl TelemetryRequest {
    /// Parses an argument to `--emit-telemetry`.
    pub(super) fn parse(value: &str) -> Result<Self, TelemetryParseError> {
        let mut parts = value.splitn(2, '=');
        let kind_raw = parts
            .next()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                TelemetryParseError(
                    "--emit-telemetry は <kind>[=<path>] 形式で指定してください".to_string(),
                )
            })?;
        let destination = parts
            .next()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let kind = TelemetryKind::parse(kind_raw)?;
        Ok(Self { kind, destination })
    }

    /// Returns the telemetry kind label.
    pub(super) fn label(&self) -> &'static str {
        self.kind.label()
    }

    /// Resolves the output path.
    fn resolved_path(&self, input: &Path) -> PathBuf {
        self.destination
            .clone()
            .unwrap_or_else(|| default_telemetry_path(self.label(), input))
    }
}

#[derive(Clone)]
/// Supported telemetry kinds.
enum TelemetryKind {
    /// Constraint graph output.
    ConstraintGraph,
}

impl TelemetryKind {
    /// Parses a telemetry kind string.
    fn parse(raw: &str) -> Result<Self, TelemetryParseError> {
        match raw {
            "constraint_graph" => Ok(Self::ConstraintGraph),
            other => Err(TelemetryParseError(format!(
                "--emit-telemetry で未知の種別 `{other}` が指定されました"
            ))),
        }
    }

    /// Returns the telemetry kind label.
    fn label(&self) -> &'static str {
        match self {
            TelemetryKind::ConstraintGraph => "constraint_graph",
        }
    }
}

#[derive(Debug)]
/// Error parsing a telemetry specification.
pub(super) struct TelemetryParseError(String);

impl fmt::Display for TelemetryParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for TelemetryParseError {}

pub(super) fn emit_telemetry_outputs(
    requests: &[TelemetryRequest],
    report: &TypecheckReport,
    input: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    if requests.is_empty() {
        return Ok(());
    }
    let input_label = input.display().to_string();
    for request in requests {
        match request.kind {
            TelemetryKind::ConstraintGraph => {
                emit_constraint_graph(request, report, input, &input_label)?;
            }
        }
    }
    Ok(())
}
fn emit_constraint_graph(
    request: &TelemetryRequest,
    report: &TypecheckReport,
    input: &Path,
    input_label: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = request.resolved_path(input);
    let telemetry = build_constraint_graph(report, input_label, &path);
    write_json_file(&path, &telemetry)?;
    eprintln!(
        "[TELEMETRY] constraint_graph を {} へ書き出しました",
        path.display()
    );
    Ok(())
}

fn build_constraint_graph(
    report: &TypecheckReport,
    input_label: &str,
    path: &Path,
) -> TraitResolutionTelemetry {
    let dot_path = path.with_extension("dot").display().to_string();
    TraitResolutionTelemetry::from_report(report, Some(input_label), Some(dot_path))
}

fn default_telemetry_path(kind: &str, input: &Path) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("input");
    let dir = PathBuf::from("tmp/telemetry");
    dir.join(format!("{stem}-{kind}.json"))
}
