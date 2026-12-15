//! AOTのテストプロセス内で使うメモリファイルのABI。

use reml_runtime_core::test_io::{TestIoBehavior, TestIoFixture, TestIoOperation};
use std::collections::BTreeMap;
use std::env;
use std::ffi::{c_char, CStr};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

const FIXTURE_PATH: &str = "REML_TEST_IO_FIXTURE_V1";
const AUDIT_PATH: &str = "REML_TEST_IO_AUDIT_V1";

#[derive(Clone, Copy)]
#[repr(i32)]
enum Status {
    Ok = 0,
    NotFound = 1,
    Unsupported = 2,
    Failed = 3,
    Invalid = 4,
}

#[derive(Clone, Copy)]
enum OpenMode {
    Read,
    Overwrite,
    Append,
    Truncate,
    WriteExisting,
}

impl OpenMode {
    fn decode(mode: i32) -> Result<Self, Status> {
        match mode {
            0 => Ok(Self::Read),
            1 => Ok(Self::Overwrite),
            2 => Ok(Self::Append),
            3 => Ok(Self::Truncate),
            4 => Ok(Self::WriteExisting),
            _ => Err(Status::Invalid),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Overwrite => "overwrite",
            Self::Append => "append",
            Self::Truncate => "truncate",
            Self::WriteExisting => "write",
        }
    }
}

struct Handle {
    path: String,
    offset: usize,
    mode: OpenMode,
}

struct Scope {
    fixture: TestIoFixture,
    audit: File,
    handles: BTreeMap<u64, Handle>,
    last_id: u64,
}

impl Scope {
    fn from_environment() -> Result<Self, Status> {
        let input = env::var_os(FIXTURE_PATH).ok_or(Status::Invalid)?;
        let audit = env::var_os(AUDIT_PATH).ok_or(Status::Invalid)?;
        let bytes = fs::read(input).map_err(|_| Status::Invalid)?;
        let fixture = serde_json::from_slice(&bytes).map_err(|_| Status::Invalid)?;
        let audit = OpenOptions::new()
            .append(true)
            .open(audit)
            .map_err(|_| Status::Invalid)?;
        Ok(Self {
            fixture,
            audit,
            handles: BTreeMap::new(),
            last_id: 0,
        })
    }
}

fn attempt(
    fixture: &TestIoFixture,
    audit: &mut File,
    operation: TestIoOperation,
    path: &str,
    mode: Option<&str>,
) -> Result<(), Status> {
    let behavior = fixture
        .operations
        .get(&operation)
        .copied()
        .unwrap_or_default();
    serde_json::to_writer(&mut *audit, &behavior.audit(operation, path, mode))
        .map_err(|_| Status::Invalid)?;
    audit.write_all(b"\n").map_err(|_| Status::Invalid)?;
    match behavior {
        TestIoBehavior::Allow => Ok(()),
        TestIoBehavior::Unsupported => Err(Status::Unsupported),
        TestIoBehavior::Fail => Err(Status::Failed),
    }
}

fn with_scope(run: impl FnOnce(&mut Scope) -> Result<(), Status>) -> i32 {
    static SCOPE: OnceLock<Result<Mutex<Scope>, Status>> = OnceLock::new();
    let result = SCOPE
        .get_or_init(|| Scope::from_environment().map(Mutex::new))
        .as_ref()
        .map_err(|status| *status)
        .and_then(|scope| {
            let mut scope = scope.lock().map_err(|_| Status::Invalid)?;
            run(&mut scope)
        });
    result.err().unwrap_or(Status::Ok) as i32
}

#[no_mangle]
pub extern "C" fn reml_test_io_active_v1() -> bool {
    env::var_os(FIXTURE_PATH).is_some_and(|path| !path.is_empty())
}

#[no_mangle]
pub unsafe extern "C" fn reml_test_io_open_v1(path: *const c_char, mode: i32, id: *mut u64) -> i32 {
    if path.is_null() || id.is_null() {
        return Status::Invalid as i32;
    }
    with_scope(|scope| {
        let path = unsafe { CStr::from_ptr(path) }
            .to_str()
            .map_err(|_| Status::Invalid)?;
        let mode = OpenMode::decode(mode)?;
        let next_id = scope.last_id.checked_add(1).ok_or(Status::Invalid)?;
        attempt(
            &scope.fixture,
            &mut scope.audit,
            TestIoOperation::Open,
            path,
            Some(mode.name()),
        )?;
        match mode {
            OpenMode::Read | OpenMode::WriteExisting if !scope.fixture.files.contains_key(path) => {
                return Err(Status::NotFound)
            }
            OpenMode::Read | OpenMode::WriteExisting => {}
            OpenMode::Truncate => {
                scope.fixture.files.entry(path.into()).or_default().clear();
            }
            OpenMode::Overwrite | OpenMode::Append => {
                scope.fixture.files.entry(path.into()).or_default();
            }
        }
        scope.last_id = next_id;
        scope.handles.insert(
            next_id,
            Handle {
                path: path.into(),
                offset: 0,
                mode,
            },
        );
        unsafe { *id = next_id };
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn reml_test_io_read_v1(
    id: u64,
    buffer: *mut u8,
    limit: usize,
    count: *mut usize,
) -> i32 {
    if buffer.is_null() || count.is_null() || limit > isize::MAX as usize {
        return Status::Invalid as i32;
    }
    with_scope(|scope| {
        let handle = scope.handles.get_mut(&id).ok_or(Status::Invalid)?;
        if matches!(
            handle.mode,
            OpenMode::Append | OpenMode::Truncate | OpenMode::WriteExisting
        ) {
            return Err(Status::Invalid);
        }
        attempt(
            &scope.fixture,
            &mut scope.audit,
            TestIoOperation::Read,
            &handle.path,
            None,
        )?;
        let bytes = scope
            .fixture
            .files
            .get(&handle.path)
            .ok_or(Status::NotFound)?;
        let accessible = bytes.get(handle.offset..).unwrap_or_default();
        let size = accessible.len().min(limit);
        unsafe {
            std::ptr::copy_nonoverlapping(accessible.as_ptr(), buffer, size);
            *count = size;
        }
        handle.offset += size;
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn reml_test_io_write_v1(
    id: u64,
    buffer: *const u8,
    size: usize,
    count: *mut usize,
) -> i32 {
    if buffer.is_null() || count.is_null() || size > isize::MAX as usize {
        return Status::Invalid as i32;
    }
    with_scope(|scope| {
        let handle = scope.handles.get_mut(&id).ok_or(Status::Invalid)?;
        if matches!(handle.mode, OpenMode::Read) {
            return Err(Status::Invalid);
        }
        attempt(
            &scope.fixture,
            &mut scope.audit,
            TestIoOperation::Write,
            &handle.path,
            None,
        )?;
        let bytes = scope
            .fixture
            .files
            .get_mut(&handle.path)
            .ok_or(Status::NotFound)?;
        if matches!(handle.mode, OpenMode::Append) {
            handle.offset = bytes.len();
        }
        let end = handle.offset.checked_add(size).ok_or(Status::Invalid)?;
        if end > bytes.len() {
            bytes
                .try_reserve(end - bytes.len())
                .map_err(|_| Status::Failed)?;
            bytes.resize(end, 0);
        }
        let input = unsafe { std::slice::from_raw_parts(buffer, size) };
        bytes[handle.offset..end].copy_from_slice(input);
        handle.offset = end;
        unsafe { *count = size };
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn reml_test_io_flush_v1(id: u64) -> i32 {
    with_scope(|scope| {
        let handle = scope.handles.get(&id).ok_or(Status::Invalid)?;
        attempt(
            &scope.fixture,
            &mut scope.audit,
            TestIoOperation::Flush,
            &handle.path,
            None,
        )
    })
}

#[no_mangle]
pub extern "C" fn reml_test_io_close_v1(id: u64) -> i32 {
    with_scope(|scope| {
        let handle = scope.handles.remove(&id).ok_or(Status::Invalid)?;
        attempt(
            &scope.fixture,
            &mut scope.audit,
            TestIoOperation::Close,
            &handle.path,
            None,
        )
    })
}
