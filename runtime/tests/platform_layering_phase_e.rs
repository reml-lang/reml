use tempfile::tempdir;

use reml_runtime::platform::{
    mac::{cocoa, darwin},
    posix::{
        libc::LibCFile,
        process,
        signal::{self, PosixSignal},
    },
    windows::win32,
    PlatformErrorKind,
};

#[cfg(unix)]
#[test]
fn posix_process_spawn_wait_succeeds() {
    let mut child = process::spawn("/usr/bin/true", &[]).expect("spawn should succeed");
    let code = child.wait().expect("wait should succeed");
    assert_eq!(code, 0);
}

#[cfg(unix)]
#[test]
fn posix_signal_check_self_succeeds() {
    let pid = std::process::id();
    signal::send(pid, PosixSignal::Check).expect("signal check should succeed");
}

#[cfg(target_os = "macos")]
#[test]
fn mac_darwin_process_id_succeeds() {
    let pid = darwin::process_id().expect("darwin process_id should succeed");
    assert!(pid > 0);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_cocoa_nsstring_utf16_len_succeeds() {
    let value = "A🙂";
    let len = cocoa::nsstring_utf16_len(value).expect("nsstring length should succeed");
    assert_eq!(len, value.encode_utf16().count());
}

#[cfg(not(target_os = "windows"))]
#[test]
fn windows_kernel32_returns_unsupported_on_non_windows() {
    let err = win32::Kernel32File::open_read("missing-file")
        .expect_err("non-windows should return unsupported");
    assert_eq!(err.kind, PlatformErrorKind::Unsupported);
    assert_eq!(err.platform, "platform.windows");
    assert_eq!(err.api, "std.platform.windows.win32.kernel32.open_read");
    assert!(!err.message.is_empty());
}

#[cfg(unix)]
#[test]
fn platform_error_fields_are_populated() {
    let err = process::spawn("", &[]).expect_err("empty program should fail");
    assert_eq!(err.kind, PlatformErrorKind::InvalidInput);
    assert_eq!(err.platform, "platform.posix");
    assert_eq!(err.api, "std.platform.posix.process.spawn");
    assert!(err.code.is_none());
    assert!(!err.message.is_empty());
}

#[cfg(unix)]
#[test]
fn posix_libc_read_write_roundtrip() {
    let dir = tempdir().expect("tempdir should be created");
    let file_path = dir.path().join("platform-layering-phase-d.txt");
    let text = b"platform-posix-libc-roundtrip";

    let path = file_path.to_string_lossy();
    let mut writer =
        LibCFile::open_write(path.as_ref(), true).expect("open_write should succeed on unix");
    writer.write_all(text).expect("write_all should succeed");
    writer.close().expect("close should succeed");

    let mut reader = LibCFile::open_read(path.as_ref()).expect("open_read should succeed on unix");
    let mut buffer = vec![0_u8; text.len() + 8];
    let read = reader.read(&mut buffer).expect("read should succeed");
    reader.close().expect("close should succeed");

    assert_eq!(&buffer[..read], text);
}
