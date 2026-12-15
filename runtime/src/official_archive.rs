//! Deterministic in-memory fixture provider for `reml-official-archive`.

use std::collections::HashSet;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path};

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_mut, with_abi_handle_ref,
    AbiHandleKind,
};

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod staging;
#[cfg(not(target_family = "wasm"))]
mod tar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Fixture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Identity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveLimits {
    pub max_entries: usize,
    pub max_total_bytes: usize,
    pub max_entry_bytes: usize,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_entries: 1024,
            max_total_bytes: 16 * 1024 * 1024,
            max_entry_bytes: 4 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub path: String,
    pub bytes: Vec<u8>,
    pub symlink_target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntryInfo {
    pub path: String,
    pub size: usize,
    pub is_symlink: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateOptions {
    pub deterministic: bool,
}

impl Default for CreateOptions {
    fn default() -> Self {
        Self {
            deterministic: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractPolicy {
    pub allow_symlinks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionReport {
    pub input_bytes: usize,
    pub output_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractReport {
    pub destination: String,
    pub entries: usize,
    pub total_bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveErrorKind {
    InvalidPath,
    DuplicatePath,
    SymlinkDenied,
    LimitExceeded,
    UnsupportedFormat,
    InvalidValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveError {
    pub code: &'static str,
    pub kind: ArchiveErrorKind,
}

impl ArchiveError {
    fn new(kind: ArchiveErrorKind) -> Self {
        let code = match kind {
            ArchiveErrorKind::InvalidPath => "official.archive.invalid_path",
            ArchiveErrorKind::DuplicatePath => "official.archive.duplicate_path",
            ArchiveErrorKind::SymlinkDenied => "official.archive.symlink_denied",
            ArchiveErrorKind::LimitExceeded => "official.archive.limit_exceeded",
            ArchiveErrorKind::UnsupportedFormat => "official.archive.unsupported_format",
            ArchiveErrorKind::InvalidValue => "official.archive.invalid_value",
        };
        Self { code, kind }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveReader {
    entries: Vec<ArchiveEntry>,
}

fn safe_relative_path(value: &str) -> bool {
    !value.is_empty()
        && !Path::new(value).is_absolute()
        && Path::new(value)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn validate_entries(entries: &[ArchiveEntry], limits: &ArchiveLimits) -> Result<(), ArchiveError> {
    if entries.len() > limits.max_entries {
        return Err(ArchiveError::new(ArchiveErrorKind::LimitExceeded));
    }
    let mut paths = HashSet::new();
    let mut total = 0usize;
    for entry in entries {
        if !safe_relative_path(&entry.path) {
            return Err(ArchiveError::new(ArchiveErrorKind::InvalidPath));
        }
        if !paths.insert(entry.path.as_str()) {
            return Err(ArchiveError::new(ArchiveErrorKind::DuplicatePath));
        }
        if entry.bytes.len() > limits.max_entry_bytes {
            return Err(ArchiveError::new(ArchiveErrorKind::LimitExceeded));
        }
        total = total
            .checked_add(entry.bytes.len())
            .ok_or_else(|| ArchiveError::new(ArchiveErrorKind::LimitExceeded))?;
        if total > limits.max_total_bytes {
            return Err(ArchiveError::new(ArchiveErrorKind::LimitExceeded));
        }
    }
    Ok(())
}

pub fn open_fixture(
    format: ArchiveFormat,
    entries: Vec<ArchiveEntry>,
    limits: &ArchiveLimits,
) -> Result<ArchiveReader, ArchiveError> {
    if format != ArchiveFormat::Fixture {
        return Err(ArchiveError::new(ArchiveErrorKind::UnsupportedFormat));
    }
    validate_entries(&entries, limits)?;
    Ok(ArchiveReader { entries })
}

pub fn entries(reader: &mut ArchiveReader) -> Vec<Result<ArchiveEntryInfo, ArchiveError>> {
    reader
        .entries
        .iter()
        .map(|entry| {
            Ok(ArchiveEntryInfo {
                path: entry.path.clone(),
                size: entry.bytes.len(),
                is_symlink: entry.symlink_target.is_some(),
            })
        })
        .collect()
}

pub fn extract_fixture(
    reader: &mut ArchiveReader,
    destination: &str,
    policy: ExtractPolicy,
) -> Result<ExtractReport, ArchiveError> {
    if destination.is_empty() {
        return Err(ArchiveError::new(ArchiveErrorKind::InvalidPath));
    }
    for entry in &reader.entries {
        if !safe_relative_path(&entry.path) {
            return Err(ArchiveError::new(ArchiveErrorKind::InvalidPath));
        }
        if entry.symlink_target.is_some() && !policy.allow_symlinks {
            return Err(ArchiveError::new(ArchiveErrorKind::SymlinkDenied));
        }
    }
    Ok(ExtractReport {
        destination: destination.into(),
        entries: reader.entries.len(),
        total_bytes: reader.entries.iter().map(|entry| entry.bytes.len()).sum(),
    })
}

pub fn transform(
    format: Compression,
    input: &[u8],
    output: &mut Vec<u8>,
    limits: &ArchiveLimits,
) -> Result<CompressionReport, ArchiveError> {
    if format != Compression::Identity {
        return Err(ArchiveError::new(ArchiveErrorKind::UnsupportedFormat));
    }
    if input.len() > limits.max_total_bytes {
        return Err(ArchiveError::new(ArchiveErrorKind::LimitExceeded));
    }
    output.extend_from_slice(input);
    Ok(CompressionReport {
        input_bytes: input.len(),
        output_bytes: input.len(),
    })
}

#[allow(dead_code)]
#[derive(Debug)]
enum AbiValue {
    Format(ArchiveFormat),
    Compression(Compression),
    Limits(ArchiveLimits),
    Entries(Vec<ArchiveEntry>),
    Reader(ArchiveReader),
    Bytes(Vec<u8>),
    Path(String),
    Policy(ExtractPolicy),
    CreateOptions(CreateOptions),
    Result(Result<Box<AbiValue>, ArchiveError>),
    EntryInfos(Vec<Result<ArchiveEntryInfo, ArchiveError>>),
    CompressionReport(CompressionReport),
    ExtractReport(ExtractReport),
    Unit,
}

fn abi_value(value: AbiValue) -> *mut c_void {
    into_abi_handle(AbiHandleKind::OfficialArchiveValue, value)
}

fn abi_result(value: Result<AbiValue, ArchiveError>) -> *mut c_void {
    abi_value(AbiValue::Result(value.map(Box::new)))
}

fn boundary_error() -> *mut c_void {
    abi_result(Err(ArchiveError::new(ArchiveErrorKind::InvalidValue)))
}

fn catch_abi(operation: impl FnOnce() -> *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| boundary_error())
}

unsafe fn borrow<R>(pointer: *mut c_void, operation: impl FnOnce(&AbiValue) -> R) -> Option<R> {
    unsafe { with_abi_handle_ref(pointer, AbiHandleKind::OfficialArchiveValue, operation).ok() }
}

unsafe fn borrow_mut<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&mut AbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_mut(pointer, AbiHandleKind::OfficialArchiveValue, operation).ok() }
}

unsafe fn take(pointer: *mut c_void) -> Option<AbiValue> {
    unsafe { take_abi_handle(pointer, AbiHandleKind::OfficialArchiveValue).ok() }
}

#[export_name = "reml_official_archive_open_v1"]
pub extern "C" fn archive_open_v1(
    format: *mut c_void,
    source: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(format) = borrow(format, |value| match value {
            AbiValue::Format(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(AbiValue::Entries(source)) = take(source) else {
            return boundary_error();
        };
        let Some(limits) = borrow(limits, |v| match v {
            AbiValue::Limits(v) => Some(v.clone()),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        abi_result(open_fixture(format, source, &limits).map(AbiValue::Reader))
    })
}

#[export_name = "reml_official_archive_close_v1"]
pub extern "C" fn archive_close_v1(reader: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        match take(reader) {
            Some(AbiValue::Reader(_)) => abi_result(Ok(AbiValue::Unit)),
            _ => boundary_error(),
        }
    })
}

#[export_name = "reml_official_archive_entries_v1"]
pub extern "C" fn archive_entries_v1(reader: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(infos) = borrow_mut(reader, |v| match v {
            AbiValue::Reader(v) => Some(entries(v)),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        abi_value(AbiValue::EntryInfos(infos))
    })
}

#[export_name = "reml_official_archive_extract_v1"]
pub extern "C" fn archive_extract_v1(
    reader: *mut c_void,
    destination: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(destination) = borrow(destination, |v| match v {
            AbiValue::Path(v) => Some(v.clone()),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(policy) = borrow(policy, |v| match v {
            AbiValue::Policy(v) => Some(*v),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(result) = borrow_mut(reader, |v| match v {
            AbiValue::Reader(v) => Some(extract_fixture(v, &destination, policy)),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        abi_result(result.map(AbiValue::ExtractReport))
    })
}

fn transform_v1(
    format: *mut c_void,
    input: *mut c_void,
    output: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(format) = borrow(format, |v| match v {
            AbiValue::Compression(v) => Some(*v),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(input) = borrow(input, |v| match v {
            AbiValue::Bytes(v) => Some(v.clone()),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(limits) = borrow(limits, |v| match v {
            AbiValue::Limits(v) => Some(v.clone()),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(result) = borrow_mut(output, |v| match v {
            AbiValue::Bytes(v) => Some(transform(format, &input, v, &limits)),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        abi_result(result.map(AbiValue::CompressionReport))
    })
}

#[export_name = "reml_official_archive_compress_v1"]
pub extern "C" fn archive_compress_v1(
    format: *mut c_void,
    input: *mut c_void,
    output: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    transform_v1(format, input, output, limits)
}

#[export_name = "reml_official_archive_decompress_v1"]
pub extern "C" fn archive_decompress_v1(
    format: *mut c_void,
    input: *mut c_void,
    output: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    transform_v1(format, input, output, limits)
}

#[export_name = "reml_official_archive_create_v1"]
pub extern "C" fn archive_create_v1(
    format: *mut c_void,
    output: *mut c_void,
    entries_ptr: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(ArchiveFormat::Fixture) = borrow(format, |value| match value {
            AbiValue::Format(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        let Some(AbiValue::Entries(entries)) = take(entries_ptr) else {
            return boundary_error();
        };
        let Some(options) = borrow(options, |v| match v {
            AbiValue::CreateOptions(v) => Some(*v),
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        if !options.deterministic {
            return abi_result(Err(ArchiveError::new(ArchiveErrorKind::InvalidValue)));
        }
        if let Err(error) = validate_entries(&entries, &ArchiveLimits::default()) {
            return abi_result(Err(error));
        }
        let Some(()) = borrow_mut(output, |v| match v {
            AbiValue::Bytes(bytes) => {
                for entry in entries {
                    bytes.extend_from_slice(entry.path.as_bytes());
                    bytes.push(0);
                    bytes.extend_from_slice(&entry.bytes);
                    bytes.push(0xff);
                }
                Some(())
            }
            _ => None,
        })
        .flatten() else {
            return boundary_error();
        };
        abi_result(Ok(AbiValue::Unit))
    })
}

#[export_name = "reml_official_archive_value_release_v1"]
pub extern "C" fn archive_value_release_v1(value: *mut c_void) -> bool {
    unsafe { release_abi_handle::<AbiValue>(value, AbiHandleKind::OfficialArchiveValue).is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, bytes: &[u8]) -> ArchiveEntry {
        ArchiveEntry {
            path: path.into(),
            bytes: bytes.into(),
            symlink_target: None,
        }
    }

    #[test]
    fn traversal_duplicate_and_limits_are_rejected() {
        let limits = ArchiveLimits::default();
        assert_eq!(
            open_fixture(
                ArchiveFormat::Fixture,
                vec![entry("../escape", b"x")],
                &limits
            )
            .unwrap_err()
            .kind,
            ArchiveErrorKind::InvalidPath
        );
        assert_eq!(
            open_fixture(
                ArchiveFormat::Fixture,
                vec![entry("a", b"x"), entry("a", b"y")],
                &limits
            )
            .unwrap_err()
            .kind,
            ArchiveErrorKind::DuplicatePath
        );
        let tiny = ArchiveLimits {
            max_entries: 1,
            max_total_bytes: 0,
            max_entry_bytes: 0,
        };
        assert_eq!(
            open_fixture(ArchiveFormat::Fixture, vec![entry("a", b"x")], &tiny)
                .unwrap_err()
                .kind,
            ArchiveErrorKind::LimitExceeded
        );
    }

    #[test]
    fn lifecycle_and_symlink_policy_are_deterministic() {
        let mut reader = open_fixture(
            ArchiveFormat::Fixture,
            vec![entry("a.txt", b"abc")],
            &ArchiveLimits::default(),
        )
        .unwrap();
        assert_eq!(entries(&mut reader)[0].as_ref().unwrap().size, 3);
        assert_eq!(
            extract_fixture(
                &mut reader,
                "fixture-output",
                ExtractPolicy {
                    allow_symlinks: false
                }
            )
            .unwrap()
            .entries,
            1
        );
        let handle = abi_value(AbiValue::Reader(reader));
        let first = archive_close_v1(handle);
        assert!(!first.is_null());
        let second = archive_close_v1(handle);
        let second_error = unsafe {
            borrow(second, |value| match value {
                AbiValue::Result(Err(error)) => Some(error.kind),
                _ => None,
            })
            .flatten()
        };
        assert_eq!(second_error, Some(ArchiveErrorKind::InvalidValue));
        assert!(archive_value_release_v1(first));
        assert!(archive_value_release_v1(second));
    }

    #[test]
    fn compression_and_symlink_failures_do_not_partially_write() {
        let mut output = b"prefix".to_vec();
        let tiny = ArchiveLimits {
            max_entries: 1,
            max_total_bytes: 1,
            max_entry_bytes: 1,
        };
        assert_eq!(
            transform(Compression::Identity, b"too large", &mut output, &tiny)
                .unwrap_err()
                .kind,
            ArchiveErrorKind::LimitExceeded
        );
        assert_eq!(output, b"prefix");

        let mut reader = open_fixture(
            ArchiveFormat::Fixture,
            vec![ArchiveEntry {
                path: "link".into(),
                bytes: Vec::new(),
                symlink_target: Some("target".into()),
            }],
            &ArchiveLimits::default(),
        )
        .unwrap();
        assert_eq!(
            extract_fixture(
                &mut reader,
                "fixture-output",
                ExtractPolicy {
                    allow_symlinks: false,
                },
            )
            .unwrap_err()
            .kind,
            ArchiveErrorKind::SymlinkDenied
        );
    }

    #[test]
    fn entries_result_can_be_dropped_before_reader_close() {
        let reader = abi_value(AbiValue::Reader(
            open_fixture(
                ArchiveFormat::Fixture,
                vec![entry("a.txt", b"abc")],
                &ArchiveLimits::default(),
            )
            .unwrap(),
        ));
        let infos = archive_entries_v1(reader);
        assert!(archive_value_release_v1(infos));
        let close = archive_close_v1(reader);
        assert!(archive_value_release_v1(close));
    }
}
