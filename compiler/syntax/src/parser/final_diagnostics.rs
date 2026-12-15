//! Postprocesses diagnostics in a single owned vector, in compatibility, trace, and AST order.

use super::ast::Module;
use super::path_syntax::PathSyntaxNode;
use super::{
    collect_attribute_diagnostics, collect_effect_handler_diagnostics,
    collect_effect_operation_diagnostics, collect_top_level_expr_diagnostics, compatibility_syntax,
    CompatibilitySyntaxOccurrence,
};
use crate::diagnostic::{DiagnosticBuilder, DiagnosticSeverity, FrontendDiagnostic};
use crate::streaming::TraceFrame;
use crate::token::Token;

/// Owns only the diagnostics being postprocessed and operates independently of parser, flow, and packrat state.
pub(super) struct FinalDiagnostics {
    diagnostics: Vec<FrontendDiagnostic>,
}

impl FinalDiagnostics {
    pub(super) fn new(
        builder: DiagnosticBuilder,
        parser_diagnostics: Vec<FrontendDiagnostic>,
    ) -> Self {
        let mut diagnostics = builder.into_vec();
        diagnostics.extend(parser_diagnostics);
        Self { diagnostics }
    }

    fn parse_complete(&self, has_ast: bool, parse_errors_empty: bool) -> bool {
        has_ast
            && parse_errors_empty
            && self
                .diagnostics
                .iter()
                .all(|diagnostic| diagnostic.severity_or_default() != DiagnosticSeverity::Error)
    }

    pub(super) fn append_compatibility(
        &mut self,
        tokens: &[Token],
        source: &str,
        module: Option<&Module>,
        paths: &[PathSyntaxNode],
        parse_errors_empty: bool,
    ) -> Vec<CompatibilitySyntaxOccurrence> {
        let parse_complete = self.parse_complete(module.is_some(), parse_errors_empty);
        let mut compatibility_syntax = compatibility_syntax::index_compatibility_syntax(
            tokens,
            source,
            parse_complete,
            module,
        );
        if let Some(module) = module {
            compatibility_syntax.extend(compatibility_syntax::index_import_compatibility(
                module,
                tokens,
                source,
                parse_complete,
            ));
            compatibility_syntax.extend(compatibility_syntax::index_path_compatibility(
                paths,
                source,
                parse_complete,
            ));
            compatibility_syntax.sort_by_key(|occurrence| occurrence.span.start);
        }
        self.diagnostics
            .extend(compatibility_syntax::compatibility_syntax_diagnostics(
                &compatibility_syntax,
            ));
        compatibility_syntax
    }

    pub(super) fn append_span_trace(&mut self, span_trace: &[TraceFrame]) {
        if !span_trace.is_empty() {
            for diagnostic in &mut self.diagnostics {
                if diagnostic.span_trace.is_empty() {
                    diagnostic.set_span_trace(span_trace.to_vec());
                }
            }
        }
    }

    pub(super) fn append_module_diagnostics(
        &mut self,
        module: Option<&Module>,
        allow_top_level_expr: bool,
    ) {
        if let Some(module) = module {
            collect_effect_handler_diagnostics(module, &mut self.diagnostics);
            collect_effect_operation_diagnostics(module, &mut self.diagnostics);
            collect_attribute_diagnostics(module, &mut self.diagnostics);
            if !allow_top_level_expr {
                collect_top_level_expr_diagnostics(module, &mut self.diagnostics);
            }
        }
    }

    pub(super) fn into_vec(self) -> Vec<FrontendDiagnostic> {
        self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::Span;

    #[test]
    fn parse_completion_keeps_ast_error_and_severity_conditions() {
        for severity in [
            None,
            Some(DiagnosticSeverity::Warning),
            Some(DiagnosticSeverity::Error),
        ] {
            let mut diagnostic = FrontendDiagnostic::new("後処理診断");
            diagnostic.severity = severity;
            let owner = FinalDiagnostics::new(DiagnosticBuilder::new(), vec![diagnostic]);
            for has_ast in [false, true] {
                for errors_empty in [false, true] {
                    assert_eq!(
                        owner.parse_complete(has_ast, errors_empty),
                        has_ast && errors_empty && severity == Some(DiagnosticSeverity::Warning)
                    );
                }
            }
        }
    }

    #[test]
    fn span_trace_fills_only_empty_diagnostics_and_preserves_existing_frames() {
        let mut existing = FrontendDiagnostic::new("既存trace");
        existing.set_span_trace(vec![TraceFrame {
            label: Some("既存".into()),
            span: Span::new(1, 2),
        }]);
        let mut owner = FinalDiagnostics::new(
            DiagnosticBuilder::new(),
            vec![existing, FrontendDiagnostic::new("空trace")],
        );
        owner.append_span_trace(&[]);
        assert!(owner.diagnostics[1].span_trace.is_empty());
        let incoming = [TraceFrame {
            label: Some("追加".into()),
            span: Span::new(8, 9),
        }];
        owner.append_span_trace(&incoming);
        owner.append_span_trace(&[TraceFrame {
            label: None,
            span: Span::new(20, 21),
        }]);
        let output = owner.into_vec();
        assert_eq!(output[0].span_trace.len(), 1);
        assert_eq!(output[0].span_trace[0].span, Span::new(1, 2));
        assert_eq!(output[0].span_trace[0].label.as_deref(), Some("既存"));
        assert_eq!(output[1].span_trace.len(), 1);
        assert_eq!(output[1].span_trace[0].span, Span::new(8, 9));
        assert_eq!(output[1].span_trace[0].label.as_deref(), Some("追加"));
    }
}
