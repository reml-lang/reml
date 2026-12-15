//! Reader abstraction for `std.io`.
//!
//! Provides a `std::io::Read`-compatible contract that integrates I/O context
//! and effect tracking.

use std::io::Read;

use crate::text::{Bytes, UnicodeError};

use super::{
    adapters::CAP_IO_FS_READ,
    effects::{blocking_io_effect_labels, record_io_operation, take_io_effects_snapshot},
    FsAdapter, IoContext, IoError, IoErrorKind, IoResult, Writer,
};

/// Default byte limit of 16 MiB for `Reader::read_to_end`.
pub const DEFAULT_READ_TO_END_LIMIT: usize = 16 * 1024 * 1024;

/// Reader contract for the canonical and legacy `std.io` entry points.
///
/// Provides a `std::io::Read`-compatible interface that can attach
/// `IoError` and `IoContext` information to failures.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::Reader;
///
/// let mut cursor = std::io::Cursor::new(b"hello".to_vec());
/// let mut buf = [0_u8; 4];
/// let read = Reader::read(&mut cursor, &mut buf)?;
/// assert!(read > 0);
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Notes
///
/// - The caller keeps ownership of the input source.
/// - The caller owns the buffer and the reader writes the result into it.
/// - Concurrent shared access is safe for implementations with shareable state.
///
/// # See also
///
/// - [`Writer`]
/// - [`crate::io::copy`]
pub trait Reader {
    /// Reads into a buffer and returns the number of bytes read.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Reader;
    ///
    /// let mut cursor = std::io::Cursor::new(b"hi".to_vec());
    /// let mut buf = [0_u8; 8];
    /// let read = Reader::read(&mut cursor, &mut buf)?;
    /// assert_eq!(&buf[..read], b"hi");
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` on read failure. The implementation supplies the details.
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize>;

    /// Reads repeatedly until the buffer is full.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Reader;
    ///
    /// let mut cursor = std::io::Cursor::new(b"abcd".to_vec());
    /// let mut buf = [0_u8; 4];
    /// Reader::read_exact(&mut cursor, &mut buf)?;
    /// assert_eq!(&buf, b"abcd");
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoErrorKind::UnexpectedEof` if `read` returns zero bytes.
    /// Propagates other errors from `read`.
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        let mut filled = 0;
        while filled < buf.len() {
            match self.read(&mut buf[filled..]) {
                Ok(0) => {
                    return Err(IoError::unexpected_read_exact_eof(
                        buf.len(),
                        &buf[..filled],
                    ))
                }
                Ok(read) => filled += read,
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    /// Allocates a buffer of the requested size, reads into it, and returns `Bytes`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Reader;
    ///
    /// let mut cursor = std::io::Cursor::new(b"bytes".to_vec());
    /// let bytes = Reader::read_exact_bytes(&mut cursor, 5)?;
    /// assert_eq!(bytes.as_slice(), b"bytes");
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates any `IoError` from `read_exact`.
    /// Returns `IoErrorKind::InvalidInput` if conversion to `Bytes` fails.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `Bytes`.
    /// - Preallocates the buffer, using memory proportional to the requested size.
    fn read_exact_bytes(&mut self, size: usize) -> IoResult<Bytes> {
        let mut buffer = vec![0_u8; size];
        self.read_exact(&mut buffer)?;
        Bytes::from_vec(buffer).map_err(|error| unicode_error_to_io(error, "read_exact_bytes"))
    }

    /// Reads to EOF and returns the data as `Bytes`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Reader;
    ///
    /// let mut cursor = std::io::Cursor::new(b"full".to_vec());
    /// let bytes = Reader::read_to_end(&mut cursor)?;
    /// assert_eq!(bytes.as_slice(), b"full");
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates any `IoError` from `read`.
    /// Returns `IoErrorKind::InvalidInput` if conversion to `Bytes` fails.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `Bytes`.
    /// - Reading to EOF can use memory proportional to the input size.
    /// - Records allocation effects.
    fn read_to_end(&mut self) -> IoResult<Bytes> {
        self.read_to_end_with_limit(DEFAULT_READ_TO_END_LIMIT)
    }

    /// Reads to EOF with a maximum of `max_bytes`.
    ///
    /// Returns `IoErrorKind::LimitExceeded` for oversized input without returning partial data.
    fn read_to_end_with_limit(&mut self, max_bytes: usize) -> IoResult<Bytes> {
        let mut buffer = Vec::with_capacity(8 * 1024);
        let mut chunk = [0_u8; 8 * 1024];
        loop {
            let read = self.read(&mut chunk)?;
            if read == 0 {
                break;
            }
            let next_len = buffer.len().checked_add(read).ok_or_else(|| {
                IoError::new(
                    IoErrorKind::LimitExceeded,
                    "read_to_end byte limit overflow",
                )
            })?;
            if next_len > max_bytes {
                return Err(IoError::new(
                    IoErrorKind::LimitExceeded,
                    format!("read_to_end exceeded byte limit {max_bytes}"),
                ));
            }
            buffer.extend_from_slice(&chunk[..read]);
        }
        Bytes::from_vec(buffer).map_err(|error| unicode_error_to_io(error, "read_to_end"))
    }

    /// Convenience method for copying to a `Writer`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{Reader, Writer};
    ///
    /// let mut reader = std::io::Cursor::new(b"copy".to_vec());
    /// let mut writer = std::io::Cursor::new(Vec::new());
    /// let written = Reader::copy_to(&mut reader, &mut writer)?;
    /// assert_eq!(written, 4);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` if reading or writing fails.
    ///
    /// # Notes
    ///
    /// - Calls [`crate::io::copy`].
    /// - Copies in chunks through a fixed-size buffer.
    fn copy_to<W: Writer>(&mut self, writer: &mut W) -> IoResult<u64>
    where
        Self: Sized,
    {
        super::copy(self, writer)
    }
}

impl<T> Reader for T
where
    T: Read,
{
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        FsAdapter::global()
            .ensure_read_capability()
            .map_err(|err| err.with_context(read_context("read")))?;
        record_io_operation(buf.len());
        match Read::read(self, buf) {
            Ok(bytes) => {
                take_io_effects_snapshot();
                Ok(bytes)
            }
            Err(err) => {
                let effects = take_io_effects_snapshot();
                Err(IoError::from_std(
                    err,
                    read_context("read")
                        .with_bytes_processed(buf.len() as u64)
                        .with_effects(effects),
                ))
            }
        }
    }
}

/// Builds an `IoContext` for a read operation.
fn read_context(operation: &'static str) -> IoContext {
    IoContext::new(operation)
        .with_capability(CAP_IO_FS_READ)
        .with_effects(blocking_io_effect_labels())
}

/// Converts a `UnicodeError` to an `IoError` and attaches the operation name.
fn unicode_error_to_io(error: UnicodeError, operation: &'static str) -> IoError {
    IoError::new(IoErrorKind::InvalidInput, error.message().to_owned())
        .with_context(IoContext::new(operation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn read_exact_keeps_partial_bytes_and_does_not_rewind() {
        let mut cursor = Cursor::new([0, 0xff, b'x']);
        let error = Reader::read_exact_bytes(&mut cursor, 5).unwrap_err();
        assert_eq!(error.kind(), IoErrorKind::UnexpectedEof);
        assert_eq!(error.read_exact_eof().unwrap().requested, 5);
        assert_eq!(error.read_exact_eof().unwrap().partial, [0, 0xff, b'x']);
        assert_eq!(cursor.position(), 3);

        let exhausted = Reader::read_exact_bytes(&mut cursor, 1).unwrap_err();
        assert_eq!(exhausted.read_exact_eof().unwrap().requested, 1);
        assert!(exhausted.read_exact_eof().unwrap().partial.is_empty());
    }

    #[test]
    fn read_to_end_with_limit_accepts_exact_boundary() {
        let mut cursor = Cursor::new(b"four".to_vec());
        let bytes = Reader::read_to_end_with_limit(&mut cursor, 4).expect("exact limit");
        assert_eq!(bytes.as_slice(), b"four");
    }

    #[test]
    fn read_to_end_with_limit_rejects_oversized_input() {
        let mut cursor = Cursor::new(b"five!".to_vec());
        let error = Reader::read_to_end_with_limit(&mut cursor, 4)
            .expect_err("input must exceed configured limit");
        assert_eq!(error.kind(), IoErrorKind::LimitExceeded);
    }
}
