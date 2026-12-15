//! Builds trace events and their IDs. The parent module declares the public types, and each event owns its label.
use super::ast::{HandlerDecl, ModuleHeader, UseDecl};
use super::{ParserTraceEvent, ParserTraceEventKind};
use crate::span::Span;
use smol_str::SmolStr;
/// Builds the trace event identifier.
fn trace_id(prefix: &str, kind: &str) -> SmolStr {
    SmolStr::from(format!("{prefix}::{kind}"))
}

/// Builds an expression trace identifier.
fn expr_trace_id(kind: &str) -> SmolStr {
    trace_id("syntax:expr", kind)
}

/// Builds an effect trace identifier.
fn effect_trace_id(kind: &str) -> SmolStr {
    trace_id("syntax:effect", kind)
}

/// Builds a handler trace identifier.
fn handler_trace_id(kind: &str) -> SmolStr {
    trace_id("syntax:handler", kind)
}

/// Builds an operation trace identifier.
fn operation_trace_id(kind: &str) -> SmolStr {
    trace_id("syntax:operation", kind)
}

impl ParserTraceEvent {
    /// Builds the event for accepting a module header.
    pub(super) fn module_header(header: &ModuleHeader) -> Self {
        Self {
            trace_id: SmolStr::new_inline("syntax:module-header"),
            kind: ParserTraceEventKind::ModuleHeaderAccepted,
            span: header.span,
            label: Some(header.path.render()),
        }
    }

    /// Builds the event for accepting a use declaration.
    pub(super) fn use_decl(decl: &UseDecl) -> Self {
        Self {
            trace_id: SmolStr::new_inline("syntax:use"),
            kind: ParserTraceEventKind::UseDeclAccepted,
            span: decl.span,
            label: Some(decl.tree.render()),
        }
    }

    /// Builds the event for entering an expression.
    pub(super) fn expr_enter(kind: &str, span: Span) -> Self {
        Self::expr_event(kind, span, ParserTraceEventKind::ExprEnter)
    }

    /// Builds the event for leaving an expression.
    pub(super) fn expr_leave(kind: &str, span: Span) -> Self {
        Self::expr_event(kind, span, ParserTraceEventKind::ExprLeave)
    }

    /// Builds the event for entering an effect block.
    pub(super) fn effect_enter(kind: &str, span: Span, label: Option<String>) -> Self {
        Self::effect_event(kind, span, label, ParserTraceEventKind::EffectEnter)
    }

    /// Builds the event for leaving an effect block.
    pub(super) fn effect_exit(kind: &str, span: Span, label: Option<String>) -> Self {
        Self::effect_event(kind, span, label, ParserTraceEventKind::EffectExit)
    }

    /// Builds the event for accepting a handler.
    pub(super) fn handler(handler: &HandlerDecl) -> Self {
        Self {
            trace_id: handler_trace_id(handler.name.name.as_str()),
            kind: ParserTraceEventKind::HandlerAccepted,
            span: handler.span,
            label: Some(handler.name.name.clone()),
        }
    }

    /// Builds the event for resuming an operation.
    pub(super) fn operation_resume(label: impl Into<String>, span: Span) -> Self {
        Self {
            trace_id: operation_trace_id("resume"),
            kind: ParserTraceEventKind::OperationResume,
            span,
            label: Some(label.into()),
        }
    }
}

impl ParserTraceEventKind {
    /// Returns the label for audit records and output.
    pub fn label(&self) -> &'static str {
        match self {
            ParserTraceEventKind::ModuleHeaderAccepted => "module_header_accepted",
            ParserTraceEventKind::UseDeclAccepted => "use_decl_accepted",
            ParserTraceEventKind::ExprEnter => "expr_enter",
            ParserTraceEventKind::ExprLeave => "expr_leave",
            ParserTraceEventKind::EffectEnter => "effect_enter",
            ParserTraceEventKind::EffectExit => "effect_exit",
            ParserTraceEventKind::HandlerAccepted => "handler_accepted",
            ParserTraceEventKind::OperationResume => "operation_resume",
        }
    }
}

impl ParserTraceEvent {
    fn expr_event(kind: &str, span: Span, event_kind: ParserTraceEventKind) -> Self {
        Self {
            trace_id: expr_trace_id(kind),
            kind: event_kind,
            span,
            label: Some(kind.to_string()),
        }
    }
}

impl ParserTraceEvent {
    fn effect_event(
        kind: &str,
        span: Span,
        label: Option<String>,
        event_kind: ParserTraceEventKind,
    ) -> Self {
        Self {
            trace_id: effect_trace_id(kind),
            kind: event_kind,
            span,
            label,
        }
    }
}

#[cfg(test)]
#[path = "trace_events_tests.rs"]
mod tests;
