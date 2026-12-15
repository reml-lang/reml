//! Borrowed terminal streams, native payloads, and file descriptor guards that restore echo.
use super::{
    dec_ref, reml_box_i64, reml_is_ctor_tag, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_string, runtime_string_from_abi,
};
use std::ffi::c_void;
#[derive(Clone, Copy)]
enum RuntimeStandardStream {
    Stdin,
    Stdout,
    Stderr,
}

fn runtime_standard_stream(value: *mut c_void) -> Option<RuntimeStandardStream> {
    [
        (0, RuntimeStandardStream::Stdin),
        (1, RuntimeStandardStream::Stdout),
        (2, RuntimeStandardStream::Stderr),
    ]
    .into_iter()
    .find_map(|(tag, stream)| unsafe { reml_is_ctor_tag(value, tag) }.then_some(stream))
}

fn runtime_box_terminal_error(operation: &str, message: &str, os_code: Option<i32>) -> *mut c_void {
    let operation = unsafe { runtime_box_string(operation) };
    let message = unsafe { runtime_box_string(message) };
    let os_code = os_code
        .map(|code| unsafe { reml_box_i64(i64::from(code)) })
        .unwrap_or(std::ptr::null_mut());
    let mut fields = [operation, message, os_code];
    let error = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(operation);
        dec_ref(message);
        if !os_code.is_null() {
            dec_ref(os_code);
        }
    }
    error
}

fn runtime_terminal_error(operation: &str, error: std::io::Error) -> *mut c_void {
    unsafe {
        reml_result_err_payload(runtime_box_terminal_error(
            operation,
            &error.to_string(),
            error.raw_os_error(),
        ))
    }
}

#[cfg(not(target_family = "wasm"))]
fn runtime_stream_is_terminal(stream: RuntimeStandardStream) -> bool {
    use std::io::IsTerminal;
    match stream {
        RuntimeStandardStream::Stdin => std::io::stdin().is_terminal(),
        RuntimeStandardStream::Stdout => std::io::stdout().is_terminal(),
        RuntimeStandardStream::Stderr => std::io::stderr().is_terminal(),
    }
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn runtime_terminal_dimensions(stream: RuntimeStandardStream) -> std::io::Result<(u64, u64)> {
    use std::os::fd::AsRawFd;
    let fd = match stream {
        RuntimeStandardStream::Stdin => std::io::stdin().as_raw_fd(),
        RuntimeStandardStream::Stdout => std::io::stdout().as_raw_fd(),
        RuntimeStandardStream::Stderr => std::io::stderr().as_raw_fd(),
    };
    let mut size = std::mem::MaybeUninit::<libc::winsize>::zeroed();
    if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, size.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let size = unsafe { size.assume_init() };
    Ok((u64::from(size.ws_row), u64::from(size.ws_col)))
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_terminal_is_terminal"]
pub extern "C" fn reml_runtime_system_terminal_is_terminal(stream: *mut c_void) -> bool {
    runtime_standard_stream(stream).is_some_and(runtime_stream_is_terminal)
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_terminal_size"]
pub extern "C" fn reml_runtime_system_terminal_size(stream: *mut c_void) -> *mut c_void {
    let Some(stream) = runtime_standard_stream(stream) else {
        return unsafe {
            reml_result_err_payload(runtime_box_terminal_error(
                "std.system.terminal.size",
                "invalid StandardStream",
                None,
            ))
        };
    };
    if !runtime_stream_is_terminal(stream) {
        return unsafe {
            reml_result_err_payload(runtime_box_terminal_error(
                "std.system.terminal.size",
                "stream is not attached to a terminal",
                None,
            ))
        };
    }
    #[cfg(unix)]
    let dimensions = runtime_terminal_dimensions(stream);
    #[cfg(not(unix))]
    let dimensions: std::io::Result<(u64, u64)> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "terminal size is unavailable on this target",
    ));
    match dimensions {
        Ok((rows, columns)) => boxed_terminal_size(rows, columns),
        Err(error) => runtime_terminal_error("std.system.terminal.size", error),
    }
}

#[cfg(all(not(target_family = "wasm"), unix))]
struct RuntimeTerminalEchoGuard {
    fd: std::os::fd::RawFd,
    original: libc::termios,
}

#[cfg(all(not(target_family = "wasm"), unix))]
impl Drop for RuntimeTerminalEchoGuard {
    fn drop(&mut self) {
        unsafe {
            libc::tcsetattr(self.fd, libc::TCSANOW, &self.original);
        }
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_terminal_read_secret"]
pub extern "C" fn reml_runtime_system_terminal_read_secret(
    prompt: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    #[cfg(not(unix))]
    {
        let _ = prompt;
        return unsafe {
            reml_result_err_payload(runtime_box_terminal_error(
                "std.system.terminal.read_secret",
                "secret input is unavailable on this target",
                None,
            ))
        };
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::fd::AsRawFd;
        let prompt = unsafe { runtime_string_from_abi(prompt) };
        let mut terminal = match open_secret_terminal() {
            Ok(terminal) => terminal,
            Err(error) => return error,
        };
        let fd = terminal.as_raw_fd();
        let _echo_guard = match hide_terminal_echo(fd) {
            Ok(guard) => guard,
            Err(error) => return error,
        };
        if let Err(error) = terminal
            .write_all(prompt.as_bytes())
            .and_then(|_| terminal.flush())
        {
            return runtime_terminal_error("std.system.terminal.read_secret", error);
        }
        let mut secret = match read_terminal_secret(&terminal) {
            Ok(secret) => secret,
            Err(error) => return error,
        };
        boxed_terminal_secret(&mut secret)
    }
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn open_secret_terminal() -> Result<std::fs::File, *mut c_void> {
    use std::io::IsTerminal;
    let terminal = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
    {
        Ok(terminal) => terminal,
        Err(error) => {
            return Err(runtime_terminal_error(
                "std.system.terminal.read_secret",
                error,
            ))
        }
    };
    if !terminal.is_terminal() {
        return Err(unsafe {
            reml_result_err_payload(runtime_box_terminal_error(
                "std.system.terminal.read_secret",
                "/dev/tty is not an interactive terminal",
                None,
            ))
        });
    }
    Ok(terminal)
}

fn boxed_terminal_size(rows: u64, columns: u64) -> *mut c_void {
    let rows = unsafe { reml_box_i64(i64::try_from(rows).unwrap_or(i64::MAX)) };
    let columns = unsafe { reml_box_i64(i64::try_from(columns).unwrap_or(i64::MAX)) };
    let mut fields = [rows, columns];
    let size = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(rows);
        dec_ref(columns);
        reml_result_ok_payload(size)
    }
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn hide_terminal_echo(fd: std::os::fd::RawFd) -> Result<RuntimeTerminalEchoGuard, *mut c_void> {
    let mut original = std::mem::MaybeUninit::<libc::termios>::uninit();
    if unsafe { libc::tcgetattr(fd, original.as_mut_ptr()) } != 0 {
        return Err(runtime_terminal_error(
            "std.system.terminal.read_secret",
            std::io::Error::last_os_error(),
        ));
    }
    let original = unsafe { original.assume_init() };
    let mut hidden = original;
    hidden.c_lflag &= !libc::ECHO;
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &hidden) } != 0 {
        return Err(runtime_terminal_error(
            "std.system.terminal.read_secret",
            std::io::Error::last_os_error(),
        ));
    }
    Ok(RuntimeTerminalEchoGuard { fd, original })
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn read_terminal_secret(terminal: &std::fs::File) -> Result<String, *mut c_void> {
    use std::io::BufRead;
    let reader = match terminal.try_clone() {
        Ok(reader) => reader,
        Err(error) => {
            return Err(runtime_terminal_error(
                "std.system.terminal.read_secret",
                error,
            ))
        }
    };
    let mut secret = String::new();
    if let Err(error) = std::io::BufReader::new(reader).read_line(&mut secret) {
        return Err(runtime_terminal_error(
            "std.system.terminal.read_secret",
            error,
        ));
    }
    Ok(secret)
}

#[cfg(all(not(target_family = "wasm"), unix))]
fn boxed_terminal_secret(secret: &mut String) -> *mut c_void {
    while matches!(secret.as_bytes().last(), Some(b'\n' | b'\r')) {
        secret.pop();
    }
    let value = unsafe { runtime_box_string(secret) };
    unsafe { secret.as_bytes_mut().fill(0) };
    unsafe { reml_result_ok_payload(value) }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod p50_system_process_fourth_runtime_tests {
    use super::*;
    use crate::RESULT_TAG_ERR;

    #[test]
    fn terminal_api_rejects_invalid_streams() {
        let invalid = unsafe { reml_box_i64(9) };
        assert!(!reml_runtime_system_terminal_is_terminal(invalid));
        let size = reml_runtime_system_terminal_size(invalid);
        assert!(unsafe { reml_is_ctor_tag(size, RESULT_TAG_ERR) });
        unsafe {
            dec_ref(size);
            dec_ref(invalid);
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod terminal_boundary_tests {
    use super::*;
    use crate::{
        config_string_from_value, p50_errors_record_fields, reml_get_type_tag, reml_unbox_i64,
        REML_TAG_RECORD,
    };
    #[test]
    fn terminal_error_preserves_operation_message_optional_os_code_and_ownership() {
        for code in [None, Some(-1), Some(0), Some(42)] {
            let value = runtime_box_terminal_error("op", "message", code);
            assert_eq!(unsafe { reml_get_type_tag(value) }, REML_TAG_RECORD);
            let fields = unsafe { p50_errors_record_fields(value, 3) }.unwrap();
            assert_eq!(
                unsafe { config_string_from_value(fields[0]) }
                    .unwrap()
                    .as_deref(),
                Some("op")
            );
            assert_eq!(
                unsafe { config_string_from_value(fields[1]) }
                    .unwrap()
                    .as_deref(),
                Some("message")
            );
            if let Some(code) = code {
                assert_eq!(unsafe { reml_unbox_i64(fields[2]) }, i64::from(code));
            } else {
                assert!(fields[2].is_null());
            }
            unsafe { dec_ref(value) };
        }
        assert!(runtime_standard_stream(std::ptr::null_mut()).is_none());
    }
    #[cfg(unix)]
    fn pseudo_terminal() -> (std::fs::File, std::fs::File) {
        use std::os::fd::FromRawFd;
        let (mut master, mut slave) = (-1, -1);
        assert_eq!(
            unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            },
            0,
            "{}",
            std::io::Error::last_os_error()
        );
        unsafe {
            (
                std::fs::File::from_raw_fd(master),
                std::fs::File::from_raw_fd(slave),
            )
        }
    }
    #[cfg(unix)]
    fn attributes(fd: std::os::fd::RawFd) -> libc::termios {
        let mut value = std::mem::MaybeUninit::uninit();
        assert_eq!(unsafe { libc::tcgetattr(fd, value.as_mut_ptr()) }, 0);
        unsafe { value.assume_init() }
    }
    #[cfg(unix)]
    #[test]
    fn echo_guard_restores_original_flags_after_an_early_error() {
        use std::os::fd::AsRawFd;
        let (_master, terminal) = pseudo_terminal();
        let fd = terminal.as_raw_fd();
        let mut initial = attributes(fd);
        initial.c_lflag |= libc::ECHO;
        assert_eq!(unsafe { libc::tcsetattr(fd, libc::TCSANOW, &initial) }, 0);
        fn fail_with_guard(fd: std::os::fd::RawFd, fail: bool) -> *mut c_void {
            let original = attributes(fd);
            let mut hidden = original;
            hidden.c_lflag &= !libc::ECHO;
            assert_eq!(unsafe { libc::tcsetattr(fd, libc::TCSANOW, &hidden) }, 0);
            let _guard = RuntimeTerminalEchoGuard { fd, original };
            assert_eq!(attributes(fd).c_lflag & libc::ECHO, 0);
            if fail {
                return runtime_terminal_error(
                    "op",
                    std::io::Error::from_raw_os_error(libc::EBADF),
                );
            }
            unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
        }
        let result = fail_with_guard(fd, true);
        assert_eq!(attributes(fd).c_lflag, initial.c_lflag);
        unsafe { dec_ref(result) };
    }
    #[cfg(unix)]
    #[test]
    fn read_secret_uses_a_guarded_duplicate_fd_and_clears_bytes_after_boxing() {
        use std::{io::Write, os::fd::AsRawFd};
        let (mut master, terminal) = pseudo_terminal();
        let fd = terminal.as_raw_fd();
        let initial = attributes(fd);
        let guard = hide_terminal_echo(fd).unwrap();
        assert_eq!(attributes(fd).c_lflag & libc::ECHO, 0);
        master.write_all(b"secret\n").unwrap();
        let mut secret = read_terminal_secret(&terminal).unwrap();
        secret.push_str("\r\n");
        let result = boxed_terminal_secret(&mut secret);
        assert!(secret.as_bytes().iter().all(|b| *b == 0));
        assert_eq!(attributes(fd).c_lflag & libc::ECHO, 0);
        let value = unsafe { crate::reml_adt_payload(result) };
        assert_eq!(
            unsafe { config_string_from_value(value) }
                .unwrap()
                .as_deref(),
            Some("secret")
        );
        unsafe { dec_ref(result) };
        drop(guard);
        assert_eq!(attributes(fd).c_lflag, initial.c_lflag);
        let file = tempfile::tempfile().unwrap();
        let Err(error) = hide_terminal_echo(file.as_raw_fd()) else {
            panic!("非terminalは拒否")
        };
        assert!(unsafe { reml_is_ctor_tag(error, crate::RESULT_TAG_ERR) });
        unsafe { dec_ref(error) };
    }
    #[test]
    fn terminal_size_preserves_row_column_order_and_clamps_to_int_max() {
        let result = boxed_terminal_size(u64::MAX, 0);
        let size = unsafe { crate::reml_adt_payload(result) };
        let fields = unsafe { p50_errors_record_fields(size, 2) }.unwrap();
        assert_eq!(unsafe { reml_unbox_i64(fields[0]) }, i64::MAX);
        assert_eq!(unsafe { reml_unbox_i64(fields[1]) }, 0);
        unsafe { dec_ref(result) };
    }
}
