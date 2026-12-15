use super::*;
use crate::diagnostic::recover::{ExpectedToken, ExpectedTokensSummary};
use crate::streaming::StreamingStateConfig;
mod original {
    use super::*;
    /// Records a streaming parse error in the packrat cache.
    pub(super) fn record_streaming_error(
        streaming_state: &StreamingState,
        err: &Simple<TokenKind>,
        tokens: &[Token],
        formatted: &FormattedSimpleError,
    ) {
        let span = convert_range(err.span());
        streaming_state.push_span_trace(Some(SmolStr::new_inline("parser.simple_error")), span);

        let mut sample_tokens: SmallVec<[TokenSample; 8]> = SmallVec::new();
        let context_start = span.start.saturating_sub(16);
        let context_end = span.end.saturating_add(16);
        for token in tokens
            .iter()
            .filter(|token| !matches!(token.kind, TokenKind::Whitespace | TokenKind::Comment))
        {
            if token.span.end < context_start || token.span.start > context_end {
                continue;
            }
            let kind_label = format!("{:?}", token.kind);
            let lexeme = token.lexeme.as_deref().unwrap_or_default();
            sample_tokens.push(TokenSample {
                kind: SmolStr::from(kind_label),
                lexeme: SmolStr::from(lexeme),
            });
            if sample_tokens.len() >= 8 {
                break;
            }
        }
        if sample_tokens.is_empty() {
            sample_tokens.push(TokenSample {
                kind: SmolStr::new_inline("None"),
                lexeme: SmolStr::new_inline(""),
            });
        }

        let expectation_labels = formatted.summary.tokens();
        let expectations: Vec<StreamingExpectation> = expectation_labels
            .iter()
            .map(|label| StreamingExpectation {
                description: SmolStr::from(label.as_str()),
            })
            .collect();
        let summary_humanized = if let Some(text) = formatted.summary.humanized.as_ref() {
            Some(SmolStr::from(text.as_str()))
        } else if !formatted.message.is_empty() {
            Some(SmolStr::from(formatted.message.as_str()))
        } else {
            None
        };
        let summary = if summary_humanized.is_some() || !expectation_labels.is_empty() {
            Some(ExpectationSummary {
                humanized: summary_humanized,
                alternatives: expectation_labels.into_iter().map(SmolStr::from).collect(),
            })
        } else {
            None
        };

        let entry = PackratEntry::new(sample_tokens, expectations, summary);
        let range_start = span.start;
        let mut range_end = span.end;
        if range_end <= range_start {
            range_end = range_start.saturating_add(1);
        }
        let parser_id = 1;
        let range = range_start..range_end;
        const PACKRAT_WARM_CONSUMERS: usize = 6;
        // packrat miss
        let _ = streaming_state.lookup_packrat(parser_id, range.clone());
        streaming_state.store_packrat(parser_id, range.clone(), entry);
        // warm consumers such as the LSP, CLI, and audit output
        for _ in 0..PACKRAT_WARM_CONSUMERS {
            let _ = streaming_state.lookup_packrat(parser_id, range.clone());
        }
    }

    /// Records a successful streaming parse in the packrat cache.
    pub(super) fn record_streaming_success(streaming_state: &StreamingState, span: Span) {
        streaming_state.push_span_trace(Some(SmolStr::new_inline("parser.success")), span);

        let mut sample_tokens: SmallVec<[TokenSample; 8]> = SmallVec::new();
        sample_tokens.push(TokenSample {
            kind: SmolStr::new_inline("Success"),
            lexeme: SmolStr::new_inline("function"),
        });

        let summary = Some(ExpectationSummary {
            humanized: Some(SmolStr::new_inline("success")),
            alternatives: Vec::new(),
        });

        let entry = PackratEntry::new(sample_tokens, Vec::new(), summary);
        let parser_id = 2;
        let range_start = span.start;
        let mut range_end = span.end;
        if range_end <= range_start {
            range_end = range_start.saturating_add(1);
        }
        let range = range_start..range_end;
        const PACKRAT_WARM_CONSUMERS: usize = 2;
        let _ = streaming_state.lookup_packrat(parser_id, range.clone());
        streaming_state.store_packrat(parser_id, range.clone(), entry);
        for _ in 0..PACKRAT_WARM_CONSUMERS {
            let _ = streaming_state.lookup_packrat(parser_id, range.clone());
        }
    }
}
fn observation(state: &StreamingState) -> serde_json::Value {
    // Reading the snapshot or all entries leaves the lookup counters unchanged.
    serde_json::json!({
        "metrics": state.metrics_snapshot(), "snapshot": state.packrat_snapshot(),
        "entries": state.packrat_cache_entries(), "trace": state.drain_span_trace(),
    })
}
fn formatted(humanized: Option<&str>, message: &str, alternatives: bool) -> FormattedSimpleError {
    FormattedSimpleError {
        inserted_delimiter: None,
        message: message.to_string(),
        summary: ExpectedTokensSummary {
            message_key: Some("parser.expected".to_string()),
            locale_args: vec!["未使用の引数".to_string()],
            context_note: Some("未使用の文脈".to_string()),
            humanized: humanized.map(str::to_string),
            alternatives: if alternatives {
                vec![
                    ExpectedToken::keyword("let"),
                    ExpectedToken::eof(),
                    ExpectedToken::keyword("let"),
                ]
            } else {
                Vec::new()
            },
        },
    }
}
#[test]
fn sample_window_limit_trivia_lexeme_and_expectation_priority_keep_complete_entries() {
    let mut tokens = vec![
        Token::with_lexeme(TokenKind::Whitespace, Span::new(20, 50), " "),
        Token::with_lexeme(TokenKind::Comment, Span::new(20, 50), "// コメント"),
        Token::with_lexeme(TokenKind::Identifier, Span::new(0, 15), "遠い前"),
        Token::with_lexeme(TokenKind::Identifier, Span::new(0, 16), "前端境界"),
        Token::new(TokenKind::IntLiteral, Span::new(30, 31)),
    ];
    for i in 0..12 {
        tokens.push(Token::with_lexeme(
            TokenKind::Identifier,
            Span::new(32 + i, 33 + i),
            format!("字面🦀{i}"),
        ));
    }
    tokens.push(Token::with_lexeme(
        TokenKind::Identifier,
        Span::new(50, 51),
        "後端境界",
    ));
    tokens.push(Token::with_lexeme(
        TokenKind::Identifier,
        Span::new(51, 52),
        "遠い後",
    ));
    let input_before = serde_json::to_value(&tokens).unwrap();
    for token_input in [
        &tokens[..],
        &tokens[..2],
        &tokens[3..5],
        &tokens[tokens.len() - 2..],
        &[],
    ] {
        for (start, end) in [
            (0, 0),
            (32, 34),
            (34, 32),
            (u32::MAX as usize, u32::MAX as usize),
        ] {
            let range = start..end;
            for humanized in [None, Some(""), Some(" \t "), Some("人向け🦀")] {
                for message in ["", "代替メッセージ🦀"] {
                    for alternatives in [false, true] {
                        let formatted = formatted(humanized, message, alternatives);
                        let error = Simple::custom(range.clone(), "元のエラー");
                        let before = StreamingState::default();
                        let after = StreamingState::default();
                        original::record_streaming_error(&before, &error, token_input, &formatted);
                        record_streaming_error(&after, &error, token_input, &formatted);
                        let expected = observation(&before);
                        let actual = observation(&after);
                        assert_eq!(expected, actual);
                        assert_eq!(actual["metrics"]["packrat"]["queries"], 7);
                        assert_eq!(actual["metrics"]["packrat"]["hits"], 6);
                        assert!(
                            actual["entries"][0]["entry"]["sample_tokens"]
                                .as_array()
                                .unwrap()
                                .len()
                                <= 8
                        );
                    }
                }
            }
        }
    }
    assert_eq!(serde_json::to_value(tokens).unwrap(), input_before);
}
#[test]
fn mixed_success_error_replacement_budget_disabled_cache_and_trace_limits_keep_counts() {
    let tokens = vec![Token::with_lexeme(
        TokenKind::Identifier,
        Span::new(2, 3),
        "名前🦀",
    )];
    let formatted = formatted(None, "構文エラー", true);
    for packrat_enabled in [false, true] {
        for trace_enabled in [false, true] {
            for packrat_budget_bytes in [0, 1, 128, 4 * 1024 * 1024] {
                for trace_limit in [0, 1, 2, 128] {
                    let config = StreamingStateConfig {
                        packrat_enabled,
                        trace_enabled,
                        packrat_budget_bytes,
                        trace_limit,
                    };
                    let before = StreamingState::new(config.clone());
                    let after = StreamingState::new(config);
                    // Cover repeated recording of a range, distinct parser IDs, reversed, empty, and maximum ranges, and eviction under the budget.
                    for (error_event, span) in [
                        (true, Span::new(2, 3)),
                        (true, Span::new(2, 3)),
                        (false, Span::new(2, 3)),
                        (false, Span::new(2, 3)),
                        (false, Span::new(9, 4)),
                        (true, Span::new(0, 0)),
                        (false, Span::new(u32::MAX, u32::MAX)),
                    ] {
                        if error_event {
                            let error =
                                Simple::custom(span.start as usize..span.end as usize, "診断");
                            original::record_streaming_error(&before, &error, &tokens, &formatted);
                            record_streaming_error(&after, &error, &tokens, &formatted);
                        } else {
                            original::record_streaming_success(&before, span);
                            record_streaming_success(&after, span);
                        }
                        assert_eq!(
                            serde_json::to_value(before.metrics_snapshot()).unwrap(),
                            serde_json::to_value(after.metrics_snapshot()).unwrap()
                        );
                        assert_eq!(
                            serde_json::to_value(before.packrat_cache_entries()).unwrap(),
                            serde_json::to_value(after.packrat_cache_entries()).unwrap()
                        );
                    }
                    assert_eq!(observation(&before), observation(&after));
                }
            }
        }
    }
}
