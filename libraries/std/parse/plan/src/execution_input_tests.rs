use super::*;

mod before {
    use super::{lexer, lexer_engine, InputKind};
    pub(super) enum ExecutionInput<'a> {
        Text(&'a str),
        Bytes(&'a [u8]),
        Tokens {
            output: &'a lexer_engine::LexerOutput,
            tokens: Vec<&'a lexer::LexToken>,
        },
    }

    impl<'a> ExecutionInput<'a> {
        pub(super) fn tokens(output: &'a lexer_engine::LexerOutput) -> Self {
            Self::Tokens {
                output,
                tokens: output.semantic_tokens().collect(),
            }
        }

        pub(super) fn kind(&self) -> InputKind {
            match self {
                Self::Text(_) => InputKind::Text,
                Self::Bytes(_) => InputKind::Bytes,
                Self::Tokens { .. } => InputKind::Tokens,
            }
        }

        pub(super) fn source(&self) -> &str {
            match self {
                Self::Text(text) => text,
                Self::Bytes(_) => "",
                Self::Tokens { output, .. } => output.source(),
            }
        }

        pub(super) fn end_cursor(&self) -> usize {
            match self {
                Self::Text(text) => text.len(),
                Self::Bytes(bytes) => bytes.len(),
                Self::Tokens { tokens, .. } => tokens.len(),
            }
        }

        pub(super) fn byte_offset(&self, cursor: usize) -> usize {
            match self {
                Self::Text(text) => cursor.min(text.len()),
                Self::Bytes(bytes) => cursor.min(bytes.len()),
                Self::Tokens { output, tokens } => tokens
                    .get(cursor)
                    .map(|token| token.lexeme_span().start)
                    .unwrap_or_else(|| output.source().len()),
            }
        }

        pub(super) fn position(&self, cursor: usize) -> lexer::SourcePosition {
            match self {
                Self::Text(text) => {
                    let safe = cursor.min(text.len());
                    let prefix = &text[..safe];
                    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
                    let column = prefix
                        .rsplit_once('\n')
                        .map(|(_, tail)| tail.chars().count() + 1)
                        .unwrap_or_else(|| prefix.chars().count() + 1);
                    lexer::SourcePosition {
                        byte: safe,
                        line,
                        column,
                    }
                }
                Self::Bytes(bytes) => lexer::SourcePosition {
                    byte: cursor.min(bytes.len()),
                    line: 1,
                    column: cursor.min(bytes.len()) + 1,
                },
                Self::Tokens { output, tokens } => tokens
                    .get(cursor)
                    .map(|token| token.source_span().start)
                    .or_else(|| tokens.last().map(|token| token.source_span().end))
                    .unwrap_or(lexer::SourcePosition {
                        byte: output.source().len(),
                        line: 1,
                        column: 1,
                    }),
            }
        }

        pub(super) fn next_cursor(&self, cursor: usize) -> Option<usize> {
            match self {
                Self::Text(text) => text
                    .get(cursor..)?
                    .chars()
                    .next()
                    .map(|ch| cursor + ch.len_utf8()),
                Self::Bytes(bytes) => (cursor < bytes.len()).then_some(cursor + 1),
                Self::Tokens { tokens, .. } => (cursor < tokens.len()).then_some(cursor + 1),
            }
        }

        pub(super) fn token(&self, cursor: usize) -> Option<&lexer::LexToken> {
            match self {
                Self::Tokens { tokens, .. } => tokens.get(cursor).copied(),
                Self::Text(_) | Self::Bytes(_) => None,
            }
        }

        pub(super) fn byte_len(&self) -> usize {
            match self {
                Self::Text(text) => text.len(),
                Self::Bytes(bytes) => bytes.len(),
                Self::Tokens { output, .. } => output.source().len(),
            }
        }
    }
}

fn compare(current: ExecutionInput<'_>, old: before::ExecutionInput<'_>) {
    assert_eq!(current.kind(), old.kind());
    assert_eq!(current.source(), old.source());
    assert_eq!(current.end_cursor(), old.end_cursor());
    assert_eq!(current.byte_len(), old.byte_len());
    for cursor in 0..=current.end_cursor() + 2 {
        assert_eq!(current.byte_offset(cursor), old.byte_offset(cursor));
        assert_eq!(current.next_cursor(cursor), old.next_cursor(cursor));
        assert_eq!(
            current.token(cursor).map(std::ptr::from_ref),
            old.token(cursor).map(std::ptr::from_ref)
        );
        let position = current.position(cursor);
        assert_eq!(position.byte, current.byte_offset(cursor));
        let source = current.source();
        match current.kind() {
            InputKind::Text if !source.contains('\r') && source.is_char_boundary(position.byte) => {
                assert_eq!(position, old.position(cursor));
            }
            InputKind::Tokens if cursor < current.end_cursor() => {
                assert_eq!(position, old.position(cursor));
            }
            InputKind::Bytes => assert_eq!(position, old.position(cursor)),
            _ => {}
        }
    }
}

#[test]
fn text_and_bytes_preserve_coordinates_end_and_invalid_utf8_boundaries() {
    for text in ["", "abc", "雪🦀\n a\r\nb", "\n\n", "\t\r", "é\u{301}"] {
        compare(
            ExecutionInput::Text(text),
            before::ExecutionInput::Text(text),
        );
        compare(
            ExecutionInput::Bytes(text.as_bytes()),
            before::ExecutionInput::Bytes(text.as_bytes()),
        );
    }
    compare(
        ExecutionInput::Bytes(&[0xff, 0, 0x80, b'\n']),
        before::ExecutionInput::Bytes(&[0xff, 0, 0x80, b'\n']),
    );
    assert_eq!(
        ExecutionInput::Text("雪\n🦀").position(8),
        lexer::SourcePosition {
            byte: 8,
            line: 2,
            column: 2
        }
    );
    let position = |byte| ExecutionInput::Text("é\r\ne\u{301}😀x\r").position(byte);
    assert_eq!(
        position(3),
        lexer::SourcePosition {
            byte: 3,
            line: 2,
            column: 1
        }
    );
    assert_eq!(
        position(4),
        lexer::SourcePosition {
            byte: 4,
            line: 2,
            column: 1
        }
    );
    assert_eq!(
        position(11),
        lexer::SourcePosition {
            byte: 11,
            line: 2,
            column: 4
        }
    );
    assert_eq!(
        position(13),
        lexer::SourcePosition {
            byte: 13,
            line: 3,
            column: 1
        }
    );
}

#[test]
fn tokens_preserve_semantic_selection_occurrence_identity_and_eof_position() {
    use lexer::{
        LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
        LEXER_FORMAT_VERSION,
    };
    let rule = |name: &str, kind, text: &str, channel| LexerRule {
        name: name.into(),
        token_kind: kind,
        pattern: LexerPattern::Literal { text: text.into() },
        priority: 1,
        channel,
        active_modes: vec!["default".into()],
        mode_action: ModeAction::Stay,
    };
    let compiled = lexer_engine::CompiledLexer::compile(LexerSpec {
        version: LEXER_FORMAT_VERSION,
        initial_mode: "default".into(),
        modes: vec!["default".into()],
        rules: vec![
            rule("main", 1, "雪", TokenChannel::Main),
            rule("space", 2, " ", TokenChannel::Trivia),
            rule("hidden", 3, ".", TokenChannel::Hidden),
            rule("named", 4, "x", TokenChannel::Named("extra".into())),
            rule("newline", 5, "\n", TokenChannel::Trivia),
        ],
        limits: LexerLimits::default(),
        metadata: Default::default(),
    })
    .unwrap();
    for source in ["", " ", "雪", " 雪.x雪\n ", "🦀"] {
        let output = compiled.tokenize("入力試験", source);
        compare(
            ExecutionInput::tokens(&output),
            before::ExecutionInput::tokens(&output),
        );
        assert_eq!(
            ExecutionInput::tokens(&output).source().as_ptr(),
            output.source().as_ptr()
        );
        let tokens = ExecutionInput::tokens(&output);
        assert_eq!(
            tokens.position(tokens.end_cursor()),
            lexer::SourcePosition::at(source, source.len())
        );
    }
}
