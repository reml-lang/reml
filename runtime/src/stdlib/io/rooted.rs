use crate::abi::AbiStrInput;
use crate::io::IoErrorKind;
use crate::runtime::io_handler::io_error_record;
use crate::{
    inc_ref, reml_foreign_owner_new, reml_foreign_owner_payload_for, reml_get_type_tag,
    reml_is_ctor_tag, reml_path_has_native_style, reml_result_err_payload, reml_result_ok_payload,
    reml_source_metadata_register_record, reml_unbox_string, runtime_box_option_string,
    runtime_owned_record, REML_TAG_STRING,
};
use reml_runtime_core::rooted_io::{inspect_symlink, DirectoryRoot, RootedError, Symlinks};
use std::{ffi::c_void, io, path::Path};

#[cfg(unix)]
unsafe extern "C" {
    fn reml_io_own_read_fd_v1(fd: std::os::fd::RawFd) -> *mut c_void;
}

type Pointer = *mut c_void;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub(in crate::stdlib) fn outcome(
    result: Result<Pointer, RootedError>,
    operation: &str,
    path: Pointer,
) -> Pointer {
    let (kind, message) = match result {
        Ok(value) => return unsafe { reml_result_ok_payload(value) },
        Err(RootedError::OutsideRoot) => (
            IoErrorKind::OutsideRoot,
            "path leaves the directory root".into(),
        ),
        Err(RootedError::SymlinkForbidden) => (
            IoErrorKind::SymlinkForbidden,
            "path contains a forbidden symbolic link".into(),
        ),
        Err(RootedError::Unsupported) => (
            IoErrorKind::UnsupportedPlatform,
            "required path resolution is unavailable".into(),
        ),
        Err(RootedError::Io(error)) => (error.kind().into(), error.to_string()),
    };
    unsafe {
        let path = (!path.is_null() && reml_get_type_tag(path) == REML_TAG_STRING).then_some(path);
        reml_result_err_payload(io_error_record(kind, &message, path, Some(operation), None))
    }
}

pub(crate) unsafe fn read_path(path: Pointer) -> io::Result<String> {
    if path.is_null()
        || unsafe { reml_get_type_tag(path) } != REML_TAG_STRING
        || !unsafe { reml_path_has_native_style(path) }
    {
        return Err(invalid("expected a Path in the host format"));
    }
    let raw = unsafe { reml_unbox_string(path) };
    let input = AbiStrInput::new(raw.data, raw.length);
    let text = unsafe { input.decode_utf8() }.map_err(|_| invalid("expected a UTF-8 path"))?;
    if text.is_empty() || text.contains('\0') {
        return Err(invalid("expected a non-empty path without NUL"));
    }
    Ok(text.into())
}

pub(crate) fn check_provider() -> Result<(), RootedError> {
    if crate::native_test_io::reml_test_io_active_v1()
        || std::env::var_os("REML_STANDARD_IO_HOST_V1").is_some_and(|host| host == "restricted")
    {
        return Err(RootedError::Unsupported);
    }
    Ok(())
}

unsafe extern "C" fn release_root(root: Pointer) {
    drop(unsafe { Box::from_raw(root.cast::<DirectoryRoot>()) });
}

#[export_name = "reml_std_io_fs_open_root"]
pub extern "C" fn open_root(path: Pointer) -> Pointer {
    let result = (|| {
        let text = unsafe { read_path(path) }?;
        check_provider()?;
        let root = Box::into_raw(Box::new(DirectoryRoot::open(Path::new(&text))?)).cast();
        let owner = unsafe { reml_foreign_owner_new(root, release_root as Pointer) };
        if owner.is_null() {
            unsafe { release_root(root) };
            return Err(io::Error::from(io::ErrorKind::OutOfMemory).into());
        }
        Ok(owner)
    })();
    outcome(result, "open_root", path)
}

#[export_name = "reml_std_io_fs_open_under"]
pub extern "C" fn open_under(root: Pointer, child: Pointer, options: Pointer) -> Pointer {
    let result = (|| {
        let text = unsafe { read_path(child) }?;
        check_provider()?;
        let root = unsafe { reml_foreign_owner_payload_for(root, release_root as Pointer) };
        let root = unsafe { root.cast::<DirectoryRoot>().as_ref() }
            .ok_or_else(|| invalid("expected a live DirectoryRoot"))?;
        let symlinks = if options.is_null() || unsafe { reml_is_ctor_tag(options, 0) } {
            Symlinks::Deny
        } else if unsafe { reml_is_ctor_tag(options, 1) } {
            Symlinks::AllowWithinRoot
        } else {
            return Err(invalid("invalid rooted open options").into());
        };
        let file = root.open_under(Path::new(&text), symlinks)?;
        #[cfg(unix)]
        {
            use std::os::fd::IntoRawFd;
            let owner = unsafe { reml_io_own_read_fd_v1(file.into_raw_fd()) };
            if owner.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            Ok(owner)
        }
        #[cfg(not(unix))]
        {
            drop(file);
            Err(RootedError::Unsupported)
        }
    })();
    outcome(result, "open_under", child)
}

#[export_name = "reml_std_io_fs_inspect_symlink"]
pub extern "C" fn inspect(path: Pointer) -> Pointer {
    let result = (|| {
        let text = unsafe { read_path(path) }?;
        check_provider()?;
        let target = inspect_symlink(Path::new(&text))?;
        let target = runtime_box_option_string(target.as_deref());
        unsafe {
            inc_ref(path);
            let record = runtime_owned_record(vec![path, target]);
            let schema = b"path\x1ftarget";
            reml_source_metadata_register_record(record, schema.as_ptr(), schema.len() as i64);
            Ok(record)
        }
    })();
    outcome(result, "inspect_symlink", path)
}
