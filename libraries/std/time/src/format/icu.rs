//! Parses the supported numeric custom date/time pattern into typed format items.

use super::{TimeError, TimeResult};
use std::iter::Peekable;
use std::str::CharIndices;
use time::format_description::{parse_owned, OwnedFormatItem};

pub(crate) fn resolve_custom_pattern(pattern: &str) -> TimeResult<Vec<OwnedFormatItem>> {
    let mut items = Vec::new();
    let mut literal = String::new();
    let mut chars = pattern.char_indices().peekable();
    while let Some((position, ch)) = chars.next() {
        match ch {
            '\'' => consume_literal(&mut chars, &mut literal, position)?,
            'a'..='z' | 'A'..='Z' => {
                if !literal.is_empty() {
                    items.push(OwnedFormatItem::Literal(
                        std::mem::take(&mut literal).into_bytes().into_boxed_slice(),
                    ));
                }
                let mut width = 1;
                while chars.next_if(|&(_, next)| next == ch).is_some() {
                    width += 1;
                }
                items.push(component(ch, width, position)?);
            }
            '[' | ']' => {
                return Err(pattern_error(
                    position,
                    "quote brackets to include them as text",
                ))
            }
            _ => literal.push(ch),
        }
    }
    if !literal.is_empty() {
        items.push(OwnedFormatItem::Literal(
            literal.into_bytes().into_boxed_slice(),
        ));
    }
    Ok(items)
}

fn consume_literal(
    chars: &mut Peekable<CharIndices<'_>>,
    literal: &mut String,
    position: usize,
) -> TimeResult<()> {
    if chars.next_if(|&(_, next)| next == '\'').is_some() {
        literal.push('\'');
        return Ok(());
    }
    while let Some((_, ch)) = chars.next() {
        if ch == '\'' && chars.next_if(|&(_, next)| next == '\'').is_none() {
            return Ok(());
        }
        literal.push(ch);
    }
    Err(pattern_error(position, "unclosed single quote"))
}

fn component(ch: char, width: usize, position: usize) -> TimeResult<OwnedFormatItem> {
    let fixed = match (ch, width) {
        ('y', 1) => "[year padding:none]",
        ('y', 4) => "[year padding:zero]",
        ('M', 1) => "[month repr:numerical padding:none]",
        ('M', 2) => "[month repr:numerical padding:zero]",
        ('d', 1) => "[day padding:none]",
        ('d', 2) => "[day padding:zero]",
        ('H', 1) => "[hour repr:24 padding:none]",
        ('H', 2) => "[hour repr:24 padding:zero]",
        ('m', 1) => "[minute padding:none]",
        ('m', 2) => "[minute padding:zero]",
        ('s', 1) => "[second padding:none]",
        ('s', 2) => "[second padding:zero]",
        ('S', 1..=9) => return Ok(description(&format!("[subsecond digits:{width}]"))),
        ('X', 3) => {
            return Ok(OwnedFormatItem::First(Box::new([
                OwnedFormatItem::Literal(b"Z".as_slice().into()),
                description("[offset_hour sign:mandatory]:[offset_minute]"),
            ])));
        }
        _ => {
            return Err(pattern_error(
                position,
                &format!("unsupported component `{ch}` with width {width}"),
            ));
        }
    };
    Ok(description(fixed))
}

fn description(format: &str) -> OwnedFormatItem {
    parse_owned::<2>(format).expect("fixed numeric time component")
}

fn pattern_error(position: usize, message: &str) -> TimeError {
    TimeError::invalid_format(format!("{message} at pattern byte {position}"))
}
