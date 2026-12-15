//! UTF-8 text stream I/O.
//!
//! Connects `Reader` and `Writer` to Reml's [`String`](crate::text::String) and [`Str`](crate::text::Str).
//! Uses `TextDecodeOptions` and `TextEncodeOptions` to configure BOM handling
//! and select a policy for malformed UTF-8.
//! The entry points are [`decode_stream`](crate::io::decode_stream) and [`encode_stream`](crate::io::encode_stream).

use std::cmp;

use crate::text::{
    merge_text_effects, record_text_mem_copy, record_text_unicode_event, Str, String as TextString,
    UnicodeError, UnicodeErrorKind, UnicodeResult,
};

use super::{effects as io_effects, IoError, IoErrorKind, IoResult, Reader, Writer};

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";
const DEFAULT_BUFFER_SIZE: usize = 16 * 1024;
const MIN_BUFFER_SIZE: usize = 256;
const MAX_BUFFER_SIZE: usize = 1024 * 1024;
const DECODE_PHASE: &str = "io.decode";
const ENCODE_PHASE: &str = "io.encode";
const REPLACEMENT: &str = "\u{FFFD}";

/// UTF-8 BOM policy.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{BomHandling, TextDecodeOptions};
/// let options = TextDecodeOptions::default().with_bom_handling(BomHandling::Auto);
/// let _ = options;
/// ```
///
/// # Notes
///
/// - The caller owns the value.
/// - A borrowed result is bound by the lifetime of `&self`.
/// - The `Copy` value can safely be shared between threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BomHandling {
    /// Consumes a leading BOM if present, then decodes the remaining bytes.
    Auto,
    /// Requires a BOM and returns an error if it is absent.
    Require,
    /// Treats a leading BOM as ordinary input bytes.
    Ignore,
}

/// Policy for malformed UTF-8 sequences.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{InvalidSequenceStrategy, TextDecodeOptions};
/// let options = TextDecodeOptions::default()
///     .with_invalid_sequence(InvalidSequenceStrategy::Replace);
/// let _ = options;
/// ```
///
/// # Notes
///
/// - The caller owns the value.
/// - A borrowed result is bound by the lifetime of `&self`.
/// - The `Copy` value can safely be shared between threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidSequenceStrategy {
    /// Returns an error at the first malformed sequence.
    Error,
    /// Replaces malformed sequences with U+FFFD.
    Replace,
}

/// Stream decoding options.
///
/// Configures the buffer size, BOM policy, and handling of malformed UTF-8
/// when reading from a `Reader`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{BomHandling, InvalidSequenceStrategy, TextDecodeOptions};
/// let options = TextDecodeOptions::default()
///     .with_buffer_size(4096)
///     .with_bom_handling(BomHandling::Auto)
///     .with_invalid_sequence(InvalidSequenceStrategy::Error);
/// let _ = options;
/// ```
///
/// # Notes
///
/// - The caller owns the options.
/// - A borrowed result is bound by the lifetime of `&self`.
/// - These options can safely be shared through references.
#[derive(Debug, Clone)]
pub struct TextDecodeOptions {
    /// Read buffer size in bytes.
    pub buffer_size: usize,
    /// BOM handling policy.
    pub bom_handling: BomHandling,
    /// Policy for malformed UTF-8.
    pub invalid_sequence: InvalidSequenceStrategy,
    /// UTF-8 output budget after BOM handling and replacement.
    pub max_output_bytes: Option<usize>,
}

impl Default for TextDecodeOptions {
    fn default() -> Self {
        Self {
            buffer_size: DEFAULT_BUFFER_SIZE,
            bom_handling: BomHandling::Auto,
            invalid_sequence: InvalidSequenceStrategy::Error,
            max_output_bytes: None,
        }
    }
}

impl TextDecodeOptions {
    /// Sets the buffer size.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::TextDecodeOptions;
    /// let options = TextDecodeOptions::default().with_buffer_size(1024);
    /// let _ = options;
    /// ```
    ///
    /// # Notes
    ///
    /// - Sizes below 256 are raised to 256. The codec rejects sizes above 1,048,576.
    /// - Ownership of the result transfers to the caller.
    /// - Access through shared references is thread-safe because `Self` has no shared state.
    pub fn with_buffer_size(mut self, size: usize) -> Self {
        self.buffer_size = size;
        self
    }

    /// Sets the BOM policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{BomHandling, TextDecodeOptions};
    /// let options = TextDecodeOptions::default().with_bom_handling(BomHandling::Require);
    /// let _ = options;
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - A borrowed result is bound by the lifetime of `&self`.
    /// - Access through shared references is thread-safe because `Self` has no shared state.
    pub fn with_bom_handling(mut self, handling: BomHandling) -> Self {
        self.bom_handling = handling;
        self
    }

    /// Sets the malformed sequence policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{InvalidSequenceStrategy, TextDecodeOptions};
    /// let options = TextDecodeOptions::default()
    ///     .with_invalid_sequence(InvalidSequenceStrategy::Replace);
    /// let _ = options;
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - A borrowed result is bound by the lifetime of `&self`.
    /// - Access through shared references is thread-safe because `Self` has no shared state.
    pub fn with_invalid_sequence(mut self, strategy: InvalidSequenceStrategy) -> Self {
        self.invalid_sequence = strategy;
        self
    }

    /// Sets an independent limit on the UTF-8 byte length of the result.
    pub fn with_max_output_bytes(mut self, limit: usize) -> Self {
        self.max_output_bytes = Some(limit);
        self
    }

    /// Returns the effective buffer size.
    fn effective_buffer_size(&self) -> IoResult<usize> {
        validated_buffer_size(self.buffer_size)
    }
}

/// Stream encoding options.
///
/// Configures buffer size and BOM emission for writing a Reml [`String`](crate::text::String) as UTF-8.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::TextEncodeOptions;
/// let options = TextEncodeOptions::default().with_bom(true);
/// let _ = options;
/// ```
///
/// # Notes
///
/// - The caller owns the options.
/// - A borrowed result is bound by the lifetime of `&self`.
/// - These options can safely be shared through references.
#[derive(Debug, Clone)]
pub struct TextEncodeOptions {
    /// Write buffer size in bytes.
    pub buffer_size: usize,
    /// Whether to emit a leading UTF-8 BOM.
    pub include_bom: bool,
}

impl Default for TextEncodeOptions {
    fn default() -> Self {
        Self {
            buffer_size: DEFAULT_BUFFER_SIZE,
            include_bom: false,
        }
    }
}

impl TextEncodeOptions {
    /// Sets the buffer size.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::TextEncodeOptions;
    /// let options = TextEncodeOptions::default().with_buffer_size(2048);
    /// let _ = options;
    /// ```
    ///
    /// # Notes
    ///
    /// - Sizes below 256 are raised to 256. The codec rejects sizes above 1,048,576.
    /// - Ownership of the result transfers to the caller.
    /// - Access through shared references is thread-safe because `Self` has no shared state.
    pub fn with_buffer_size(mut self, size: usize) -> Self {
        self.buffer_size = size;
        self
    }

    /// Sets whether to emit a BOM.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::TextEncodeOptions;
    /// let options = TextEncodeOptions::default().with_bom(true);
    /// let _ = options;
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - A borrowed result is bound by the lifetime of `&self`.
    /// - Access through shared references is thread-safe because `Self` has no shared state.
    pub fn with_bom(mut self, include_bom: bool) -> Self {
        self.include_bom = include_bom;
        self
    }

    /// Returns the effective buffer size.
    fn effective_buffer_size(&self) -> IoResult<usize> {
        validated_buffer_size(self.buffer_size)
    }
}

/// Reads UTF-8 from a stream and builds a Reml [`String`](crate::text::String).
///
/// `TextDecodeOptions` controls BOM handling and malformed UTF-8.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{
///     decode_stream, BomHandling, InvalidSequenceStrategy, TextDecodeOptions,
/// };
/// let mut cursor = std::io::Cursor::new(b"hello".to_vec());
/// let options = TextDecodeOptions::default()
///     .with_bom_handling(BomHandling::Auto)
///     .with_invalid_sequence(InvalidSequenceStrategy::Error);
/// let text = decode_stream(&mut cursor, options)?;
/// assert_eq!(text.as_str(), "hello");
/// # Ok::<(), reml_runtime::text::UnicodeError>(())
/// ```
///
/// # Errors
///
/// - Returns a `UnicodeError` for phase `io.decode` if the `Reader` fails.
/// - Returns a `UnicodeError` for malformed UTF-8 under the `Error` policy.
///
/// # Notes
///
/// - The caller owns the returned [`String`](crate::text::String).
/// - The input buffer is borrowed only for the duration of the call.
/// - Concurrent calls require no extra synchronization because they share no state.
///
/// See also: [`encode_stream`], [`TextDecodeOptions`].
pub fn decode_stream<R>(reader: &mut R, options: TextDecodeOptions) -> UnicodeResult<TextString>
where
    R: Reader + ?Sized,
{
    reset_io_effects();
    let chunk_size = options.effective_buffer_size().map_err(io_decode_error)?;
    let mut chunk = vec![0_u8; chunk_size];
    let mut buffer = Vec::with_capacity(chunk_size);
    let mut text = std::string::String::new();
    let mut total_consumed = 0usize;
    let mut bom_checked = matches!(options.bom_handling, BomHandling::Ignore);
    let mut reached_eof = false;

    loop {
        if !reached_eof {
            match reader.read(&mut chunk) {
                Ok(0) => {
                    reached_eof = true;
                }
                Ok(read) => {
                    if read > 0 {
                        io_effects::record_io_operation(read);
                        merge_pending_io_effects();
                    }
                    buffer.extend_from_slice(&chunk[..read]);
                }
                Err(err) => {
                    merge_pending_io_effects();
                    return Err(io_decode_error(err));
                }
            }
        }

        if !bom_checked {
            total_consumed += match handle_bom(
                &mut buffer,
                options.bom_handling,
                &mut bom_checked,
                reached_eof,
            ) {
                Ok(skipped) => skipped,
                Err(err) => {
                    merge_pending_io_effects();
                    return Err(err);
                }
            };
            if !bom_checked {
                if reached_eof && buffer.is_empty() {
                    break;
                }
                continue;
            }
        }

        if buffer.is_empty() {
            if reached_eof {
                break;
            }
            continue;
        }

        let consumed =
            match consume_utf8_buffer(&buffer, &mut text, &options, total_consumed, reached_eof) {
                Ok(consumed) => consumed,
                Err(err) => {
                    merge_pending_io_effects();
                    return Err(err);
                }
            };
        if reached_eof {
            break;
        }
        buffer.drain(..consumed);
        total_consumed = total_consumed.saturating_add(consumed);
    }

    record_text_mem_copy(text.len());
    merge_pending_io_effects();
    Ok(TextString::from_std(text))
}

/// Writes a Reml [`Str`](crate::text::Str) to a stream as UTF-8.
///
/// Uses the buffer size and BOM setting in `TextEncodeOptions`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{encode_stream, TextEncodeOptions};
/// use reml_runtime::text::Str;
///
/// let text = Str::from("hello");
/// let mut cursor = std::io::Cursor::new(Vec::new());
/// encode_stream(&mut cursor, text, TextEncodeOptions::default())?;
/// assert_eq!(cursor.into_inner(), b"hello");
/// # Ok::<(), reml_runtime::text::UnicodeError>(())
/// ```
///
/// # Errors
///
/// Returns a `UnicodeError` for phase `io.encode` if the `Writer` fails.
///
/// # Notes
///
/// - The caller retains ownership of the writer.
/// - Borrows `text` for the duration of the call without copying it.
/// - Concurrent calls require no extra synchronization because they share no state.
///
/// See also: [`decode_stream`], [`TextEncodeOptions`].
pub fn encode_stream<W>(
    writer: &mut W,
    text: Str<'_>,
    options: TextEncodeOptions,
) -> UnicodeResult<()>
where
    W: Writer + ?Sized,
{
    reset_io_effects();
    let chunk_size = options.effective_buffer_size().map_err(io_encode_error)?;
    if options.include_bom {
        if let Err(err) = writer.write_all(UTF8_BOM) {
            merge_pending_io_effects();
            return Err(io_encode_error(err));
        }
    }

    let bytes = text.as_str().as_bytes();
    if bytes.is_empty() {
        let result = writer.flush().map_err(io_encode_error);
        merge_pending_io_effects();
        return result;
    }

    let mut offset = 0;
    while offset < bytes.len() {
        let end = (offset + chunk_size).min(bytes.len());
        if let Err(err) = writer.write_all(&bytes[offset..end]) {
            merge_pending_io_effects();
            return Err(io_encode_error(err));
        }
        offset = end;
    }
    let result = writer.flush().map_err(io_encode_error);
    merge_pending_io_effects();
    result
}

/// Applies the native codec's limits before allocation, reading, BOM emission, writing, or flushing.
fn validated_buffer_size(size: usize) -> IoResult<usize> {
    if size > MAX_BUFFER_SIZE {
        return Err(IoError::new(
            IoErrorKind::InvalidInput,
            "text stream buffer_size must be between 0 and 1048576",
        ));
    }
    Ok(cmp::max(size, MIN_BUFFER_SIZE))
}

/// Checks for a BOM and removes it from the buffer if required.
fn handle_bom(
    buffer: &mut Vec<u8>,
    handling: BomHandling,
    bom_checked: &mut bool,
    reached_eof: bool,
) -> UnicodeResult<usize> {
    if *bom_checked {
        return Ok(0);
    }
    match handling {
        BomHandling::Ignore => {
            *bom_checked = true;
            return Ok(0);
        }
        BomHandling::Auto | BomHandling::Require => {}
    }

    if buffer.len() >= UTF8_BOM.len() {
        if buffer.starts_with(UTF8_BOM) {
            buffer.drain(..UTF8_BOM.len());
            *bom_checked = true;
            return Ok(UTF8_BOM.len());
        }
        if matches!(handling, BomHandling::Require) && !buffer.is_empty() {
            return Err(missing_bom_error());
        }
        *bom_checked = true;
        return Ok(0);
    }

    if reached_eof {
        if matches!(handling, BomHandling::Require) {
            return Err(missing_bom_error());
        }
        *bom_checked = true;
    }
    Ok(0)
}

/// Consumes valid UTF-8 and handles malformed bytes according to the error or replacement policy.
fn consume_utf8_buffer(
    buffer: &[u8],
    output: &mut std::string::String,
    options: &TextDecodeOptions,
    total_consumed: usize,
    eof: bool,
) -> UnicodeResult<usize> {
    let mut consumed = 0usize;
    let output_limit = options.max_output_bytes.unwrap_or(usize::MAX);
    while consumed < buffer.len() {
        match std::str::from_utf8(&buffer[consumed..]) {
            Ok(valid) => {
                append_decoded(output, valid, output_limit)?;
                return Ok(buffer.len());
            }
            Err(err) => {
                let valid_up_to = err.valid_up_to();
                if valid_up_to > 0 {
                    let start = consumed;
                    let end = start + valid_up_to;
                    let prefix = std::str::from_utf8(&buffer[start..end])
                        .expect("valid UTF-8 slice per Utf8Error::valid_up_to");
                    append_decoded(output, prefix, output_limit)?;
                    consumed = end;
                }
                let width = match err.error_len() {
                    Some(width) => width,
                    None if eof => buffer.len() - consumed,
                    None => break,
                };
                record_text_unicode_event(width);
                if options.invalid_sequence == InvalidSequenceStrategy::Error {
                    return Err(UnicodeError::invalid_utf8(total_consumed + consumed)
                        .with_phase(DECODE_PHASE));
                }
                append_decoded(output, REPLACEMENT, output_limit)?;
                consumed += width;
            }
        }
    }
    Ok(consumed)
}

fn append_decoded(output: &mut String, value: &str, limit: usize) -> UnicodeResult<()> {
    if value.len() > limit - output.len() {
        return Err(UnicodeError::new(
            UnicodeErrorKind::DecodeFailure,
            "decoded text exceeds max_output_bytes",
        )
        .with_phase("io.decode.output_limit"));
    }
    output.push_str(value);
    Ok(())
}

/// Builds the error for a missing required BOM.
fn missing_bom_error() -> UnicodeError {
    UnicodeError::new(
        UnicodeErrorKind::DecodeFailure,
        "UTF-8 BOM is required but missing",
    )
    .with_phase(DECODE_PHASE)
}

/// Converts an I/O read error to a decode-phase `UnicodeError`.
fn io_decode_error(error: IoError) -> UnicodeError {
    map_io_error(error, UnicodeErrorKind::DecodeFailure, DECODE_PHASE)
}

/// Converts an I/O write error to an encode-phase `UnicodeError`.
fn io_encode_error(error: IoError) -> UnicodeError {
    map_io_error(error, UnicodeErrorKind::EncodeFailure, ENCODE_PHASE)
}

/// Formats an I/O error as a `UnicodeError`.
fn map_io_error(error: IoError, kind: UnicodeErrorKind, phase: &'static str) -> UnicodeError {
    let mut message = format!("IO error: {}", error.message());
    if let Some(context) = error.context() {
        message.push_str(&format!(" (operation: {})", context.operation()));
        if let Some(bytes) = context.bytes_processed() {
            message.push_str(&format!(", bytes_processed={bytes}"));
        }
    }
    let unexpected_eof = matches!(error.kind(), IoErrorKind::UnexpectedEof);
    let mut unicode_error = UnicodeError::new(kind, message)
        .with_phase(phase)
        .with_source(error);
    if unexpected_eof {
        unicode_error = unicode_error.with_phase("io.decode.eof");
    }
    unicode_error
}

/// Merges recorded I/O effects into the text effects.
fn merge_pending_io_effects() {
    let effects = io_effects::take_recorded_effects();
    merge_text_effects(effects);
}

/// Clears previously recorded I/O effects.
fn reset_io_effects() {
    let _ = io_effects::take_recorded_effects();
}
