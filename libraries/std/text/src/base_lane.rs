pub use super::builder::{builder, TextBuilder};
pub use super::bytes::{Bytes, Utf8ValidationMode};
pub use super::case::{to_casefold, to_lower, to_upper};
pub use super::compare::{eq_bytes, eq_canonical, eq_codepoint};
pub use super::identifier::{prepare_identifier, prepare_identifier_with_locale};
pub use super::locale::{LocaleId, LocaleSupportStatus};
pub use super::normalize::{is_normalized, normalize, NormalizationForm};
pub use super::scalar::Scalar;
pub use super::search::{find, find_grapheme, replace, ByteIndex, GraphemeIndex, TextPattern};
pub use super::str_ref::Str;
pub use super::text_string::String;
pub use super::width::{width_map, width_map_with_stats, WidthMapStats, WidthMode};
pub use crate::io::{
    decode_stream, encode_stream, BomHandling, InvalidSequenceStrategy, TextDecodeOptions,
    TextEncodeOptions,
};
