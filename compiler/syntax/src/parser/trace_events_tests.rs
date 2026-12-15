use super::*;
use crate::parser::ast::{Ident, ModulePath, UseTree, Visibility};
mod original {
    use super::*;
    #[derive(Debug, serde::Serialize)]
    pub(super) struct BeforeEvent {
        trace_id: SmolStr,
        #[serde(rename = "event_kind")]
        kind: ParserTraceEventKind,
        span: Span,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    }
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

    impl BeforeEvent {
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
            Self {
                trace_id: expr_trace_id(kind),
                kind: ParserTraceEventKind::ExprEnter,
                span,
                label: Some(kind.to_string()),
            }
        }

        /// Builds the event for leaving an expression.
        pub(super) fn expr_leave(kind: &str, span: Span) -> Self {
            Self {
                trace_id: expr_trace_id(kind),
                kind: ParserTraceEventKind::ExprLeave,
                span,
                label: Some(kind.to_string()),
            }
        }

        /// Builds the event for entering an effect block.
        pub(super) fn effect_enter(kind: &str, span: Span, label: Option<String>) -> Self {
            Self {
                trace_id: effect_trace_id(kind),
                kind: ParserTraceEventKind::EffectEnter,
                span,
                label,
            }
        }

        /// Builds the event for leaving an effect block.
        pub(super) fn effect_exit(kind: &str, span: Span, label: Option<String>) -> Self {
            Self {
                trace_id: effect_trace_id(kind),
                kind: ParserTraceEventKind::EffectExit,
                span,
                label,
            }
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
}
fn same(before: original::BeforeEvent, after: ParserTraceEvent) {
    assert_eq!(
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(after).unwrap(),
        "event全field/serde省略条件を保持"
    );
}
#[test]
fn expression_and_effect_constructor_matrix_keeps_fields_and_owned_labels() {
    for kind in [
        "",
        "literal",
        "日本語",
        "very-long-kind-for-heap-smolstr-representation",
    ] {
        for span in [Span::new(0, 0), Span::new(2, 9)] {
            same(
                original::BeforeEvent::expr_enter(kind, span),
                ParserTraceEvent::expr_enter(kind, span),
            );
            same(
                original::BeforeEvent::expr_leave(kind, span),
                ParserTraceEvent::expr_leave(kind, span),
            );
            for label in [None, Some(String::new()), Some("効果::操作".into())] {
                same(
                    original::BeforeEvent::effect_enter(kind, span, label.clone()),
                    ParserTraceEvent::effect_enter(kind, span, label.clone()),
                );
                same(
                    original::BeforeEvent::effect_exit(kind, span, label.clone()),
                    ParserTraceEvent::effect_exit(kind, span, label),
                );
            }
        }
    }
}
#[test]
fn header_use_handler_resume_and_public_kind_labels_keep_original_fields() {
    let span = Span::new(1, 9);
    let id = |name: &str| Ident {
        name: name.into(),
        span,
    };
    let path = ModulePath::Root {
        segments: vec![id("日本語"), id("Module")],
    };
    let header = ModuleHeader {
        path: path.clone(),
        visibility: Visibility::Private,
        attrs: Vec::new(),
        span,
    };
    let decl = UseDecl {
        is_pub: true,
        tree: UseTree::Path {
            path,
            alias: Some(id("別名")),
        },
        span,
    };
    let handler = HandlerDecl {
        name: id("H"),
        entries: Vec::new(),
        span,
    };
    same(
        original::BeforeEvent::module_header(&header),
        ParserTraceEvent::module_header(&header),
    );
    same(
        original::BeforeEvent::use_decl(&decl),
        ParserTraceEvent::use_decl(&decl),
    );
    same(
        original::BeforeEvent::handler(&handler),
        ParserTraceEvent::handler(&handler),
    );
    same(
        original::BeforeEvent::operation_resume("resume", span),
        ParserTraceEvent::operation_resume("resume", span),
    );
    for (kind, expected) in [
        (
            ParserTraceEventKind::ModuleHeaderAccepted,
            "module_header_accepted",
        ),
        (ParserTraceEventKind::UseDeclAccepted, "use_decl_accepted"),
        (ParserTraceEventKind::ExprEnter, "expr_enter"),
        (ParserTraceEventKind::ExprLeave, "expr_leave"),
        (ParserTraceEventKind::EffectEnter, "effect_enter"),
        (ParserTraceEventKind::EffectExit, "effect_exit"),
        (ParserTraceEventKind::HandlerAccepted, "handler_accepted"),
        (ParserTraceEventKind::OperationResume, "operation_resume"),
    ] {
        assert_eq!(kind.label(), expected);
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            serde_json::json!(expected)
        );
    }
    assert_eq!(
        std::any::type_name::<ParserTraceEvent>(),
        "reml_syntax::parser::ParserTraceEvent"
    );
    assert_eq!(
        std::any::type_name::<ParserTraceEventKind>(),
        "reml_syntax::parser::ParserTraceEventKind"
    );
}
#[test]
fn resume_into_conversion_is_consumed_once_without_extra_clone() {
    use std::cell::Cell;
    use std::rc::Rc;
    struct CountedLabel {
        calls: Rc<Cell<usize>>,
        text: String,
    }
    impl From<CountedLabel> for String {
        fn from(value: CountedLabel) -> Self {
            value.calls.set(value.calls.get() + 1);
            value.text
        }
    }
    let span = Span::new(3, 7);
    let before_calls = Rc::new(Cell::new(0));
    let after_calls = Rc::new(Cell::new(0));
    let before = original::BeforeEvent::operation_resume(
        CountedLabel {
            calls: before_calls.clone(),
            text: "owned".into(),
        },
        span,
    );
    let after = ParserTraceEvent::operation_resume(
        CountedLabel {
            calls: after_calls.clone(),
            text: "owned".into(),
        },
        span,
    );
    same(before, after);
    assert_eq!(before_calls.get(), 1);
    assert_eq!(after_calls.get(), 1);
}
