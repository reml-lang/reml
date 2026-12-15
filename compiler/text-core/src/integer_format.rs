//! 整数書式の構文と描画をフロントエンド、MIR、ネイティブで共有する。

use std::fmt::{Binary, Display, LowerHex, Octal, UpperHex};

#[derive(Clone, Copy)]
pub struct IntegerFormat {
    radix: Option<char>,
    width: usize,
}

impl IntegerFormat {
    pub fn parse(spec: &str) -> Option<Self> {
        let radix = spec
            .chars()
            .last()
            .filter(|ch| matches!(ch, 'b' | 'o' | 'x' | 'X'));
        let padding = if radix.is_some() {
            &spec[..spec.len() - 1]
        } else {
            spec
        };
        let width = if padding.is_empty() && radix.is_some() {
            0
        } else {
            let digits = padding.strip_prefix('0')?;
            if !digits.bytes().all(|ch| ch.is_ascii_digit()) {
                return None;
            }
            digits.parse().ok()?
        };
        Some(Self { radix, width })
    }

    pub fn render(self, value: impl Display + Binary + Octal + LowerHex + UpperHex) -> String {
        let width = self.width;
        match self.radix {
            Some('b') => format!("{value:0width$b}"),
            Some('o') => format!("{value:0width$o}"),
            Some('x') => format!("{value:0width$x}"),
            Some('X') => format!("{value:0width$X}"),
            _ => format!("{value:0width$}"),
        }
    }
}
