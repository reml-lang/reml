//! Buffered reader for `std.io`.
//!
//! Wraps a `Reader` with a buffer for line-oriented input and efficient small reads.
//! The entry points are [`BufferedReader`] and [`buffered()`].

use std::cmp;

use crate::text::Str;

use super::{
    adapters,
    buffer::IoCopyBuffer,
    effects::{record_buffer_allocation, record_buffer_usage},
    take_io_effects_snapshot, FsAdapter, IoContext, IoError, IoErrorKind, IoResult, Reader,
};

/// Minimum buffer capacity of 4 KiB.
const MIN_BUFFER_CAPACITY: usize = 4 * 1024;
/// Maximum buffer capacity of 1 MiB.
const MAX_BUFFER_CAPACITY: usize = 1024 * 1024;
/// Default byte limit of 1 MiB for `read_line`.
pub const DEFAULT_MAX_LINE_BYTES: usize = 1024 * 1024;

/// Buffers a `Reader` and supports line-oriented input.
///
/// Batches reads into the internal buffer and retrieves newline-delimited data with `read_line`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{buffered, read_line};
///
/// let cursor = std::io::Cursor::new(b"hello\nworld".to_vec());
/// let mut reader = buffered(cursor, 8 * 1024).map_err(|failure| failure.cause)?;
/// let first = read_line(&mut reader)?.expect("line");
/// assert_eq!(first.as_str(), "hello");
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Notes
///
/// - The `BufferedReader` owns the buffer.
/// - Returns owned strings.
/// - Reading changes the buffer and requires mutable access.
#[derive(Debug)]
pub struct BufferedReader<R> {
    /// Underlying reader.
    inner: R,
    /// Buffer for sequential reads.
    buffer: IoCopyBuffer,
    /// First unread position in the buffer.
    start: usize,
    /// End of readable data and next refill position.
    end: usize,
    /// Context for buffered I/O effects and metadata.
    context: IoContext,
    /// Maximum byte length of a single buffered line.
    max_line_bytes: usize,
}

/// 構築失敗の原因と、読み取り位置を保持した元のReader。
#[derive(Debug)]
pub struct BufferedReaderError<R> {
    pub cause: IoError,
    pub reader: R,
}

/// Convenience constructor for `BufferedReader`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::buffered;
///
/// let cursor = std::io::Cursor::new(b"data".to_vec());
/// let reader = buffered(cursor, 4096).expect("buffered reader");
/// assert!(reader.capacity() >= 4096);
/// ```
///
/// # Errors
///
/// - 容量が1 MiBを超えた場合は `LimitExceeded` と元のReaderを返す。
/// - 権限の検査に失敗した場合は、その原因と元のReaderを返す。
///
/// # Notes
///
/// - Raises `capacity` to at least 4 KiB.
/// - The caller owns the returned `BufferedReader`.
pub fn buffered<R>(reader: R, capacity: usize) -> Result<BufferedReader<R>, BufferedReaderError<R>>
where
    R: Reader,
{
    BufferedReader::try_new(reader, capacity)
}

/// Reads one line at a time from data held by a `BufferedReader`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{buffered, read_line};
///
/// let cursor = std::io::Cursor::new(b"a\nb\n".to_vec());
/// let mut reader = buffered(cursor, 4096).map_err(|failure| failure.cause)?;
/// assert_eq!(read_line(&mut reader)?.unwrap().as_str(), "a");
/// assert_eq!(read_line(&mut reader)?.unwrap().as_str(), "b");
/// assert!(read_line(&mut reader)?.is_none());
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Errors
///
/// - Returns `IoError` if the read fails.
/// - Returns `IoErrorKind::InvalidInput` if the buffered line is invalid UTF-8.
///
/// # Notes
///
/// - Removes the line ending, including both bytes of CRLF.
/// - Returns an owned string.
pub fn read_line<R>(reader: &mut BufferedReader<R>) -> IoResult<Option<Str<'static>>>
where
    R: Reader,
{
    reader.read_line()
}

impl<R> BufferedReader<R>
where
    R: Reader,
{
    /// Creates a `BufferedReader` with the requested buffer capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::BufferedReader;
    ///
    /// let cursor = std::io::Cursor::new(b"data".to_vec());
    /// let reader = BufferedReader::new(cursor, 4096)?;
    /// assert!(reader.capacity() >= 4096);
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoErrorKind::LimitExceeded` if `capacity` exceeds 1 MiB.
    /// - Returns `IoError` if the buffered I/O capability check fails.
    ///
    /// # Notes
    ///
    /// - Raises `capacity` to at least 4 KiB.
    /// - The caller owns the returned `BufferedReader`.
    pub fn new(reader: R, capacity: usize) -> IoResult<Self> {
        Self::try_new(reader, capacity).map_err(|failure| failure.cause)
    }

    /// 構築に失敗した場合は原因と元のReaderを返す。
    pub fn try_new(reader: R, capacity: usize) -> Result<Self, BufferedReaderError<R>> {
        let normalized = match normalize_capacity(capacity) {
            Ok(capacity) => capacity,
            Err(cause) => return Err(BufferedReaderError { cause, reader }),
        };
        let mut context = buffered_reader_context();
        if let Err(cause) = FsAdapter::global().ensure_buffered_io_capability() {
            return Err(BufferedReaderError {
                cause: cause.with_context(context),
                reader,
            });
        }
        record_buffer_allocation(normalized);
        context.set_effects(take_io_effects_snapshot());
        context.update_buffer_usage(normalized, 0);
        Ok(Self {
            inner: reader,
            buffer: IoCopyBuffer::lease(normalized),
            start: 0,
            end: 0,
            context,
            max_line_bytes: DEFAULT_MAX_LINE_BYTES,
        })
    }

    /// Sets the maximum number of bytes allowed in a single line by `read_line`.
    pub fn with_max_line_bytes(mut self, max_line_bytes: usize) -> IoResult<Self> {
        if max_line_bytes == 0 {
            return Err(IoError::new(
                IoErrorKind::InvalidInput,
                "line byte limit must be greater than zero",
            )
            .with_context(self.context.clone()));
        }
        self.max_line_bytes = max_line_bytes;
        Ok(self)
    }

    /// Returns the normalized buffer capacity.
    pub fn capacity(&self) -> usize {
        self.buffer.len()
    }

    /// Returns the current `IoContext`.
    pub fn context(&self) -> &IoContext {
        &self.context
    }

    /// Returns the number of unread bytes still in the buffer.
    fn available(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Advances the read cursor and updates buffer usage.
    fn consume(&mut self, amount: usize) {
        let available = self.available();
        let consumed = cmp::min(amount, available);
        self.start = cmp::min(self.start + consumed, self.buffer.len());
        if self.start == self.end {
            self.start = 0;
            self.end = 0;
        }
        self.context
            .update_buffer_usage(self.buffer.len(), self.available());
    }

    /// Refills the buffer and returns the number of bytes read.
    fn refill(&mut self) -> IoResult<usize> {
        self.start = 0;
        self.end = 0;
        let bytes = self.inner.read(&mut self.buffer[..])?;
        self.end = bytes;
        self.context
            .update_buffer_usage(self.buffer.len(), self.available());
        self.context.set_effects(take_io_effects_snapshot());
        Ok(bytes)
    }

    /// Reads one line and removes its line ending.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::{buffered, BufferedReader};
    ///
    /// let cursor = std::io::Cursor::new(b"alpha\r\nbeta".to_vec());
    /// let mut reader = BufferedReader::new(cursor, 4096)?;
    /// let line = reader.read_line()?.expect("line");
    /// assert_eq!(line.as_str(), "alpha");
    /// # Ok::<(), reml_runtime::io::IoError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `IoError` if the read fails.
    /// - Returns `IoErrorKind::InvalidInput` if the buffered line is invalid UTF-8.
    ///
    /// # Notes
    ///
    /// - Removes the carriage return in a CRLF ending.
    /// - Returns the remaining bytes as a line even if EOF follows without a newline.
    pub fn read_line(&mut self) -> IoResult<Option<Str<'static>>> {
        let mut line_buffer: Vec<u8> = Vec::new();

        loop {
            if self.available() == 0 {
                let read = self.refill()?;
                if read == 0 {
                    if line_buffer.is_empty() {
                        return Ok(None);
                    }
                    break;
                }
            }

            if let Some(pos) = self.buffer[self.start..self.end]
                .iter()
                .position(|&byte| byte == b'\n')
            {
                let absolute = self.start + pos;
                self.ensure_line_capacity(line_buffer.len(), pos)?;
                line_buffer.extend_from_slice(&self.buffer[self.start..absolute]);
                self.consume(pos + 1);
                if let Some(b'\r') = line_buffer.last() {
                    line_buffer.pop();
                }
                break;
            } else {
                let chunk = &self.buffer[self.start..self.end];
                self.ensure_line_capacity(line_buffer.len(), chunk.len())?;
                line_buffer.extend_from_slice(chunk);
                let consumed = chunk.len();
                self.consume(consumed);
            }
        }

        record_buffer_usage(line_buffer.len());
        self.context.set_effects(take_io_effects_snapshot());
        let text = std::string::String::from_utf8(line_buffer).map_err(|err| {
            IoError::new(IoErrorKind::InvalidInput, err.to_string())
                .with_context(self.context.clone())
        })?;
        Ok(Some(text.into()))
    }

    /// Checks whether appending to the line would exceed its configured limit.
    fn ensure_line_capacity(&self, accumulated: usize, additional: usize) -> IoResult<()> {
        let next_len = accumulated.checked_add(additional).ok_or_else(|| {
            IoError::new(IoErrorKind::LimitExceeded, "line byte limit overflow")
                .with_context(self.context.clone())
        })?;
        if next_len > self.max_line_bytes {
            return Err(IoError::new(
                IoErrorKind::LimitExceeded,
                format!("line exceeded byte limit {}", self.max_line_bytes),
            )
            .with_context(self.context.clone()));
        }
        Ok(())
    }
}

impl<R> Reader for BufferedReader<R>
where
    R: Reader,
{
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        if self.available() == 0 {
            self.refill()?;
        }

        let available = self.available();
        if available == 0 {
            return Ok(0);
        }

        let to_copy = cmp::min(buf.len(), available);
        buf[..to_copy].copy_from_slice(&self.buffer[self.start..self.start + to_copy]);
        self.consume(to_copy);
        Ok(to_copy)
    }
}

/// Normalizes the buffer capacity within the supported limits.
fn normalize_capacity(requested: usize) -> IoResult<usize> {
    if requested > MAX_BUFFER_CAPACITY {
        return Err(IoError::new(
            IoErrorKind::LimitExceeded,
            "buffer capacity exceeds supported maximum (1 MiB)",
        )
        .with_context(buffered_reader_context()));
    }
    let normalized = cmp::max(requested, MIN_BUFFER_CAPACITY);
    Ok(normalized)
}

/// Builds an `IoContext` for a buffered reader.
fn buffered_reader_context() -> IoContext {
    IoContext::new("buffered_reader").with_capability(adapters::CAP_MEMORY_BUFFERED_IO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn clamps_small_capacity_and_records_mem_effect() {
        let cursor = Cursor::new(b"".to_vec());
        let reader = buffered(cursor, 1024).expect("buffered ok");
        let effects_snapshot = reader.context().effects();
        assert!(effects_snapshot.mem);
        assert!(effects_snapshot.mem_bytes >= MIN_BUFFER_CAPACITY);
        assert_eq!(reader.capacity(), MIN_BUFFER_CAPACITY);
        assert_eq!(
            reader.context().capability(),
            Some(adapters::CAP_MEMORY_BUFFERED_IO)
        );
        let buffer_stats = reader
            .context()
            .buffer()
            .expect("buffer stats should be recorded");
        assert_eq!(buffer_stats.capacity() as usize, MIN_BUFFER_CAPACITY);
    }

    #[test]
    fn rejects_excessive_capacity_and_returns_the_unadvanced_reader() {
        let mut cursor = Cursor::new(b"prefix\nremaining\n".to_vec());
        cursor.set_position(7);
        let failure = buffered(cursor, MAX_BUFFER_CAPACITY + 1).unwrap_err();
        assert_eq!(failure.cause.kind(), IoErrorKind::LimitExceeded);
        assert_eq!(failure.reader.position(), 7);

        let mut retried = buffered(failure.reader, 0).unwrap();
        assert_eq!(
            read_line(&mut retried).unwrap().unwrap().as_str(),
            "remaining"
        );
    }

    #[test]
    fn read_line_supports_crlf_and_last_line() {
        let cursor = Cursor::new(b"line1\nline2\r\nlast".to_vec());
        let mut reader = buffered(cursor, 8 * 1024).expect("buffered ok");

        let line1 = read_line(&mut reader).expect("line1").expect("value");
        assert_eq!(line1.as_str(), "line1");

        let line2 = read_line(&mut reader).expect("line2").expect("value");
        assert_eq!(line2.as_str(), "line2");

        let last = read_line(&mut reader).expect("last").expect("value");
        assert_eq!(last.as_str(), "last");

        assert!(read_line(&mut reader).expect("eof").is_none());
    }

    #[test]
    fn read_line_returns_empty_string_for_blank_lines() {
        let cursor = Cursor::new(b"\n\n".to_vec());
        let mut reader = buffered(cursor, MIN_BUFFER_CAPACITY).expect("buffered ok");
        let first = read_line(&mut reader).expect("blank").expect("value");
        assert_eq!(first.as_str(), "");
        let second = read_line(&mut reader).expect("blank").expect("value");
        assert_eq!(second.as_str(), "");
        assert!(read_line(&mut reader).expect("eof").is_none());
    }

    #[test]
    fn read_line_rejects_input_over_explicit_limit() {
        let cursor = Cursor::new(b"12345\n".to_vec());
        let mut reader = buffered(cursor, MIN_BUFFER_CAPACITY)
            .expect("buffered ok")
            .with_max_line_bytes(4)
            .expect("valid line limit");

        let error = read_line(&mut reader).expect_err("line must exceed configured limit");
        assert_eq!(error.kind(), IoErrorKind::LimitExceeded);
    }

    #[test]
    fn rejects_zero_line_limit() {
        let cursor = Cursor::new(Vec::<u8>::new());
        let error = buffered(cursor, MIN_BUFFER_CAPACITY)
            .expect("buffered ok")
            .with_max_line_bytes(0)
            .expect_err("zero line limit must be rejected");
        assert_eq!(error.kind(), IoErrorKind::InvalidInput);
    }
}
