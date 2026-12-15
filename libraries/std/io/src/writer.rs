use std::io::Write;

use crate::text::Bytes;

use super::{
    adapters::CAP_IO_FS_WRITE,
    effects::{blocking_io_effect_labels, record_io_operation, take_io_effects_snapshot},
    FsAdapter, IoContext, IoError, IoErrorKind, IoResult,
};

/// Writer contract for the canonical and legacy `std.io` entry points.
///
/// Provides a `std::io::Write`-compatible interface that can attach
/// `IoError` and `IoContext` information to failures.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::Writer;
///
/// let mut cursor = std::io::Cursor::new(Vec::new());
/// Writer::write_all(&mut cursor, b"hello")?;
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Notes
///
/// - The caller retains ownership of the output destination.
/// - Concurrent shared access is safe for implementations with shareable state.
pub trait Writer {
    /// Writes the buffer contents and returns the number of bytes written.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Writer;
    ///
    /// let mut cursor = std::io::Cursor::new(Vec::new());
    /// let written = Writer::write(&mut cursor, b"hi")?;
    /// assert!(written > 0);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` on write failure. The implementation supplies the details.
    fn write(&mut self, buf: &[u8]) -> IoResult<usize>;

    /// Flushes pending writes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Writer;
    ///
    /// let mut cursor = std::io::Cursor::new(Vec::new());
    /// Writer::write_all(&mut cursor, b"flush")?;
    /// Writer::flush(&mut cursor)?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` if flushing fails.
    fn flush(&mut self) -> IoResult<()>;

    /// Writes repeatedly until the entire buffer has been consumed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Writer;
    ///
    /// let mut cursor = std::io::Cursor::new(Vec::new());
    /// Writer::write_all(&mut cursor, b"hello")?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoErrorKind::WriteZero` when `write` writes zero bytes.
    /// Propagates other errors from `write`.
    fn write_all(&mut self, mut buf: &[u8]) -> IoResult<()> {
        let mut total_written: u64 = 0;
        while !buf.is_empty() {
            match self.write(buf) {
                Ok(0) => {
                    return Err(
                        IoError::new(IoErrorKind::WriteZero, "writer wrote zero bytes")
                            .with_context(
                                write_context("write_all").with_bytes_processed(total_written),
                            ),
                    )
                }
                Ok(written) => {
                    total_written = total_written.saturating_add(written as u64);
                    buf = &buf[written..];
                }
                Err(err) => {
                    return Err(err.map_context(|ctx| ctx.with_bytes_processed(total_written)))
                }
            }
        }
        Ok(())
    }

    /// Writes `Bytes` as a borrowed slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Writer;
    /// use reml_runtime::text::Bytes;
    ///
    /// let mut cursor = std::io::Cursor::new(Vec::new());
    /// let bytes = Bytes::from_slice(b"bytes");
    /// let written = Writer::write_bytes(&mut cursor, bytes)?;
    /// assert!(written > 0);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `IoError` if writing fails.
    fn write_bytes(&mut self, bytes: Bytes) -> IoResult<usize> {
        self.write(bytes.as_slice())
    }

    /// Writes all of the supplied `Bytes`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::Writer;
    /// use reml_runtime::text::Bytes;
    ///
    /// let mut cursor = std::io::Cursor::new(Vec::new());
    /// let bytes = Bytes::from_slice(b"all");
    /// Writer::write_all_bytes(&mut cursor, bytes)?;
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates any `IoError` from `write_all`.
    fn write_all_bytes(&mut self, bytes: Bytes) -> IoResult<()> {
        self.write_all(bytes.as_slice())
    }
}

impl<T> Writer for T
where
    T: Write,
{
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        FsAdapter::global()
            .ensure_write_capability()
            .map_err(|err| err.with_context(write_context("write")))?;
        record_io_operation(buf.len());
        match Write::write(self, buf) {
            Ok(bytes) => {
                take_io_effects_snapshot();
                Ok(bytes)
            }
            Err(err) => {
                let effects = take_io_effects_snapshot();
                Err(IoError::from_std(
                    err,
                    write_context("write")
                        .with_bytes_processed(buf.len() as u64)
                        .with_effects(effects),
                ))
            }
        }
    }

    fn flush(&mut self) -> IoResult<()> {
        record_io_operation(0);
        match Write::flush(self) {
            Ok(()) => {
                take_io_effects_snapshot();
                Ok(())
            }
            Err(err) => {
                let effects = take_io_effects_snapshot();
                Err(IoError::from_std(
                    err,
                    write_context("flush").with_effects(effects),
                ))
            }
        }
    }
}

/// Builds an `IoContext` for a write operation.
fn write_context(operation: &'static str) -> IoContext {
    IoContext::new(operation)
        .with_capability(CAP_IO_FS_WRITE)
        .with_effects(blocking_io_effect_labels())
}
