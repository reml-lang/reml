use super::*;
mod before {
    use super::*;
    pub(super) fn expected(
        expected: impl Into<Cow<'static, str>>,
        offset: usize,
    ) -> PlanDiagnostic {
        PlanDiagnostic {
            code: "parse.expected".into(),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Syntactic,
            unexpected: None,
            expected: SmallVec::from_buf([expected.into()]),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: offset,
                end: offset,
            }),
            action: None,
            stage: None,
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }
    pub(super) fn verification(code: impl Into<String>) -> PlanDiagnostic {
        PlanDiagnostic {
            code: Cow::Owned(code.into()),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Contract,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: None,
            action: None,
            stage: Some("verification".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }
    pub(super) fn resource(code: impl Into<String>, offset: usize) -> PlanDiagnostic {
        PlanDiagnostic {
            code: Cow::Owned(code.into()),
            message: None,
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Resource,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan {
                start: offset,
                end: offset,
            }),
            action: None,
            stage: Some("execution".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }
    pub(super) fn lexical_diagnostics(output: &lexer_engine::LexerOutput) -> Vec<PlanDiagnostic> {
        output
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let primary_span = diagnostic.span.as_ref().map(|span| ByteSpan {
                    start: span.start.byte,
                    end: span.end.byte,
                });
                let unexpected = primary_span.as_ref().and_then(|span| {
                    output
                        .source()
                        .get(span.start..span.end)
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                });
                let mut context = SmallVec::new();
                if let Some(mode) = &diagnostic.mode {
                    context.push(format!("mode:{mode}").into());
                }
                if let Some(rule) = &diagnostic.rule {
                    context.push(format!("rule:{rule}").into());
                }
                let notes = diagnostic
                    .related_rule
                    .iter()
                    .map(|rule| format!("related rule: {rule}"))
                    .collect();
                PlanDiagnostic {
                    code: Cow::Owned(diagnostic.code.clone()),
                    message: None,
                    severity: DiagnosticSeverity::Error,
                    cause: DiagnosticCause::Lexical,
                    unexpected,
                    expected: SmallVec::new(),
                    context,
                    secondary_spans: Vec::new(),
                    primary_span,
                    action: None,
                    stage: Some("lexer".into()),
                    notes,
                    extensions: BTreeMap::new(),
                    fix: None,
                }
            })
            .collect()
    }
    pub(super) fn render_diagnostics_human(diagnostics: &[PlanDiagnostic]) -> String {
        diagnostics
            .iter()
            .map(|diagnostic| {
                let severity = match diagnostic.severity {
                    DiagnosticSeverity::Error => "error",
                    DiagnosticSeverity::Warning => "warning",
                    DiagnosticSeverity::Info => "info",
                };
                let span = diagnostic
                    .primary_span
                    .as_ref()
                    .map(|span| format!("{}..{}", span.start, span.end))
                    .unwrap_or_else(|| "-".into());
                let mut line = format!("{severity}[{}] at {span}", diagnostic.code);
                if let Some(message) = &diagnostic.message {
                    line.push_str(": ");
                    line.push_str(message);
                } else if let Some(unexpected) = &diagnostic.unexpected {
                    line.push_str(&format!(": unexpected {unexpected:?}"));
                }
                if !diagnostic.expected.is_empty() {
                    line.push_str("; expected ");
                    line.push_str(
                        &diagnostic
                            .expected
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                }
                if !diagnostic.context.is_empty() {
                    line.push_str("; in ");
                    line.push_str(&diagnostic.context.join(" > "));
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
#[test]
fn constructors_keep_json_defaults_spans_and_causes() {
    for offset in [0, 1, usize::MAX] {
        for expected in [Cow::Borrowed("token"), Cow::Owned("日本語".into())] {
            assert_eq!(
                PlanDiagnostic::expected(expected.clone(), offset),
                before::expected(expected, offset)
            );
        }
        assert_eq!(
            PlanDiagnostic::resource("parse.limit", offset),
            before::resource("parse.limit", offset)
        );
    }
    assert_eq!(
        PlanDiagnostic::verification("parse.invalid"),
        before::verification("parse.invalid")
    );
    let d = PlanDiagnostic::expected("x", 1);
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(
        json,
        serde_json::to_value(before::expected("x", 1)).unwrap()
    );
    assert_eq!(serde_json::from_value::<PlanDiagnostic>(json).unwrap(), d);
}
#[test]
fn renderer_preserves_priority_separators_multiline_and_optional_fields() {
    let mut all = vec![];
    for severity in [
        DiagnosticSeverity::Error,
        DiagnosticSeverity::Warning,
        DiagnosticSeverity::Info,
    ] {
        for span in [None, Some(ByteSpan { start: 1, end: 7 })] {
            for message in [None, Some("説明\n次行".to_string())] {
                for unexpected in [None, Some("\"改行\n".to_string())] {
                    let mut d = PlanDiagnostic::verification("parse.probe");
                    d.severity = severity;
                    d.primary_span = span.clone();
                    d.message = message.clone();
                    d.unexpected = unexpected;
                    d.expected
                        .extend([Cow::Borrowed("A"), Cow::Owned("B, C".into())]);
                    d.context.extend([Arc::from("outer"), Arc::from("内側")]);
                    all.push(d);
                }
            }
        }
    }
    assert_eq!(
        render_diagnostics_human(&all),
        before::render_diagnostics_human(&all)
    );
    assert_eq!(render_diagnostics_human(&[]), "");
    let d = PlanDiagnostic::verification("empty");
    assert_eq!(
        render_diagnostics_human(std::slice::from_ref(&d)),
        before::render_diagnostics_human(&[d])
    );
}
#[test]
fn lexer_projection_keeps_unicode_empty_invalid_spans_and_context_order() {
    use crate::lexer::{LexerDiagnostic, SourcePosition, SourceSpan};
    let mut diagnostics = vec![];
    for (start, end) in [(0, 3), (3, 4), (1, 3), (4, 4), (0, 99)] {
        diagnostics.push(LexerDiagnostic {
            code: "lex.probe".into(),
            rule: Some("r".into()),
            related_rule: Some("other".into()),
            mode: Some("m".into()),
            span: Some(SourceSpan {
                source_id: Arc::new("src".into()),
                start: SourcePosition {
                    byte: start,
                    line: 1,
                    column: 1,
                },
                end: SourcePosition {
                    byte: end,
                    line: 1,
                    column: 2,
                },
            }),
        });
    }
    diagnostics.push(LexerDiagnostic {
        code: "lex.none".into(),
        rule: None,
        related_rule: None,
        mode: None,
        span: None,
    });
    let output:lexer_engine::LexerOutput=serde_json::from_value(serde_json::json!({"source_id":"src","_source":"日x","tokens":[],"diagnostics":diagnostics,"complete":false})).unwrap();
    let actual = lexical_diagnostics(&output);
    let old = before::lexical_diagnostics(&output);
    assert_eq!(actual, old);
    assert_eq!(
        serde_json::to_vec(&actual).unwrap(),
        serde_json::to_vec(&old).unwrap()
    );
    assert_eq!(
        render_diagnostics_human(&actual),
        before::render_diagnostics_human(&old)
    );
    assert_eq!(actual[0].unexpected.as_deref(), Some("日"));
    assert_eq!(
        actual[0]
            .context
            .iter()
            .map(|s| s.as_ref())
            .collect::<Vec<_>>(),
        vec!["mode:m", "rule:r"]
    );
}
