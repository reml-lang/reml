//! Re-exports the Unicode bridge for the `std.text` facade.
//!
//! The internal error module defines Unicode error and result types.
//! This module supplies their bridge import path.

pub use super::error::{
    UnicodeEffectInfo, UnicodeError, UnicodeErrorKind, UnicodeErrorRecord, UnicodeResult,
};
