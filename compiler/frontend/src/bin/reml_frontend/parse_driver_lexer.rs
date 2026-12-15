//! Parse-driver lexing with separate borrows for scanner-local state and input commitment.
use reml_runtime::parse as runtime_parse;

/// Selects the lexpack value parser.
pub(super) fn lexpack_value_parser(
    identifier: runtime_parse::Parser<String>,
    number: runtime_parse::Parser<String>,
    string_lit: runtime_parse::Parser<String>,
) -> runtime_parse::Parser<String> {
    runtime_parse::Parser::new(move |state| {
        let start_input = state.input().clone();
        let Some(ch) = start_input.remaining().chars().next() else {
            return missing_value(&start_input);
        };
        if ch.is_ascii_alphabetic() || ch == '_' {
            identifier.parse(state)
        } else if ch.is_ascii_digit() {
            number.parse(state)
        } else if ch == '"' {
            string_lit.parse(state)
        } else {
            state.set_input(start_input.clone());
            missing_value(&start_input)
        }
    })
}

/// Skips whitespace and comments for lexpack.
pub(super) fn lexpack_space_parser() -> runtime_parse::Parser<()> {
    runtime_parse::Parser::new(|state| {
        let start = state.input().clone();
        let mut input = start.clone();
        scan_lexpack_space(&mut input);

        let consumed = input.position().byte != start.position().byte;
        let span = start.span_to(&input);
        state.set_input(input.clone());
        runtime_parse::Reply::Ok {
            value: (),
            span,
            consumed,
            committed: false,
            rest: input,
        }
    })
}

/// Builds a lexpack identifier parser.
pub(super) fn lexpack_identifier(
    space: runtime_parse::Parser<()>,
) -> runtime_parse::Parser<String> {
    let core = runtime_parse::Parser::new(move |state| {
        let input = state.input().clone();
        let mut rest = input.clone();
        let mut iter = input.remaining().char_indices();
        let Some((_, first)) = iter.next() else {
            return runtime_parse::Reply::Err {
                error: runtime_parse::ParseError::new("identifier", input.position()),
                consumed: false,
                committed: false,
            };
        };
        if !(first.is_ascii_alphabetic() || first == '_') {
            return runtime_parse::Reply::Err {
                error: runtime_parse::ParseError::new("identifier", input.position()),
                consumed: false,
                committed: false,
            };
        }
        rest = rest.advance(first.len_utf8());
        scan_identifier_tail(&mut rest);
        finish_lexpack_token(state, &input, rest)
    });
    runtime_parse::lexeme(space, core)
}

/// Builds a lexpack number parser.
pub(super) fn lexpack_number(space: runtime_parse::Parser<()>) -> runtime_parse::Parser<String> {
    let core = runtime_parse::Parser::new(move |state| {
        let input = state.input().clone();
        let mut rest = input.clone();
        let mut saw_digit = false;
        scan_number(&input, &mut rest, &mut saw_digit);
        if !saw_digit {
            return runtime_parse::Reply::Err {
                error: runtime_parse::ParseError::new("number", input.position()),
                consumed: false,
                committed: false,
            };
        }
        finish_lexpack_token(state, &input, rest)
    });
    runtime_parse::lexeme(space, core)
}

/// Builds a lexpack string literal parser.
pub(super) fn lexpack_string(space: runtime_parse::Parser<()>) -> runtime_parse::Parser<String> {
    let core = runtime_parse::Parser::new(move |state| {
        let input = state.input().clone();
        if !input.remaining().starts_with('"') {
            return runtime_parse::Reply::Err {
                error: runtime_parse::ParseError::new("string", input.position()),
                consumed: false,
                committed: false,
            };
        }
        let mut rest = input.advance(1);
        while let Some(ch) = rest.remaining().chars().next() {
            if ch == '"' {
                let closing = rest.advance(1);
                return finish_string(state, &input, closing);
            }
            rest = rest.advance(ch.len_utf8());
        }
        runtime_parse::Reply::Err {
            error: runtime_parse::ParseError::new("string", input.position()),
            consumed: true,
            committed: false,
        }
    });
    runtime_parse::lexeme(space, core)
}

/// Returns a simple integer literal parser.
pub(super) fn integer_literal_parser() -> runtime_parse::Parser<(i32, runtime_parse::Span)> {
    runtime_parse::Parser::new(|state| {
        let start_input = skip_ascii_whitespace(state.input().clone());
        let mut rest = start_input.clone();
        let mut value: i32 = 0;
        let mut digits = 0;
        scan_integer(&start_input, &mut rest, &mut value, &mut digits);
        if digits == 0 {
            return runtime_parse::Reply::Err {
                error: runtime_parse::ParseError::new("value", start_input.position())
                    .with_expected_tokens([
                        String::from("integer-literal"),
                        String::from("identifier"),
                    ]),
                consumed: false,
                committed: false,
            };
        }
        let span = start_input.span_to(&rest);
        let span_for_value = span.clone();
        runtime_parse::Reply::Ok {
            value: (value, span_for_value),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    })
}

/// Reads a specific symbol after skipping ASCII whitespace.
pub(super) fn symbol_with_ws(text: &str) -> runtime_parse::Parser<String> {
    let expected = text.to_string();
    runtime_parse::Parser::new(move |state| {
        let input = skip_ascii_whitespace(state.input().clone());
        if expected.is_empty() {
            let pos = input.position();
            let span = runtime_parse::Span::new(pos, pos);
            return runtime_parse::Reply::Ok {
                value: String::new(),
                span,
                consumed: false,
                committed: false,
                rest: input,
            };
        }
        if input.remaining().starts_with(&expected) {
            let rest = input.advance(expected.len());
            let span = input.span_to(&rest);
            runtime_parse::Reply::Ok {
                value: expected.clone(),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            runtime_parse::Reply::Err {
                error: runtime_parse::ParseError::new(expected.clone(), input.position())
                    .with_expected_tokens([expected.clone()]),
                consumed: false,
                committed: false,
            }
        }
    })
}

/// Returns the input remaining after skipping ASCII whitespace.
pub(super) fn skip_ascii_whitespace(mut input: runtime_parse::Input) -> runtime_parse::Input {
    let mut bytes = 0usize;
    for (idx, ch) in input.remaining().char_indices() {
        if ch.is_ascii_whitespace() {
            bytes = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if bytes > 0 {
        input = input.advance(bytes);
    }
    input
}

fn scan_lexpack_space(input: &mut runtime_parse::Input) {
    loop {
        let remaining = input.remaining();
        if remaining.is_empty() {
            break;
        }
        if remaining.starts_with("//") {
            let mut rest = remaining;
            if let Some(pos) = rest.find('\n') {
                rest = &rest[pos + 1..];
                *input = input.advance(remaining.len() - rest.len());
                continue;
            }
            *input = input.advance(remaining.len());
            break;
        }
        if remaining.starts_with("/*") {
            if let Some(pos) = remaining.find("*/") {
                *input = input.advance(pos + 2);
                continue;
            }
            *input = input.advance(remaining.len());
            break;
        }

        let mut bytes = 0usize;
        for (idx, ch) in remaining.char_indices() {
            if ch.is_ascii_whitespace() {
                bytes = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if bytes == 0 {
            break;
        }
        *input = input.advance(bytes);
    }
}

fn scan_identifier_tail(rest: &mut runtime_parse::Input) {
    loop {
        let Some(next) = rest.remaining().chars().next() else {
            break;
        };
        if next.is_ascii_alphanumeric() || next == '_' {
            *rest = rest.advance(next.len_utf8());
        } else {
            break;
        }
    }
}

fn scan_number(
    input: &runtime_parse::Input,
    rest: &mut runtime_parse::Input,
    saw_digit: &mut bool,
) {
    for (_, ch) in input.remaining().char_indices() {
        if ch.is_ascii_digit() {
            *saw_digit = true;
            *rest = rest.advance(ch.len_utf8());
        } else {
            break;
        }
    }
    if rest.remaining().starts_with('.') {
        *rest = rest.advance(1);
        loop {
            let Some(next) = rest.remaining().chars().next() else {
                break;
            };
            if next.is_ascii_digit() {
                *saw_digit = true;
                *rest = rest.advance(next.len_utf8());
            } else {
                break;
            }
        }
    }
}

fn scan_integer(
    start_input: &runtime_parse::Input,
    rest: &mut runtime_parse::Input,
    value: &mut i32,
    digits: &mut usize,
) {
    for ch in start_input.remaining().chars() {
        if ch.is_ascii_digit() {
            *digits += 1;
            *value = value
                .saturating_mul(10)
                .saturating_add(ch.to_digit(10).unwrap() as i32);
            *rest = rest.advance(ch.len_utf8());
        } else {
            break;
        }
    }
}

fn finish_string(
    state: &mut runtime_parse::ParseState,
    input: &runtime_parse::Input,
    closing: runtime_parse::Input,
) -> runtime_parse::Reply<String> {
    let span = input.span_to(&closing);
    let value = input.remaining()[..(closing.byte_offset() - input.byte_offset())].to_string();
    state.set_input(closing.clone());
    runtime_parse::Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest: closing,
    }
}

fn finish_lexpack_token(
    state: &mut runtime_parse::ParseState,
    input: &runtime_parse::Input,
    rest: runtime_parse::Input,
) -> runtime_parse::Reply<String> {
    let span = input.span_to(&rest);
    let value = input.remaining()[..(rest.byte_offset() - input.byte_offset())].to_string();
    state.set_input(rest.clone());
    runtime_parse::Reply::Ok {
        value,
        span,
        consumed: true,
        committed: false,
        rest,
    }
}

fn missing_value(start_input: &runtime_parse::Input) -> runtime_parse::Reply<String> {
    runtime_parse::Reply::Err {
        error: runtime_parse::ParseError::new("value", start_input.position())
            .with_expected_tokens([
                String::from("identifier"),
                String::from("number"),
                String::from("string"),
            ]),
        consumed: false,
        committed: false,
    }
}

#[cfg(test)]
#[path = "parse_driver_lexer_tests.rs"]
mod tests;
