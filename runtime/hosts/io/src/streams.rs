//! ファイルを開き、権限とスコープの有効期間を確認してストリームを貸し出す。

use std::{
    fs::{self, File as StdFile},
    path::Path,
};

use super::{adapters, copy, effects, FsAdapter, IoContext, IoError, IoResult, Reader, Writer};

#[doc(hidden)]
pub fn copy_runtime_bridge_paths<P, Q>(src: P, dst: Q) -> IoResult<u64>
where
    P: AsRef<Path>,
    Q: AsRef<Path>,
{
    let src = src.as_ref();
    let dst = dst.as_ref();
    let reader_context = with_reader_context(src);
    let writer_context = copy_writer_context(dst);
    let adapter = FsAdapter::global();

    adapter
        .ensure_read_capability()
        .map_err(|err| err.with_context(reader_context.clone()))?;
    adapter
        .ensure_write_capability()
        .map_err(|err| err.with_context(writer_context.clone()))?;
    adapter
        .ensure_permissions_modify()
        .map_err(|err| err.with_context(writer_context.clone()))?;

    effects::record_io_operation(0);
    let mut reader = match StdFile::open(src) {
        Ok(file) => {
            effects::take_io_effects_snapshot();
            file
        }
        Err(err) => {
            let effects = effects::take_io_effects_snapshot();
            return Err(IoError::from_std(err, reader_context.with_effects(effects)));
        }
    };

    effects::record_io_operation(0);
    let mut writer = match StdFile::create(dst) {
        Ok(file) => {
            effects::take_io_effects_snapshot();
            file
        }
        Err(err) => {
            let effects = effects::take_io_effects_snapshot();
            return Err(IoError::from_std(err, writer_context.with_effects(effects)));
        }
    };

    let copied = copy(&mut reader, &mut writer).map_err(|err| {
        err.map_context(|ctx| match ctx.operation() {
            "read" => ctx.with_path(src).with_helper("copy"),
            "write" | "write_all" | "flush" => ctx.with_path(dst).with_helper("copy"),
            _ => ctx.with_helper("copy"),
        })
    })?;

    sync_destination_permissions(src, dst, writer_context)?;
    Ok(copied)
}

fn sync_destination_permissions(src: &Path, dst: &Path, context: IoContext) -> IoResult<()> {
    let source_permissions = fs::metadata(src)
        .map_err(|err| IoError::from_std(err, context.clone().with_path(src)))?
        .permissions();
    fs::set_permissions(dst, source_permissions)
        .map_err(|err| IoError::from_std(err, context.with_path(dst).with_helper("copy")))
}

/// Opens a `std::fs::File` and calls the closure with a `Reader`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{with_reader, Reader};
/// use tempfile::tempdir;
///
/// let dir = tempdir()?;
/// let path = dir.path().join("input.txt");
/// std::fs::write(&path, b"data")?;
/// let size = with_reader(&path, |reader| {
///     let bytes = reader.read_to_end()?;
///     Ok(bytes.as_slice().len())
/// })?;
/// assert_eq!(size, 4);
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Errors
///
/// - Returns `IoError` if the read permission check fails.
/// - Returns `IoError` if `std::fs::File::open` fails.
/// - Propagates any `IoError` returned by `f`.
///
/// # Notes
///
/// - Borrows `path` only for the duration of the call.
/// - Drops the `std::fs::File` after the closure runs.
/// - Records I/O effects such as blocking during the operation.
pub fn with_reader<P, F, T>(path: P, f: F) -> IoResult<T>
where
    P: AsRef<Path>,
    F: FnOnce(&mut dyn Reader) -> IoResult<T>,
{
    let path = path.as_ref();
    let context = with_reader_context(path);
    FsAdapter::global()
        .ensure_read_capability()
        .map_err(|err| err.with_context(context.clone()))?;
    effects::record_io_operation(0);
    let mut file = match StdFile::open(path) {
        Ok(file) => {
            effects::take_io_effects_snapshot();
            file
        }
        Err(err) => {
            let effects = effects::take_io_effects_snapshot();
            return Err(IoError::from_std(err, context.with_effects(effects)));
        }
    };
    let reader: &mut dyn Reader = &mut file;
    f(reader)
}

/// Creates a `std::fs::File` and calls the closure with a `Writer`.
///
/// # Examples
///
/// ```
/// use reml_runtime::io::{with_writer, Writer};
/// use tempfile::tempdir;
///
/// let dir = tempdir()?;
/// let path = dir.path().join("output.txt");
/// with_writer(&path, |writer| {
///     Writer::write_all(writer, b"data")?;
///     Ok(())
/// })?;
/// let content = std::fs::read(&path)?;
/// assert_eq!(content, b"data");
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
///
/// # Errors
///
/// - Returns `IoError` if the write or permission-change check fails.
/// - Returns `IoError` if `std::fs::File::create` fails.
/// - Propagates any `IoError` returned by `f`.
///
/// # Notes
///
/// - Borrows `path` only for the duration of the call.
/// - Drops the `std::fs::File` after the closure runs.
/// - Records I/O effects such as blocking during the operation.
pub fn with_writer<P, F, T>(path: P, f: F) -> IoResult<T>
where
    P: AsRef<Path>,
    F: FnOnce(&mut dyn Writer) -> IoResult<T>,
{
    let path = path.as_ref();
    let context = with_writer_context(path);
    let adapter = FsAdapter::global();
    adapter
        .ensure_write_capability()
        .map_err(|err| err.with_context(context.clone()))?;
    adapter
        .ensure_permissions_modify()
        .map_err(|err| err.with_context(context.clone()))?;
    effects::record_io_operation(0);
    let mut file = match StdFile::create(path) {
        Ok(file) => {
            effects::take_io_effects_snapshot();
            file
        }
        Err(err) => {
            let effects = effects::take_io_effects_snapshot();
            return Err(IoError::from_std(err, context.with_effects(effects)));
        }
    };
    let writer: &mut dyn Writer = &mut file;
    f(writer)
}

/// Builds the `IoContext` for `with_reader`.
fn with_reader_context(path: &Path) -> IoContext {
    IoContext::new("with_reader")
        .with_path(path)
        .with_helper("with_reader")
        .with_capability(adapters::CAP_IO_FS_READ)
        .with_effects(effects::blocking_io_effect_labels())
}

/// Builds the `IoContext` for `with_writer`.
fn with_writer_context(path: &Path) -> IoContext {
    IoContext::new("with_writer")
        .with_path(path)
        .with_helper("with_writer")
        .with_capability(adapters::CAP_IO_FS_WRITE)
        .with_effects(effects::blocking_io_effect_labels())
}

fn copy_writer_context(path: &Path) -> IoContext {
    IoContext::new("write")
        .with_path(path)
        .with_helper("copy")
        .with_capability(adapters::CAP_IO_FS_WRITE)
        .with_effects(effects::blocking_io_effect_labels())
}
