use std::{
    fs,
    io::{self, Cursor, Read, Write},
};

use tempfile::tempdir;

use reml_runtime::io::{
    copy, copy_runtime_bridge_paths, with_reader, with_writer, File, FileOptions, IoErrorKind,
};
use reml_runtime::path::{join as path_join, path as parse_path};
use reml_runtime::text::Str;

#[cfg(target_family = "unix")]
fn restore_owner_write_permission(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = fs::metadata(path)
        .expect("file metadata should exist")
        .permissions();
    permissions.set_mode(permissions.mode() | 0o200);
    fs::set_permissions(path, permissions).expect("owner write permission should be restored");
}

#[cfg(target_family = "windows")]
fn restore_owner_write_permission(path: &std::path::Path) {
    let mut permissions = fs::metadata(path)
        .expect("file metadata should exist")
        .permissions();
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).expect("write permission should be restored");
}

#[cfg(target_family = "unix")]
const METADATA_GOLDEN: &str = include_str!("golden/std_io/file_ops/metadata_basic_unix.json");
#[cfg(target_family = "windows")]
const METADATA_GOLDEN: &str = include_str!("golden/std_io/file_ops/metadata_basic_windows.json");

#[test]
fn file_create_write_metadata_remove() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("sample.txt");

    let options = FileOptions::new()
        .write(true)
        .append(false)
        .truncate(true)
        .create(true);
    let mut file = File::create(&path, options).expect("create file");
    file.write_all(b"hello world").expect("write data");
    file.sync().expect("sync(alias)");
    file.sync_data().expect("sync data");

    let metadata = file.metadata().expect("metadata");
    assert_eq!(metadata.size(), 11);
    assert!(!metadata.is_dir());

    let permissions = metadata.permissions();
    let actual = serde_json::json!({
        "size": metadata.size(),
        "is_dir": metadata.is_dir(),
        "readonly": metadata.is_readonly(),
        "permissions": {
            "has_unix_mode": permissions.unix_mode_value().is_some(),
            "has_windows_attributes": permissions.windows_attributes_value().is_some(),
        },
        "timestamps": {
            "modified_at_present": metadata.modified_at().is_some(),
        }
    });
    let expected: serde_json::Value =
        serde_json::from_str(METADATA_GOLDEN).expect("metadata golden JSON");
    assert_eq!(actual, expected);

    let mut reopen = File::open(&path).expect("open after create");
    let mut buffer = Vec::new();
    reopen
        .read_to_end(&mut buffer)
        .expect("read via std::io::Read");
    assert_eq!(buffer, b"hello world");

    File::remove(&path).expect("remove file");
    assert!(!path.exists());
}

#[test]
fn file_open_missing_returns_error_with_path() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("missing.txt");

    let error = File::open(&path).expect_err("open should fail");
    assert_eq!(error.kind(), IoErrorKind::NotFound);
    let recorded_path = error.path().expect("path metadata");
    assert_eq!(recorded_path, &path);
}

#[test]
fn file_close_is_idempotent_and_operations_fail_closed_after_close() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("closed.txt");
    let mut file = File::create(
        &path,
        FileOptions::new().write(true).create(true).truncate(true),
    )
    .expect("create file");
    file.write_all(b"before-close").expect("write before close");
    assert!(file.is_open());

    file.close().expect("first close");
    assert!(!file.is_open());
    file.close().expect("second close is idempotent");

    let sync_error = file.sync_all().expect_err("sync after close must fail");
    assert_eq!(sync_error.kind(), IoErrorKind::Closed);
    assert_eq!(sync_error.message(), "file handle is closed");
    let metadata_error = file
        .metadata()
        .expect_err("metadata through a closed handle must fail");
    assert_eq!(metadata_error.kind(), IoErrorKind::Closed);
    let write_error = file
        .write_all(b"after-close")
        .expect_err("write after close must fail");
    assert_eq!(write_error.kind(), io::ErrorKind::NotConnected);
    assert_eq!(
        fs::read(&path).expect("read closed output"),
        b"before-close"
    );
}

#[test]
fn file_create_accepts_pathbuf_from_runtime_path_helpers() {
    let dir = tempdir().expect("temp dir");
    let dir_text = dir.path().to_string_lossy().into_owned();
    let base = parse_path(Str::from(dir_text.as_str())).expect("tempdir path should parse");
    let file_path = path_join(&base, "from-std-path.txt").expect("join should succeed");

    let mut file = File::create(
        file_path.as_std_path(),
        FileOptions::new().create(true).write(true),
    )
    .expect("create file from runtime path facade PathBuf");
    file.write_all(b"ok").expect("write bytes");
    file.sync().expect("sync(alias)");

    let mut reopened = File::open(file_path.as_std_path()).expect("open created file");
    let mut buffer = Vec::new();
    reopened.read_to_end(&mut buffer).expect("read bytes");
    assert_eq!(buffer, b"ok");
}

#[test]
fn copy_bridge_supports_path_and_pathbuf_inputs() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("copy-src.txt");
    let dst = dir.path().join("copy-dst.txt");
    std::fs::write(&src, vec![b'x'; 32]).expect("write source fixture");

    let copied = with_reader(src.as_path(), |reader| {
        with_writer(dst.clone(), |writer| copy(reader, writer))
    })
    .expect("copy bridge should succeed");

    assert_eq!(copied, 32);
    let bytes = std::fs::read(&dst).expect("destination file should exist");
    assert_eq!(bytes, vec![b'x'; 32]);
}

#[test]
fn copy_bridge_matches_canonical_fixture_content_in_sandbox_output() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("input.txt");
    let dst = dir.path().join("output.txt");
    let expected = b"runtime_entry file copy fixture\n".to_vec();
    fs::write(&src, &expected).expect("canonical source fixture should be created");
    let copied = copy_runtime_bridge_paths(&src, &dst)
        .expect("canonical fixture copy bridge should succeed");

    assert_eq!(
        copied,
        expected.len() as u64,
        "copied bytes should match canonical input fixture size"
    );
    let actual = std::fs::read(&dst).expect("canonical destination file should exist");
    assert_eq!(
        actual, expected,
        "sandbox output should preserve canonical input fixture content"
    );
}

#[test]
fn copy_bridge_captures_destination_metadata_subset_for_canonical_fixture() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("input.txt");
    let dst = dir.path().join("output.txt");
    let expected = b"runtime_entry file copy fixture\n".to_vec();
    fs::write(&src, &expected).expect("canonical source fixture should be created");
    let copied = with_reader(src.as_path(), |reader| {
        with_writer(dst.clone(), |writer| copy(reader, writer))
    })
    .expect("canonical fixture copy bridge should succeed");
    let metadata = File::metadata_at(&dst).expect("metadata should exist for copied output");

    assert_eq!(copied, expected.len() as u64);
    assert_eq!(
        metadata.size(),
        expected.len() as u64,
        "destination metadata size should match canonical fixture size"
    );
    assert!(
        !metadata.is_dir(),
        "copied output metadata should identify a regular file"
    );
    assert!(
        metadata.modified_at().is_some(),
        "copied output metadata should expose modified timestamp presence"
    );
    assert!(
        !metadata.is_readonly(),
        "sandbox output should remain writable in the current fixture contract"
    );
}

#[test]
fn copy_runtime_bridge_preserves_binary_fixture_bytes_exactly() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("binary-input.bin");
    let dst = dir.path().join("binary-output.bin");
    let expected = vec![0x00, 0x01, 0x7f, 0x80, 0xfe, 0xff, b'R', b'e', b'm', b'l'];
    fs::write(&src, &expected).expect("binary source fixture should be created");
    let copied = copy_runtime_bridge_paths(&src, &dst).expect("binary bridge copy should succeed");
    let actual = fs::read(&dst).expect("binary destination should exist");

    assert_eq!(copied, expected.len() as u64);
    assert_eq!(actual, expected);
}

#[test]
fn copy_runtime_bridge_preserves_large_deterministic_fixture_across_multiple_chunks() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("large-input.bin");
    let dst = dir.path().join("large-output.bin");
    let expected = large_fixture_bytes();
    fs::write(&src, &expected).expect("large source fixture should be written");

    let copied = copy_runtime_bridge_paths(&src, &dst).expect("large bridge copy should succeed");
    let actual = fs::read(&dst).expect("large destination should exist");

    assert_eq!(expected.len(), 8 * 1024 * 1024 + 17);
    assert_eq!(copied, expected.len() as u64);
    assert_eq!(actual, expected);
}

#[test]
fn copy_runtime_bridge_preserves_readonly_subset_from_source_permissions() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("readonly-input.txt");
    let dst = dir.path().join("readonly-output.txt");
    fs::write(&src, b"readonly fixture").expect("source fixture should exist");

    let mut permissions = fs::metadata(&src)
        .expect("source metadata should exist")
        .permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&src, permissions).expect("source readonly permission should be applied");

    copy_runtime_bridge_paths(&src, &dst).expect("readonly bridge copy should succeed");

    let src_metadata = File::metadata_at(&src).expect("source metadata should exist");
    let dst_metadata = File::metadata_at(&dst).expect("destination metadata should exist");
    assert_eq!(dst_metadata.is_readonly(), src_metadata.is_readonly());

    restore_owner_write_permission(&src);
    restore_owner_write_permission(&dst);
}

#[cfg(target_family = "unix")]
#[test]
fn copy_runtime_bridge_preserves_unix_mode_subset_from_source_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("mode-input.txt");
    let dst = dir.path().join("mode-output.txt");
    fs::write(&src, b"mode fixture").expect("source fixture should exist");

    let mut permissions = fs::metadata(&src)
        .expect("source metadata should exist")
        .permissions();
    permissions.set_mode(0o640);
    fs::set_permissions(&src, permissions).expect("source mode should be applied");

    copy_runtime_bridge_paths(&src, &dst).expect("mode bridge copy should succeed");

    let src_mode = File::metadata_at(&src)
        .expect("source metadata should exist")
        .permissions()
        .unix_mode_value()
        .expect("unix mode should be present")
        & 0o777;
    let dst_mode = File::metadata_at(&dst)
        .expect("destination metadata should exist")
        .permissions()
        .unix_mode_value()
        .expect("unix mode should be present")
        & 0o777;
    assert_eq!(dst_mode, src_mode);
}

#[test]
fn copy_failure_preserves_helper_capability_and_progress_metadata() {
    let mut reader = Cursor::new(vec![b'a'; 80 * 1024]);
    let mut writer = FailAfterFirstChunk::default();

    let error = copy(&mut reader, &mut writer).expect_err("copy should fail on second chunk");
    let context = error.context().expect("copy error should carry IoContext");
    assert_eq!(context.operation(), "write");
    assert_eq!(context.helper(), Some("copy"));
    assert_eq!(context.capability(), Some("io.fs.write"));
    assert_eq!(context.bytes_processed(), Some(64 * 1024));
}

#[test]
fn copy_runtime_bridge_missing_source_uses_with_reader_diagnostic_contract() {
    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("missing.txt");
    let dst = dir.path().join("output.txt");

    let error =
        copy_runtime_bridge_paths(&src, &dst).expect_err("missing source should surface IoError");
    let context = error.context().expect("copy error should carry IoContext");

    assert_eq!(error.kind(), IoErrorKind::NotFound);
    assert_eq!(error.path(), Some(&src));
    assert_eq!(context.operation(), "with_reader");
    assert_eq!(context.helper(), Some("with_reader"));
    assert_eq!(context.capability(), Some("io.fs.read"));
    assert_eq!(context.bytes_processed(), None);
}

#[cfg(target_family = "unix")]
#[test]
fn copy_runtime_bridge_write_failure_uses_copy_owned_write_contract() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().expect("temp dir");
    let src = dir.path().join("input.txt");
    let protected_root = dir.path().join("protected-root");
    let dst = protected_root.join("output.txt");
    std::fs::write(&src, b"blocked").expect("write source fixture");
    std::fs::create_dir_all(&protected_root).expect("create protected root");
    let mut permissions = std::fs::metadata(&protected_root)
        .expect("metadata should exist")
        .permissions();
    permissions.set_mode(0o555);
    std::fs::set_permissions(&protected_root, permissions).expect("chmod protected root");

    let error = copy_runtime_bridge_paths(&src, &dst)
        .expect_err("unwritable destination should surface write error");
    let mut restore_permissions = std::fs::metadata(&protected_root)
        .expect("metadata should exist")
        .permissions();
    restore_permissions.set_mode(0o755);
    std::fs::set_permissions(&protected_root, restore_permissions)
        .expect("restore protected root permissions");
    let context = error.context().expect("copy error should carry IoContext");

    assert_eq!(error.kind(), IoErrorKind::PermissionDenied);
    assert_eq!(error.path(), Some(&dst));
    assert_eq!(context.operation(), "write");
    assert_eq!(context.helper(), Some("copy"));
    assert_eq!(context.capability(), Some("io.fs.write"));
    assert_eq!(context.bytes_processed(), None);
}

fn large_fixture_bytes() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 * 1024 * 1024 + 17);
    for index in 0..(8 * 1024 * 1024 + 17) {
        bytes.push(((index * 37 + 11) % 251) as u8);
    }
    bytes
}

#[cfg(target_family = "unix")]
#[test]
fn file_options_permissions_can_be_captured_unix() {
    use reml_runtime::io::FilePermissions;

    let options = FileOptions::new().permissions(FilePermissions::unix_mode(0o640));
    let snapshot = options
        .permissions_snapshot()
        .expect("permissions should be set");
    assert_eq!(snapshot.unix_mode_value(), Some(0o640));
    assert!(snapshot.windows_attributes_value().is_none());
}

#[test]
fn file_create_rejects_append_and_truncate_before_creating_a_file() {
    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("invalid-options.txt");
    let error = File::create(
        &path,
        FileOptions::new()
            .write(true)
            .create(true)
            .append(true)
            .truncate(true),
    )
    .expect_err("append and truncate must fail closed");

    assert_eq!(error.kind(), IoErrorKind::InvalidInput);
    assert_eq!(error.path(), Some(&path));
    assert!(!path.exists(), "validation must precede filesystem effects");
}

#[cfg(target_family = "unix")]
#[test]
fn file_create_rejects_out_of_range_unix_mode_before_creating_a_file() {
    use reml_runtime::io::FilePermissions;

    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("invalid-mode.txt");
    let error = File::create(
        &path,
        FileOptions::new()
            .write(true)
            .create(true)
            .permissions(FilePermissions::unix_mode(0o10000)),
    )
    .expect_err("file type bits must not be accepted as permissions");

    assert_eq!(error.kind(), IoErrorKind::InvalidInput);
    assert!(!path.exists(), "validation must precede filesystem effects");
}

#[cfg(target_family = "unix")]
#[test]
fn file_create_rejects_windows_attributes_on_unix_before_side_effects() {
    use reml_runtime::io::FilePermissions;

    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("wrong-platform-attributes.txt");
    let error = File::create(
        &path,
        FileOptions::new()
            .write(true)
            .create(true)
            .permissions(FilePermissions::windows_attributes(0x20)),
    )
    .expect_err("wrong-platform permission fields must not be ignored");

    assert_eq!(error.kind(), IoErrorKind::UnsupportedPlatform);
    assert!(!path.exists(), "validation must precede filesystem effects");
}

#[cfg(target_family = "unix")]
#[test]
fn file_metadata_exposes_only_unix_permission_bits() {
    use std::os::unix::fs::MetadataExt;

    let dir = tempdir().expect("temp dir");
    let path = dir.path().join("permission-snapshot.txt");
    fs::write(&path, b"permissions").expect("write fixture");

    let raw_mode = fs::metadata(&path).expect("raw metadata").mode();
    let public_mode = File::metadata_at(&path)
        .expect("runtime metadata")
        .permissions()
        .unix_mode_value()
        .expect("unix mode");

    assert_eq!(public_mode, raw_mode & 0o7777);
    assert_eq!(public_mode & !0o7777, 0, "file type bits must be absent");
}

#[cfg(target_family = "windows")]
#[test]
fn file_options_permissions_can_be_captured_windows() {
    use reml_runtime::io::FilePermissions;

    let options = FileOptions::new().permissions(FilePermissions::windows_attributes(0x20));
    let snapshot = options
        .permissions_snapshot()
        .expect("permissions should be set");
    assert_eq!(snapshot.windows_attributes_value(), Some(0x20));
    assert!(snapshot.unix_mode_value().is_none());
}

#[derive(Default)]
struct FailAfterFirstChunk {
    writes: usize,
}

impl Write for FailAfterFirstChunk {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writes += 1;
        if self.writes == 1 {
            Ok(buf.len())
        } else {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "forced copy failure on second chunk",
            ))
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
