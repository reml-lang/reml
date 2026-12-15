//! Parses output control and telemetry arguments independently of output, generation, and inference.
use super::telemetry_output::TelemetryRequest;
use reml_frontend::output::cli::OutputFormat;

#[derive(Default)]
pub(super) struct OutputOptions {
    pub(super) emit_effects: bool,
    pub(super) emit_diagnostics: bool,
    pub(super) emit_audit: bool,
    pub(super) show_stage_context: bool,
    pub(super) diagnostics_stream: bool,
    pub(super) fail_on_warning: bool,
    pub(super) output_format: OutputFormat,
    pub(super) telemetry_requests: Vec<TelemetryRequest>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    options: &mut OutputOptions,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--emit-effects" => options.emit_effects = true,
        "--emit-diagnostics" => options.emit_diagnostics = true,
        "--emit-audit" | "--emit-audit-log" => options.emit_audit = true,
        "--show-stage-context" => options.show_stage_context = true,
        "--diagnostics-stream" => options.diagnostics_stream = true,
        "--fail-on-warning" => options.fail_on_warning = true,
        "--output" | "--format" => {
            let value = args
                .next()
                .ok_or("--output は human|json|lsp|lsp-derive のいずれかを指定してください")?;
            options.output_format = OutputFormat::parse(&value)?;
        }
        "--emit-telemetry" => {
            let value = args
                .next()
                .ok_or("--emit-telemetry は <kind>[=<path>] を伴う必要があります")?;
            let request = TelemetryRequest::parse(&value)?;
            options.telemetry_requests.push(request);
        }
        _ => return Ok(false),
    }
    Ok(true)
}
