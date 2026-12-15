use tempfile::tempdir;

use reml_runtime::platform::{
    mac::cocoa, posix::libc::LibCFile, windows::win32, PlatformErrorKind,
};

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

#[test]
fn windows_stub_returns_unsupported() {
    let err = win32::stub().expect_err("phase d windows should remain stub");
    assert_eq!(err.kind, PlatformErrorKind::Unsupported);
}

#[test]
fn mac_stub_returns_unsupported() {
    let err = cocoa::stub().expect_err("phase d mac should remain stub");
    assert_eq!(err.kind, PlatformErrorKind::Unsupported);
}
