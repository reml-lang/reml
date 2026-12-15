//! 出力パイプを公式提供元に貸し出し、回収時はホストの実装で読み捨てる。

use std::io;

use reml_contracts::resource_plugin::{ProcessPipe, ProcessPipeApiV1};

#[cfg(unix)]
pub(super) use std::os::fd::OwnedFd as OwnedPipe;
#[cfg(windows)]
pub(super) use std::os::windows::io::OwnedHandle as OwnedPipe;

#[cfg(windows)]
#[path = "windows_pipe.rs"]
mod windows;
#[cfg(windows)]
pub(super) use windows::pair;
#[cfg(windows)]
use windows::{read, set_nonblocking};

static PROCESS: ProcessPipeApiV1 = ProcessPipeApiV1 {
    set_nonblocking,
    read,
};

#[cfg(all(feature = "official_native_plugin_export", reml_native_plugin_host))]
#[no_mangle]
extern "C" fn reml_process_pipe_api_v1() -> *const ProcessPipeApiV1 {
    &PROCESS
}

fn process<T>(call: impl FnOnce(ProcessPipeApiV1) -> io::Result<T>) -> io::Result<T> {
    #[cfg(reml_native_plugin_host)]
    return crate::runtime::plugin_public_native::with_process_pipes(PROCESS, call)
        .map_err(io::Error::other)?;
    #[cfg(not(reml_native_plugin_host))]
    call(PROCESS)
}

fn raw(pipe: &OwnedPipe) -> ProcessPipe {
    #[cfg(unix)]
    {
        std::os::fd::AsRawFd::as_raw_fd(pipe)
    }
    #[cfg(windows)]
    {
        std::os::windows::io::AsRawHandle::as_raw_handle(pipe)
    }
}

pub(super) fn configure(pipe: &OwnedPipe) -> io::Result<()> {
    process(|api| status(unsafe { (api.set_nonblocking)(raw(pipe)) }))
}

pub(super) fn read_chunk(pipe: &OwnedPipe, buffer: &mut [u8], reaping: bool) -> io::Result<usize> {
    let mut read = |api: ProcessPipeApiV1| {
        let mut count = usize::MAX;
        status(unsafe { (api.read)(raw(pipe), buffer.as_mut_ptr(), buffer.len(), &mut count) })?;
        if count <= buffer.len() {
            Ok(count)
        } else {
            Err(io::Error::other(
                "提供元が不正なパイプ読み取り長を返しました",
            ))
        }
    };
    if reaping {
        read(PROCESS)
    } else {
        process(read)
    }
}

fn status(code: i32) -> io::Result<()> {
    if code == 0 {
        return Ok(());
    }
    #[cfg(windows)]
    if code == windows::ERROR_NO_DATA {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "パイプにデータがありません",
        ));
    }
    Err(io::Error::from_raw_os_error(code))
}

#[cfg(unix)]
fn errno() -> i32 {
    io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO)
}

#[cfg(unix)]
unsafe extern "C" fn set_nonblocking(fd: ProcessPipe) -> i32 {
    fn fcntl(call: impl Fn() -> i32) -> Result<i32, i32> {
        loop {
            let result = call();
            if result >= 0 {
                return Ok(result);
            }
            let error = errno();
            if error != libc::EINTR {
                return Err(error);
            }
        }
    }
    fcntl(|| unsafe { libc::fcntl(fd, libc::F_GETFL) })
        .and_then(|flags| {
            fcntl(|| unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) })
        })
        .err()
        .unwrap_or(0)
}

#[cfg(unix)]
unsafe extern "C" fn read(fd: ProcessPipe, buffer: *mut u8, len: usize, read: *mut usize) -> i32 {
    let result = unsafe { libc::read(fd, buffer.cast(), len) };
    if result < 0 {
        return errno();
    }
    unsafe { read.write(result as usize) };
    0
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    #[test]
    fn windows_pipe_distinguishes_pending_data_and_eof() {
        let (reader, writer) = pair().unwrap();
        let mut writer = File::from(writer);
        let mut buffer = [0; 8];
        configure(&reader).unwrap();
        assert_eq!(
            read_chunk(&reader, &mut buffer, false).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        writer.write_all(b"output").unwrap();
        drop(writer);
        let len = read_chunk(&reader, &mut buffer, false).unwrap();
        assert_eq!(&buffer[..len], b"output");
        assert_eq!(read_chunk(&reader, &mut buffer, true).unwrap(), 0);
    }
}
