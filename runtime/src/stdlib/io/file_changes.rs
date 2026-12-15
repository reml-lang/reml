use super::rooted::{check_provider, read_path};
use crate::io::IoErrorKind;
use crate::runtime::io_handler::{io_error_record, source_io_error_record};
use crate::{
    dec_ref, net_bytes_from_value, reml_adt_new, reml_box_u64, reml_get_type_tag, reml_is_ctor_tag,
    reml_result_err_payload, reml_result_ok_payload, REML_TAG_STRING,
};
use reml_runtime_core::file_changes::{self, AtomicWriteError, ChangeError, Durability, Entry};
use std::{ffi::c_void, io, path::Path, ptr::null_mut};

type Value = *mut c_void;

fn kind(error: &io::Error) -> IoErrorKind {
    match error.kind() {
        io::ErrorKind::AlreadyExists => IoErrorKind::AlreadyExists,
        io::ErrorKind::CrossesDevices => IoErrorKind::CrossDevice,
        kind => kind.into(),
    }
}

fn path_field(value: Value) -> Option<Value> {
    (!value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_STRING).then_some(value)
}

fn require_host() -> io::Result<()> {
    check_provider().map_err(|_| io::Error::from(io::ErrorKind::Unsupported))
}

fn change_paths<T>(
    source: Value,
    destination: Value,
    operation: &str,
    change: impl FnOnce(&Path, &Path) -> Result<T, ChangeError>,
    box_ok: impl FnOnce(T) -> Value,
) -> Value {
    let result = (|| {
        let source = unsafe { read_path(source) }.map_err(ChangeError::source)?;
        let destination = unsafe { read_path(destination) }.map_err(ChangeError::destination)?;
        require_host().map_err(ChangeError::destination)?;
        change(Path::new(&source), Path::new(&destination))
    })();
    match result {
        Ok(value) => unsafe { reml_result_ok_payload(box_ok(value)) },
        Err(error) => {
            let path = match error.entry {
                Entry::Source => source,
                Entry::Destination => destination,
            };
            unsafe {
                reml_result_err_payload(io_error_record(
                    kind(&error.cause),
                    &error.cause.to_string(),
                    path_field(path),
                    Some(operation),
                    None,
                ))
            }
        }
    }
}

#[export_name = "reml_std_io_fs_copy_v2"]
pub extern "C" fn copy_file(source: Value, destination: Value) -> Value {
    change_paths(
        source,
        destination,
        "copy_file",
        file_changes::copy_file,
        |copied| unsafe { reml_box_u64(copied) },
    )
}

#[export_name = "reml_std_io_fs_move_v2"]
pub extern "C" fn move_path(source: Value, destination: Value) -> Value {
    change_paths(
        source,
        destination,
        "move_path",
        file_changes::move_path,
        |()| null_mut(),
    )
}

#[export_name = "reml_std_io_fs_atomic_replace_v2"]
pub extern "C" fn atomic_replace(source: Value, destination: Value) -> Value {
    change_paths(
        source,
        destination,
        "atomic_replace",
        file_changes::atomic_replace,
        |()| null_mut(),
    )
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn atomic_writer_error(destination: Value, operation: &str, error: io::Error) -> Value {
    unsafe {
        reml_result_err_payload(io_error_record(
            kind(&error),
            &error.to_string(),
            path_field(destination),
            Some(operation),
            None,
        ))
    }
}

/// C 側がコールバックを実行し、継続の破棄時にも Writer と一時エントリを解放する。
///
/// # Safety
/// `destination` は有効な Path 値であり、各出力ポインタは書き込み可能であること。
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[no_mangle]
pub unsafe extern "C" fn reml_io_prepare_atomic_writer_v1(
    destination: Value,
    stage: *mut Value,
    fd: *mut libc::c_int,
    path: *mut Value,
) -> Value {
    use std::os::fd::IntoRawFd;

    let result = (|| {
        let text = unsafe { read_path(destination) }?;
        require_host()?;
        file_changes::AtomicWriter::prepare(Path::new(&text))
    })();
    match result {
        Ok((writer, file, staged_path)) => {
            unsafe {
                *path = crate::runtime_box_string(&staged_path.to_string_lossy());
                *fd = file.into_raw_fd();
                *stage = Box::into_raw(Box::new(writer)).cast();
            }
            null_mut()
        }
        Err(error) => atomic_writer_error(destination, "OpenWrite", error),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[no_mangle]
/// # Safety
/// `stage` は準備で得た未消費のポインタ、`destination` は有効な Path 値であること。
pub unsafe extern "C" fn reml_io_commit_atomic_writer_v1(stage: Value, destination: Value) -> Value {
    let writer = unsafe { Box::from_raw(stage.cast::<file_changes::AtomicWriter>()) };
    match writer.commit() {
        Ok(()) => null_mut(),
        Err(error) => atomic_writer_error(destination, "atomic_replace", error),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[no_mangle]
/// # Safety
/// `stage` は準備で得た未消費のポインタであること。
pub unsafe extern "C" fn reml_io_discard_atomic_writer_v1(stage: Value) {
    drop(unsafe { Box::from_raw(stage.cast::<file_changes::AtomicWriter>()) });
}

#[export_name = "reml_std_io_fs_write_atomic"]
pub extern "C" fn write_atomic(destination: Value, contents: Value, durability: Value) -> Value {
    let before = AtomicWriteError::BeforeReplace;
    let result = (|| {
        let path = unsafe { read_path(destination) }.map_err(before)?;
        require_host().map_err(before)?;
        let contents = unsafe { net_bytes_from_value(contents) }
            .map_err(|message| before(io::Error::new(io::ErrorKind::InvalidInput, message)))?;
        let durability = if unsafe { reml_is_ctor_tag(durability, 0) } {
            Durability::VisibilityOnly
        } else if unsafe { reml_is_ctor_tag(durability, 1) } {
            Durability::Sync
        } else {
            return Err(before(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected AtomicWriteDurability",
            )));
        };
        file_changes::write_atomic(Path::new(&path), &contents, durability)
    })();
    let (tag, error) = match result {
        Ok(()) => return unsafe { reml_result_ok_payload(null_mut()) },
        Err(AtomicWriteError::BeforeReplace(error)) => (0, error),
        Err(AtomicWriteError::AfterReplace(error)) => (1, error),
    };
    unsafe {
        let cause = source_io_error_record(
            kind(&error),
            &error.to_string(),
            path_field(destination),
            "write_atomic",
        );
        let failure = reml_adt_new(tag, cause);
        dec_ref(cause);
        reml_result_err_payload(failure)
    }
}
