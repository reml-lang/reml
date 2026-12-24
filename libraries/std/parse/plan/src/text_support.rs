//! 入力状態を持たない文字列の解析、正規化、回復ラベル。

use std::sync::{Arc, OnceLock};
use unicode_normalization::UnicodeNormalization;

pub struct UnsignedTextError {
    pub offset: usize,
    pub byte: u8,
    pub detail: String,
}

/// 指定された基数で文字列全体を符号なし64ビット整数に変換する。
pub fn parse_unsigned_text(text: &str, radix: i128) -> Result<u64, UnsignedTextError> {
    let Some(base) = u32::try_from(radix)
        .ok()
        .filter(|base| (2..=36).contains(base))
    else {
        return Err(UnsignedTextError {
            offset: 0,
            byte: 0,
            detail: format!("invalid radix: {radix}"),
        });
    };
    u64::from_str_radix(text, base).map_err(|error| {
        let bytes = text.as_bytes();
        let start = usize::from(bytes.first() == Some(&b'+'));
        let mut value = 0_u64;
        // 標準パーサーの理由を保持し、診断に使うバイト位置を求める。
        let offset = bytes
            .iter()
            .enumerate()
            .skip(start)
            .find_map(|(offset, &byte)| {
                let next = (byte as char).to_digit(base).and_then(|digit| {
                    value
                        .checked_mul(u64::from(base))?
                        .checked_add(u64::from(digit))
                });
                match next {
                    Some(next) => {
                        value = next;
                        None
                    }
                    None => Some(offset),
                }
            })
            .unwrap_or(bytes.len());
        UnsignedTextError {
            offset,
            byte: bytes.get(offset).copied().unwrap_or(0),
            detail: if bytes.first() == Some(&b'-') {
                "negative sign is not allowed".into()
            } else {
                error.to_string()
            },
        }
    })
}

pub(super) fn literal_recovery_label() -> Arc<str> {
    static LABEL: OnceLock<Arc<str>> = OnceLock::new();
    Arc::clone(LABEL.get_or_init(|| Arc::from("literal")))
}

pub(super) fn case_fold(input: &str) -> String {
    let normalized = input.nfkc().collect::<String>();
    let mut folded = String::with_capacity(normalized.len());
    for ch in normalized.chars() {
        match ch {
            'ß' | 'ẞ' => folded.push_str("ss"),
            _ => folded.extend(ch.to_lowercase()),
        }
    }
    folded
}

/// The byte length of the name at the start of `source`, if there is one.
pub fn identifier_length(source: &str) -> Option<usize> {
    let mut chars = source.char_indices();
    let (_, first) = chars.next()?;
    if first != '_' && !first.is_alphabetic() {
        return None;
    }
    Some(
        chars
            .take_while(|(_, ch)| *ch == '_' || ch.is_alphanumeric())
            .map(|(offset, ch)| offset + ch.len_utf8())
            .last()
            .unwrap_or(first.len_utf8()),
    )
}
