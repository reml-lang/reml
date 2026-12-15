//! Read-only trivia profile projection, whitespace and comment scanning, and public constructors.
use super::lex_profile::lex_profile_arc_from_ptr;
use super::{
    bool_from_value, field_ptr, list_nodes_from_value, parser_as_unit, parser_from_ptr,
    parser_into_ptr, record_field_count, reml_adt_t, reml_get_type_tag, reml_parse_parser_t,
    reml_string_t, string_from_ptr, string_from_value, string_list_from_value, unit_value,
    ListDecodeError, REML_TAG_ADT,
};
use crate::config::{CommentPair, ConfigTriviaProfile};
use crate::parse::combinator::{self, ParseError, ParseState, Parser, Reply, Span};
use std::ffi::c_void;

/// Converts a comment pair record to a `CommentPair`.
fn comment_pair_from_record(record: *mut c_void) -> Option<CommentPair> {
    if record.is_null() {
        return None;
    }
    let end = string_from_value(field_ptr(record, 0))?;
    let nested = bool_from_value(field_ptr(record, 1)).unwrap_or(true);
    let start = string_from_value(field_ptr(record, 2))?;
    Some(CommentPair::new(start, end, nested))
}

/// Converts an array or list of comment pairs.
fn comment_pair_list_from_value(list: *mut c_void) -> Result<Vec<CommentPair>, ListDecodeError> {
    Ok(list_nodes_from_value(list)?
        .into_iter()
        .filter_map(comment_pair_from_record)
        .collect())
}

/// Converts a trivia configuration record to a `ConfigTriviaProfile`.
fn config_trivia_profile_from_record(
    record: *mut c_void,
) -> Result<Option<ConfigTriviaProfile>, ListDecodeError> {
    if record.is_null() {
        return Ok(None);
    }
    if record_field_count(record) < 5 {
        return Err(ListDecodeError::InvalidProfile);
    }
    let block = comment_pair_list_from_value(field_ptr(record, 0))?;
    let doc_comment_value = field_ptr(record, 1);
    let doc_comment = if !doc_comment_value.is_null()
        && unsafe { reml_get_type_tag(doc_comment_value) } == REML_TAG_ADT
    {
        let option = unsafe { &*(doc_comment_value as *const reml_adt_t) };
        if option.tag == 1 {
            string_from_value(option.payload)
        } else {
            None
        }
    } else {
        string_from_value(doc_comment_value)
    };
    let hash_inline = bool_from_value(field_ptr(record, 2)).unwrap_or(false);
    let line = string_list_from_value(field_ptr(record, 3))?;
    let shebang = bool_from_value(field_ptr(record, 4)).unwrap_or(false);
    Ok(Some(ConfigTriviaProfile {
        line,
        block,
        shebang,
        hash_inline,
        doc_comment,
    }))
}

fn config_trivia_profile_or_default(
    record: *mut c_void,
) -> Result<ConfigTriviaProfile, ListDecodeError> {
    let profile =
        config_trivia_profile_from_record(record)?.unwrap_or_else(ConfigTriviaProfile::strict_json);
    validate_config_trivia_profile(&profile)?;
    Ok(profile)
}

pub(super) fn validate_config_trivia_profile(
    profile: &ConfigTriviaProfile,
) -> Result<(), ListDecodeError> {
    if profile.line.iter().any(|prefix| prefix.is_empty())
        || profile
            .block
            .iter()
            .any(|pair| pair.start.is_empty() || pair.end.is_empty())
        || profile
            .doc_comment
            .as_ref()
            .is_some_and(|prefix| prefix.is_empty())
    {
        return Err(ListDecodeError::InvalidProfile);
    }
    let mut starts = profile.line.iter().map(String::as_str).collect::<Vec<_>>();
    starts.extend(profile.block.iter().map(|pair| pair.start.as_str()));
    if let Some(doc) = profile.doc_comment.as_deref() {
        starts.push(doc);
    }
    for (index, left) in starts.iter().enumerate() {
        if starts
            .iter()
            .skip(index + 1)
            .any(|right| left.starts_with(right) || right.starts_with(left))
        {
            return Err(ListDecodeError::InvalidProfile);
        }
    }
    Ok(())
}

/// Consumes a shebang line.
fn consume_shebang(input: &combinator::Input, enabled: bool) -> Option<combinator::Input> {
    if !enabled || input.byte_offset() != 0 {
        return None;
    }
    let remaining = input.remaining();
    if !remaining.starts_with("#!") {
        return None;
    }
    let bytes = remaining.as_bytes();
    let mut idx = 2;
    while idx < bytes.len() {
        let b = bytes[idx];
        if b == b'\n' {
            idx += 1;
            break;
        }
        if b == b'\r' {
            if idx + 1 < bytes.len() && bytes[idx + 1] == b'\n' {
                idx += 2;
            } else {
                idx += 1;
            }
            break;
        }
        idx += 1;
    }
    Some(input.advance(idx))
}

/// Consumes a line comment.
fn consume_line_comment(
    input: &combinator::Input,
    prefixes: &[String],
) -> Option<combinator::Input> {
    let remaining = input.remaining();
    for prefix in prefixes {
        if prefix.is_empty() {
            continue;
        }
        if !remaining.starts_with(prefix) {
            continue;
        }
        let mut idx = prefix.len();
        let bytes = remaining.as_bytes();
        while idx < bytes.len() {
            let b = bytes[idx];
            if b == b'\n' {
                idx += 1;
                break;
            }
            if b == b'\r' {
                if idx + 1 < bytes.len() && bytes[idx + 1] == b'\n' {
                    idx += 2;
                } else {
                    idx += 1;
                }
                break;
            }
            idx += 1;
        }
        return Some(input.advance(idx));
    }
    None
}

/// Consumes a block comment.
fn consume_block_comment(input: &combinator::Input, pair: &CommentPair) -> CommentConsumeResult {
    if pair.start.is_empty() || pair.end.is_empty() {
        return Ok(None);
    }
    let remaining = input.remaining();
    if !remaining.starts_with(&pair.start) {
        return Ok(None);
    }
    let mut idx = pair.start.len();
    let mut depth = 1usize;
    while idx < remaining.len() {
        let rest = &remaining[idx..];
        if pair.nested && rest.starts_with(&pair.start) {
            depth += 1;
            idx += pair.start.len();
            continue;
        }
        if rest.starts_with(&pair.end) {
            depth = depth.saturating_sub(1);
            idx += pair.end.len();
            if depth == 0 {
                break;
            }
            continue;
        }
        let ch = rest.chars().next().unwrap();
        idx += ch.len_utf8();
    }
    if depth != 0 {
        return Err(Box::new(ParseError::new(
            "config_trivia: ブロックコメントが終端しません",
            input.position(),
        )));
    }
    Ok(Some(input.advance(idx)))
}

/// Builds a skip parser from the trivia configuration.
fn build_config_trivia_parser(profile: ConfigTriviaProfile) -> Parser<()> {
    let mut line_prefixes = profile.line.clone();
    if profile.hash_inline && !line_prefixes.iter().any(|prefix| prefix == "#") {
        line_prefixes.push("#".to_string());
    }
    if let Some(prefix) = profile.doc_comment.clone() {
        if !line_prefixes.iter().any(|value| value == &prefix) {
            line_prefixes.push(prefix);
        }
    }
    let block_pairs = profile.block.clone();
    let shebang = profile.shebang;
    Parser::new(move |state| {
        TriviaSettings {
            shebang,
            line_prefixes: &line_prefixes,
            block_pairs: &block_pairs,
        }
        .parse(state)
    })
}

/// Returns a skip parser based on the trivia configuration.
#[no_mangle]
pub extern "C" fn reml_std_parse_config_trivia_v1(
    _profile: *mut c_void,
) -> *mut reml_parse_parser_t {
    if let Some(profile) = unsafe { lex_profile_arc_from_ptr(_profile) } {
        return parser_into_ptr(profile.whitespace().map(|_| unit_value()));
    }
    let profile = match config_trivia_profile_or_default(_profile) {
        Ok(profile) => profile,
        Err(_) => return std::ptr::null_mut(),
    };
    parser_into_ptr(build_config_trivia_parser(profile).map(|_| unit_value()))
}

/// Returns a lexeme parser configured for the given trivia.
#[no_mangle]
pub extern "C" fn reml_std_parse_config_lexeme_v1(
    _profile: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    if let Some(profile) = unsafe { lex_profile_arc_from_ptr(_profile) } {
        return parser_into_ptr(combinator::lexeme(
            Some(parser_as_unit(profile.whitespace())),
            parser,
        ));
    }
    let profile = match config_trivia_profile_or_default(_profile) {
        Ok(profile) => profile,
        Err(_) => return std::ptr::null_mut(),
    };
    let space = build_config_trivia_parser(profile);
    parser_into_ptr(combinator::lexeme(Some(space), parser))
}

/// Returns a symbol parser configured for the given trivia.
#[no_mangle]
pub extern "C" fn reml_std_parse_config_symbol_v1(
    _profile: *mut c_void,
    _text: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    let text = string_from_ptr(_text);
    let space = if let Some(profile) = unsafe { lex_profile_arc_from_ptr(_profile) } {
        parser_as_unit(profile.whitespace())
    } else {
        let profile = match config_trivia_profile_or_default(_profile) {
            Ok(profile) => profile,
            Err(_) => return std::ptr::null_mut(),
        };
        build_config_trivia_parser(profile)
    };
    let symbol = Parser::new(move |state| parse_config_symbol(state, &text));
    parser_into_ptr(combinator::lexeme(Some(space), symbol).map(|_| unit_value()))
}

type CommentConsumeResult = Result<Option<combinator::Input>, Box<ParseError>>;

// Keep the original bool and two vectors captured. Each view only borrows them.
struct TriviaSettings<'a> {
    shebang: bool,
    line_prefixes: &'a [String],
    block_pairs: &'a [CommentPair],
}
impl TriviaSettings<'_> {
    fn parse(&self, state: &mut ParseState) -> Reply<()> {
        let start_input = state.input().clone();
        let mut consumed_any = false;
        loop {
            let current = state.input().clone();
            let mut consumed = false;
            if let Some(rest) = consume_shebang(&current, self.shebang) {
                state.set_input(rest);
                consumed = true;
            } else if let Some(reply) =
                self.consume_after_shebang(state, &mut consumed, consumed_any)
            {
                return reply;
            }
            if consumed {
                consumed_any = true;
                continue;
            }
            break;
        }
        let rest = state.input().clone();
        Reply::Ok {
            value: (),
            span: if consumed_any {
                start_input.span_to(&rest)
            } else {
                Span::new(start_input.position(), start_input.position())
            },
            consumed: consumed_any,
            committed: false,
            rest,
        }
    }
    fn consume_after_shebang(
        &self,
        state: &mut ParseState,
        consumed: &mut bool,
        consumed_any: bool,
    ) -> Option<Reply<()>> {
        // Preserve the space parser construction count, parser ID, and lifetimes of locals during comment scanning.
        let space = combinator::space();
        if let Some(reply) = consume_config_space(state, &space, consumed, consumed_any) {
            return Some(reply);
        }
        if !*consumed {
            let current = state.input().clone();
            if let Some(rest) = consume_line_comment(&current, self.line_prefixes) {
                state.set_input(rest);
                *consumed = true;
            }
        }
        if !*consumed {
            return self.consume_block_pairs(state, consumed);
        }
        None
    }
    fn consume_block_pairs(
        &self,
        state: &mut ParseState,
        consumed: &mut bool,
    ) -> Option<Reply<()>> {
        let current = state.input().clone();
        for pair in self.block_pairs {
            match consume_block_comment(&current, pair) {
                Ok(Some(rest)) => {
                    state.set_input(rest);
                    *consumed = true;
                    break;
                }
                Ok(None) => {}
                Err(error) => {
                    return Some(Reply::Err {
                        error: *error,
                        consumed: true,
                        committed: false,
                    });
                }
            }
        }
        None
    }
}
fn consume_config_space(
    state: &mut ParseState,
    space: &Parser<()>,
    consumed: &mut bool,
    consumed_any: bool,
) -> Option<Reply<()>> {
    match space.parse(state) {
        Reply::Ok {
            rest,
            consumed: true,
            ..
        } => {
            state.set_input(rest);
            *consumed = true;
        }
        Reply::Ok { .. } => {}
        Reply::Err {
            error,
            consumed,
            committed,
        } if consumed || committed => {
            return Some(Reply::Err {
                error,
                consumed: consumed_any || consumed,
                committed,
            });
        }
        Reply::Err { .. } => {}
    }
    None
}

fn parse_config_symbol(state: &mut ParseState, text: &str) -> Reply<super::ParseValue> {
    let start_input = state.input().clone();
    let remaining = start_input.remaining();
    if remaining.starts_with(text) {
        let rest = start_input.advance(text.len());
        let span = start_input.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    } else {
        Reply::Err {
            error: ParseError::new(
                format!("config_symbol: 期待した文字列: {}", text),
                start_input.position(),
            ),
            consumed: false,
            committed: false,
        }
    }
}

#[cfg(test)]
#[path = "config_trivia_tests.rs"]
mod tests;
