use super::*;
mod original {
    use super::*;
    /// Converts a Chumsky error into a formatted parser error.
    pub(super) fn format_simple_error(err: &Simple<TokenKind>) -> FormattedSimpleError {
        let summary = build_expected_summary(err);
        let message = match err.reason() {
            SimpleReason::Unexpected | SimpleReason::Unclosed { .. } => {
                "構文エラー: 入力を解釈できません".to_string()
            }
            SimpleReason::Custom(msg) => msg.clone(),
        };

        FormattedSimpleError {
            message,
            summary,
            inserted_delimiter: None,
        }
    }

    /// Converts a formatted parser error into a diagnostic.
    pub(super) fn build_diagnostic_from_error(
        span: Option<Span>,
        error: FormattedSimpleError,
    ) -> FrontendDiagnostic {
        let FormattedSimpleError {
            message, summary, ..
        } = error;
        let mut diagnostic = FrontendDiagnostic::new(message)
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_code(CODE_EXPECTED_TOKENS);
        if let Some(span) = span {
            diagnostic = diagnostic.with_span(span);
        }
        diagnostic = diagnostic.apply_expected_summary(&summary);
        if summary.has_alternatives() {
            if let Some(text) = summary.humanized.clone() {
                diagnostic.add_note(DiagnosticNote::new("recover.expected_tokens", text));
            }
        }
        diagnostic.with_recoverability(Recoverability::Recoverable)
    }

    /// Builds a summary of the expected tokens.
    pub(super) fn build_expected_summary(err: &Simple<TokenKind>) -> ExpectedTokensSummary {
        let mut collector = ExpectedTokenCollector::new();
        let label = err.label().and_then(|text| {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });
        let expectations: Vec<Option<TokenKind>> = err.expected().cloned().collect();
        let is_expr_context = is_expression_recover_context(&expectations);

        if let Some(label) = &label {
            collector.push(ExpectedToken::rule(label.clone()));
        }
        if is_expr_context {
            collector.extend(expression_expected_tokens());
        } else {
            for expectation in &expectations {
                match expectation {
                    Some(kind) => collector.extend(token_kind_expectations(kind)),
                    None => collector.push(ExpectedToken::eof()),
                }
            }
        }
        let mut summary = collector.summarize();
        if summary.context_note.is_none() {
            if expectations
                .iter()
                .any(|expectation| matches!(expectation, Some(TokenKind::RParen)))
            {
                summary.context_note = Some("`(` に対応する `)` が必要です".to_string());
            } else if is_expr_context {
                summary.context_note = Some(
                    label
                        .as_ref()
                        .map(|name| format!("演算子の後に {name} が必要です"))
                        .unwrap_or_else(|| "演算子の後に式が必要です".to_string()),
                );
            } else if let Some(label) = label {
                summary.context_note = Some(format!("{label} が必要です"));
            }
        }
        summary
    }

    /// Builds a parse error from an expected-token summary.
    pub(super) fn build_parse_error(span: Span, summary: &ExpectedTokensSummary) -> ParseError {
        let mut context = Vec::new();
        if let Some(text) = summary.context_note.as_ref() {
            if !text.trim().is_empty() {
                context.push(text.clone());
            }
        }
        if let Some(text) = summary.humanized.as_ref() {
            if !text.trim().is_empty() {
                context.push(text.clone());
            }
        }
        let mut error = ParseError::new(span, summary.alternatives.clone());
        error.context = context;
        error
    }

    pub(super) fn absorb(this: &mut FormattedSimpleError, other: FormattedSimpleError) {
        this.summary.merge_with(&other.summary);
        if this.message.is_empty() {
            this.message = other.message;
        }
    }
}

fn summary(
    humanized: Option<&str>,
    context: Option<&str>,
    alternatives: bool,
) -> ExpectedTokensSummary {
    ExpectedTokensSummary {
        message_key: Some("parser.expected".to_string()),
        locale_args: vec!["第一".to_string(), "第二".to_string()],
        humanized: humanized.map(str::to_string),
        context_note: context.map(str::to_string),
        alternatives: if alternatives {
            vec![ExpectedToken::keyword("let"), ExpectedToken::eof()]
        } else {
            Vec::new()
        },
    }
}
#[test]
fn simple_reason_label_and_expectation_matrix_keeps_same_error_iteration_and_summary() {
    use chumsky::Error as ChumskyError;
    let inputs = [
        Vec::new(),
        vec![None],
        vec![Some(TokenKind::KeywordFn)],
        vec![Some(TokenKind::RParen)],
        vec![
            Some(TokenKind::Identifier),
            Some(TokenKind::IntLiteral),
            Some(TokenKind::LParen),
        ],
        vec![
            Some(TokenKind::UpperIdentifier),
            Some(TokenKind::IntLiteral),
            Some(TokenKind::LParen),
            Some(TokenKind::RParen),
            None,
        ],
        vec![
            Some(TokenKind::StringLiteral),
            Some(TokenKind::KeywordUse),
            None,
        ],
    ];
    for expectations in inputs {
        for label in [None, Some(""), Some(" \t "), Some(" 式 "), Some("規則🦀")] {
            for reason in 0..3 {
                let error = match reason {
                    0 => Simple::expected_input_found(
                        3..7,
                        expectations.clone(),
                        Some(TokenKind::KeywordAs),
                    ),
                    1 => Simple::unclosed_delimiter(
                        1..2,
                        TokenKind::LParen,
                        3..7,
                        TokenKind::RParen,
                        None,
                    ),
                    _ => Simple::custom(3..7, "カスタム診断🦀"),
                };
                let error = match label {
                    Some(label) => error.with_label(label),
                    None => error,
                };
                // Borrow the same Simple error for both paths. Independently built hash sets may iterate in different orders.
                let before = original::format_simple_error(&error);
                let after = format_simple_error(&error);
                assert_eq!(before.message, after.message);
                assert_eq!(
                    serde_json::to_value(&before.summary).unwrap(),
                    serde_json::to_value(&after.summary).unwrap()
                );
                assert_eq!(
                    serde_json::to_value(original::build_expected_summary(&error)).unwrap(),
                    serde_json::to_value(build_expected_summary(&error)).unwrap()
                );
                if reason == 2 {
                    assert_eq!(after.message, "カスタム診断🦀");
                } else {
                    assert_eq!(after.message, "構文エラー: 入力を解釈できません");
                }
                if reason == 0 && expectations.contains(&Some(TokenKind::RParen)) {
                    assert_eq!(
                        after.summary.context_note.as_deref(),
                        Some("`(` に対応する `)` が必要です")
                    );
                }
            }
        }
    }
}
#[test]
fn diagnostic_and_parse_error_matrix_keeps_all_fields_note_guard_and_context_order() {
    for humanized in [None, Some(""), Some(" \t "), Some("候補🦀")] {
        for context in [None, Some(""), Some("\n "), Some("文脈🦀")] {
            for alternatives in [false, true] {
                let summary = summary(humanized, context, alternatives);
                for span in [None, Some(Span::new(3, 9))] {
                    let error = FormattedSimpleError {
                        inserted_delimiter: None,
                        message: "診断".to_string(),
                        summary: summary.clone(),
                    };
                    let before = original::build_diagnostic_from_error(span, error.clone());
                    let after = build_diagnostic_from_error(span, error);
                    assert_eq!(format!("{before:?}"), format!("{after:?}"));
                    assert_eq!(
                        after.notes.len(),
                        usize::from(alternatives && humanized.is_some())
                    );
                    assert_eq!(after.primary_span(), span);
                    assert_eq!(after.recoverability, Recoverability::Recoverable);
                }
                let before = original::build_parse_error(Span::new(3, 9), &summary);
                let after = build_parse_error(Span::new(3, 9), &summary);
                assert_eq!(format!("{before:?}"), format!("{after:?}"));
                let expected: Vec<String> = [context, humanized]
                    .into_iter()
                    .flatten()
                    .filter(|v| !v.trim().is_empty())
                    .map(str::to_string)
                    .collect();
                assert_eq!(after.context, expected);
                assert_eq!(after.expected, summary.alternatives);
                assert!(!after.committed);
                assert!(
                    after.notes.is_empty()
                        && after.unicode.is_none()
                        && after.span_trace.is_empty()
                );
            }
        }
    }
}
#[test]
fn absorb_merges_summary_before_conditional_message_move_without_replacing_nonempty_message() {
    for message in ["", "既存", " "] {
        for other_message in ["", "次の診断🦀"] {
            for first_alternatives in [false, true] {
                for other_alternatives in [false, true] {
                    let value = FormattedSimpleError {
                        inserted_delimiter: None,
                        message: message.to_string(),
                        summary: summary(Some("先"), Some("先文脈"), first_alternatives),
                    };
                    let other = FormattedSimpleError {
                        inserted_delimiter: None,
                        message: other_message.to_string(),
                        summary: summary(Some("後"), Some("後文脈"), other_alternatives),
                    };
                    let mut before = value.clone();
                    original::absorb(&mut before, other.clone());
                    let mut after = value;
                    after.absorb(other);
                    assert_eq!(before.message, after.message);
                    assert_eq!(
                        serde_json::to_value(&before.summary).unwrap(),
                        serde_json::to_value(&after.summary).unwrap()
                    );
                    assert_eq!(
                        after.message,
                        if message.is_empty() {
                            other_message
                        } else {
                            message
                        }
                    );
                }
            }
        }
    }
}
