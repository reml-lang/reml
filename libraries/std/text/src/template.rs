//! Minimal extension for `std.text.template`.
//!
//! Implements an empty registry and literal template compilation, string rendering,
//! and diagnostic conversion. Filter registries, sink rendering, and capability
//! checks are reserved for future work.

use crate::prelude::collectors::Map;
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};

#[derive(Debug, Clone, Default)]
pub struct TemplateFilterRegistry;

impl TemplateFilterRegistry {
    pub fn empty() -> Self {
        Self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateProgram {
    source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    ParseError(String),
    RenderFailure(String),
}

pub fn compile(
    template: &str,
    _registry: &TemplateFilterRegistry,
) -> Result<TemplateProgram, TemplateError> {
    if template.contains("{%") {
        return Err(TemplateError::ParseError(
            "control blocks are not supported in current template lane".into(),
        ));
    }
    Ok(TemplateProgram {
        source: template.to_string(),
    })
}

pub fn render_to_string(
    program: &TemplateProgram,
    _context: Map<String, String>,
) -> Result<String, TemplateError> {
    Ok(program.source.clone())
}

pub fn to_diagnostic(error: TemplateError) -> GuardDiagnostic {
    let (code, message) = match error {
        TemplateError::ParseError(message) => ("template.render.failure", message),
        TemplateError::RenderFailure(message) => ("template.render.failure", message),
    };

    GuardDiagnostic {
        code,
        domain: "template",
        severity: DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions: serde_json::Map::new(),
        audit_metadata: serde_json::Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_text_template_extension_lane_root() {
        let registry = TemplateFilterRegistry::empty();
        let program = compile("hello reml", &registry).expect("template should compile");
        let context = Map::<String, String>::new();
        let rendered = render_to_string(&program, context).expect("render should succeed");
        assert_eq!(rendered, "hello reml");
    }

    #[test]
    fn template_lane_reports_parse_failure_as_diagnostic() {
        let error = compile("{% if user %}", &TemplateFilterRegistry::empty())
            .expect_err("control blocks should be rejected in current lane");
        let diagnostic = to_diagnostic(error);
        assert_eq!(diagnostic.code, "template.render.failure");
        assert_eq!(diagnostic.domain, "template");
    }
}
