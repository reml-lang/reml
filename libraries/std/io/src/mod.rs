//! Core implementation of `std.io`.
//!
//! Provides file and text streaming I/O through [`Reader`](crate::io::Reader) and [`Writer`](crate::io::Writer).
//! Use [`copy`](crate::io::copy), [`with_reader`](crate::io::with_reader),
//! and [`with_writer`](crate::io::with_writer) for streams, and
//! [`decode_stream`](crate::io::decode_stream) and [`encode_stream`](crate::io::encode_stream) for text.
//!
//! During the source rename, this Rust facade groups the providers for
//! `std.io.file`, `std.io.buffered`, and `std.io.text`.
//! Native exports and frontend examples that use the older `std.io` vocabulary
//! provide compatibility and historical context.

#[path = "../../../../runtime/hosts/io/src/adapters.rs"]
mod adapters;
mod bridge;
mod buffer;
mod buffered;
mod context;
mod effects;
#[path = "../../../../runtime/hosts/io/src/env.rs"]
mod env;
mod error;
mod facade;
#[path = "../../../../runtime/hosts/io/src/file.rs"]
mod file;
mod logging;
#[path = "../../../../runtime/hosts/io/src/metadata.rs"]
mod metadata;
mod options;
#[path = "../../../../runtime/hosts/io/src/permissions.rs"]
mod permissions;
mod reader;
#[path = "../../../../runtime/hosts/io/src/scope.rs"]
mod scope;
#[path = "../../../../runtime/hosts/io/src/streams.rs"]
mod streams;
mod text_stream;
#[path = "../../../../runtime/hosts/io/src/watcher/mod.rs"]
mod watcher;
#[path = "../../../../runtime/hosts/io/src/watcher_audit.rs"]
mod watcher_audit;
mod writer;

use buffer::IoCopyBuffer;

pub use adapters::{FsAdapter, WatcherAdapter};
pub(crate) use bridge::{attach_bridge_stage_metadata, record_bridge_stage_probe};
pub use buffered::{
    buffered, read_line, BufferedReader, BufferedReaderError, DEFAULT_MAX_LINE_BYTES,
};
pub use context::{BufferStats, GlobStats, IoContext, WatchStats};
pub(crate) use effects::record_io_operation;
pub use effects::{take_io_effects_snapshot, take_watch_metrics_snapshot, WatchMetricsSnapshot};
pub use env::{time_env_snapshot, TimeEnvSnapshot};
pub use error::{IoError, IoErrorKind, IoResult, ReadExactEof};
pub use facade::{mode_from, open_with_mode, options_from_mode, IoHandle, IoLogEvent, IoOpenMode};
pub use file::File;
pub use logging::{log_io, log_io_event, IoAuditRecord, IoAuditSink};
pub use metadata::FileMetadata;
pub use options::FileOptions;
pub use permissions::FilePermissions;
pub use reader::{Reader, DEFAULT_READ_TO_END_LIMIT};
pub use scope::{
    leak_tracker_snapshot, reset_leak_tracker, with_file, with_temp_dir, ScopeGuard,
    ScopedFileMode, TempDirGuard,
};
pub use streams::{copy_runtime_bridge_paths, with_reader, with_writer};
pub use text_stream::{
    decode_stream, encode_stream, BomHandling, InvalidSequenceStrategy, TextDecodeOptions,
    TextEncodeOptions,
};
pub use watcher::{
    close_watcher, watch, watch_with_limits, WatchEvent, WatchLimits, Watcher, WatcherHandle,
};
pub(crate) use watcher::{prepare_watch, WatchDelivery, WatchQueue};
pub use watcher_audit::{WatcherAuditEvent, WatcherAuditSnapshot, WatcherEventRecorder};
pub use writer::Writer;

/// Closes a watcher under the specification's `close(watcher)` name.
pub fn close(watcher: Watcher) -> IoResult<()> {
    close_watcher(watcher)
}

/// Fixed-size buffer used by [`copy`].
const IO_COPY_BUFFER_SIZE: usize = 64 * 1024;

/// Copies a stream from a reader to a writer.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::copy;
///
/// let mut reader = std::io::Cursor::new(b"hello".to_vec());
/// let mut writer = std::io::Cursor::new(Vec::new());
/// let written = copy(&mut reader, &mut writer)?;
/// assert_eq!(written, 5);
/// assert_eq!(writer.into_inner(), b"hello".to_vec());
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Errors
///
/// Returns `IoError` if reading or writing fails.
///
/// # Notes
///
/// - Allocates a fixed-size copy buffer internally.
/// - Records I/O effects such as blocking during the operation.
/// - Ownership of the result transfers to the caller.
pub fn copy<R, W>(reader: &mut R, writer: &mut W) -> IoResult<u64>
where
    R: Reader + ?Sized,
    W: Writer + ?Sized,
{
    let mut total: u64 = 0;
    effects::record_buffer_allocation(IO_COPY_BUFFER_SIZE);
    let mut buffer = IoCopyBuffer::lease(IO_COPY_BUFFER_SIZE);
    loop {
        let read = reader.read(&mut buffer[..]).map_err(|err| {
            err.map_context(|ctx| ctx.with_bytes_processed(total).with_helper("copy"))
        })?;
        if read == 0 {
            break;
        }
        effects::record_buffer_usage(read);
        writer.write_all(&buffer[..read]).map_err(|err| {
            err.map_context(|ctx| ctx.with_bytes_processed(total).with_helper("copy"))
        })?;
        total = total.saturating_add(read as u64);
    }
    Ok(total)
}

/// Copies a file by path for the generated bridge.
#[cfg(all(test, feature = "io"))]
mod tests {
    use super::*;
    use std::io::{self, Read};
    use tempfile::tempdir;

    struct FailingReader;

    impl Read for FailingReader {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("forced read failure for tests"))
        }
    }

    #[test]
    fn reader_failure_carries_effects_and_bytes_processed() {
        let mut reader = FailingReader;
        let mut buffer = [0_u8; 32];
        let error = <FailingReader as Reader>::read(&mut reader, &mut buffer)
            .expect_err("read should surface IoError");
        let context = error
            .context()
            .expect("IoContext should be attached to read failure");
        let effects = context.effects();
        assert!(effects.io, "io effect flag should be set");
        assert!(effects.io_blocking, "io_blocking effect flag should be set");
        assert_eq!(
            context.bytes_processed(),
            Some(buffer.len() as u64),
            "bytes_processed should match requested buffer length"
        );
        assert_eq!(
            context.capability(),
            Some(adapters::CAP_IO_FS_READ),
            "read capability metadata should be recorded"
        );
    }

    #[test]
    fn with_reader_error_reports_path_and_capability() {
        let tmp = tempdir().expect("temp dir");
        let missing = tmp.path().join("missing.txt");
        let error = with_reader(&missing, |_reader| Ok(()))
            .expect_err("opening a missing file should fail");
        let context = error
            .context()
            .expect("IoContext should be attached to with_reader failure");
        assert_eq!(
            context.capability(),
            Some(adapters::CAP_IO_FS_READ),
            "with_reader must capture the read capability id"
        );
        assert_eq!(
            context.path().map(|path| path.as_path()),
            Some(missing.as_path()),
            "missing path should be propagated"
        );
        let effects = context.effects();
        assert!(effects.io, "io effect flag must be set");
        assert!(effects.io_blocking, "blocking flag must remain set");
    }
}
