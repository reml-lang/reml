//! Text value contracts shared by the frontend and runtime, with no I/O or native linking.

use idna::uts46::{AsciiDenyList, DnsLength, Hyphens, Uts46};
use std::net::Ipv6Addr;
use std::ops::Range;

pub mod error;
pub mod grapheme;
pub mod identifier;
pub mod locale;
pub mod span_highlight;
pub use error::{UnicodeError, UnicodeResult};

pub mod float_text;
pub mod generate;
pub mod integer_format;
pub mod join;
pub mod position;
pub mod unicode_case;
mod unicode_search;
pub mod utf8;

pub use unicode_search::find_canonical;

const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;

/// LF・CR・CRLFを区切りとして、元のUTF-8上の改行範囲を順に返す。
pub fn line_breaks(source: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut matches = source.match_indices(['\r', '\n']).peekable();
    std::iter::from_fn(move || {
        let (start, newline) = matches.next()?;
        let mut end = start + 1;
        if newline == "\r" && matches.peek() == Some(&(end, "\n")) {
            matches.next();
            end += 1;
        }
        Some(start..end)
    })
}

/// 改行を除いた各行のUTF-8バイト範囲を返す。
pub fn line_content_ranges(source: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    line_breaks(source)
        .chain(std::iter::once(source.len()..source.len()))
        .scan(0, |start, newline| {
            let content = *start..newline.start;
            *start = newline.end;
            Some(content)
        })
}

/// 単位ごとの先頭バイト位置から、半開範囲に対応する文字列を借りる。
pub fn slice_at_boundaries(
    text: &str,
    range: Range<usize>,
    boundaries: impl Iterator<Item = usize>,
) -> Option<&str> {
    let count = range.end.checked_sub(range.start)?;
    let mut boundaries = boundaries.chain(std::iter::once(text.len()));
    let start = boundaries.nth(range.start)?;
    let end = match count {
        0 => start,
        count => boundaries.nth(count - 1)?,
    };
    text.get(start..end)
}

/// Normalizes a URL host into its ASCII authority spelling without resolving it on the network.
pub fn normalize_url_host(host: &str) -> Option<String> {
    if let Some(address) = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
    {
        let address = address.parse::<Ipv6Addr>().ok()?;
        return Some(format!("[{address}]"));
    }
    Uts46::new()
        .to_ascii(
            host.as_bytes(),
            AsciiDenyList::STD3,
            Hyphens::CheckFirstLast,
            DnsLength::VerifyAllowRootDot,
        )
        .ok()
        .filter(|normalized| !normalized.is_empty())
        .map(|normalized| normalized.into_owned())
}

/// A host supplied as a separate URL builder field may also be an unbracketed IPv6 address.
pub fn normalize_url_build_host(host: &str) -> Option<String> {
    match host.parse::<Ipv6Addr>() {
        Ok(address) => Some(format!("[{address}]")),
        Err(_) => normalize_url_host(host),
    }
}

pub fn url_default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" | "ws" => Some(80),
        "https" | "wss" => Some(443),
        _ => None,
    }
}

/// Whether a character has the Unicode `Bidi_Control` property.
pub const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200E}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Unicode error categories with tags fixed to the public constructor declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnicodeErrorKind {
    InvalidUtf8,
    UnsupportedScalar,
    UnsupportedLocale,
    InvalidIdentifier,
    InvalidRange,
    DecodeFailure,
    EncodeFailure,
}

impl UnicodeErrorKind {
    pub const fn tag(self) -> u8 {
        match self {
            Self::InvalidUtf8 => 0,
            Self::UnsupportedScalar => 1,
            Self::UnsupportedLocale => 2,
            Self::InvalidIdentifier => 3,
            Self::InvalidRange => 4,
            Self::DecodeFailure => 5,
            Self::EncodeFailure => 6,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_url_host;
    use super::UnicodeErrorKind::*;

    #[test]
    fn url_hosts_share_idna_and_address_validation() {
        for (host, expected) in [
            ("Example.TEST", "example.test"),
            ("例え。test", "xn--r8jz45g.test"),
            ("XN--R8JZ45G.TEST.", "xn--r8jz45g.test."),
            ("127.0.0.1", "127.0.0.1"),
            ("[2001:DB8::1]", "[2001:db8::1]"),
        ] {
            assert_eq!(normalize_url_host(host).as_deref(), Some(expected));
        }
        for host in [
            "",
            "bad host.test",
            "a\u{200d}b.test",
            "[not:ip]",
            "bad#host.test",
        ] {
            assert_eq!(normalize_url_host(host), None, "{host}");
        }
    }

    #[test]
    fn unicode_error_kind_tags_are_stable() {
        assert_eq!(
            [
                InvalidUtf8,
                UnsupportedScalar,
                UnsupportedLocale,
                InvalidIdentifier,
                InvalidRange,
                DecodeFailure,
                EncodeFailure
            ]
            .map(|kind| kind.tag()),
            [0, 1, 2, 3, 4, 5, 6]
        );
    }
}
