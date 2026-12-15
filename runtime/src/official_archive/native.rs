use std::collections::HashSet;
use std::ffi::c_void;
use std::io::{self, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard};

use crate::launch_capability_abi::native_launch_grant;
use crate::native_value_access::p50_record_field;
use crate::stdlib::io::{read_chunk::NativeReader, rooted};
use crate::{
    dec_ref, inc_ref, reml_adt_new, reml_box_bool, reml_box_i64, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_is_ctor_tag, reml_result_err_payload,
    reml_result_ok_payload, reml_unbox_bool, reml_unbox_i64, runtime_box_string,
    runtime_owned_list, runtime_owned_record, REML_TAG_BOOL, REML_TAG_INT,
};

use super::tar::{sanitized, Failure, Kind, Limits, Progress, Scan};

type Value = *mut c_void;
type Result<T> = std::result::Result<T, Failure>;

unsafe extern "C" {
    fn reml_std_collections_list_iter(list: Value) -> Value;
}

struct Archive {
    source: Vec<u8>,
    limits: Limits,
}

enum ReaderState {
    Ready(Archive),
    Failed,
    Closed,
}

unsafe extern "C" fn release_reader(payload: Value) {
    drop(unsafe { Box::from_raw(payload.cast::<Mutex<ReaderState>>()) });
}

fn reader_state(value: &Value) -> Result<MutexGuard<'_, ReaderState>> {
    let payload = unsafe { reml_foreign_owner_payload_for(*value, release_reader as Value) };
    // 入口から戻るまでLLVM側がvalueの所有参照または借用を保持する。
    let state = unsafe { payload.cast::<Mutex<ReaderState>>().as_ref() }
        .ok_or_else(|| Failure::new(Kind::InvalidValue, "ArchiveReaderが無効です"))?;
    state
        .try_lock()
        .map_err(|_| Failure::new(Kind::InvalidValue, "ArchiveReaderは処理中です"))
}

fn read_limits(options: Value) -> Result<Limits> {
    let read = |index| {
        let invalid = || Failure::new(Kind::InvalidValue, "アーカイブの上限は正の整数で指定します");
        let value = p50_record_field(options, index, 6).ok_or_else(invalid)?;
        if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
            return Err(invalid());
        }
        let n = unsafe { reml_unbox_i64(value) } as u64;
        usize::try_from(n)
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(invalid)
    };
    Ok(Limits {
        max_entries: read(0)?,
        max_expansion_ratio: read(1)?,
        max_input_bytes: read(2)?,
        max_iterations: read(3)?,
        max_output_bytes: read(4)?,
        max_path_bytes: read(5)?,
    })
}

fn open(format: Value, mut input: NativeReader, options: Value) -> Result<Value> {
    if !unsafe { reml_is_ctor_tag(format, 0) } {
        return Err(Failure::new(
            Kind::UnsupportedFormat,
            "POSIX USTARを指定してください",
        ));
    }
    let limits = read_limits(options)?;
    input
        .read(&mut [])
        .map_err(|error| Failure::io(Kind::UnsupportedReader, error))?;
    let mut source = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let requested = (limits.max_input_bytes - source.len())
            .saturating_add(1)
            .min(buffer.len());
        let count = match input.read(&mut buffer[..requested]) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(Failure::io(Kind::IoFailure, error).at(
                    Progress {
                        input_bytes: source.len(),
                        ..Progress::default()
                    },
                    source.len(),
                    None,
                ));
            }
        };
        if count > limits.max_input_bytes - source.len() {
            return Err(Failure::limit("max_input_bytes").at(
                Progress {
                    input_bytes: source.len() + count,
                    ..Progress::default()
                },
                limits.max_input_bytes,
                None,
            ));
        }
        source.try_reserve(count).map_err(|_| {
            Failure::new(Kind::IoFailure, "アーカイブの入力バッファを確保できません")
        })?;
        source.extend_from_slice(&buffer[..count]);
    }
    let inner = Box::into_raw(Box::new(Mutex::new(ReaderState::Ready(Archive {
        source,
        limits,
    }))))
    .cast();
    let owner = unsafe { reml_foreign_owner_new(inner, release_reader as Value) };
    if owner.is_null() {
        unsafe { release_reader(inner) };
        Err(Failure::new(
            Kind::IoFailure,
            "ArchiveReaderを確保できません",
        ))
    } else {
        Ok(owner)
    }
}

#[export_name = "reml_official_archive_open_v2"]
pub extern "C" fn archive_open(format: Value, input: Value, limits: Value) -> Value {
    boundary(|| open(format, unsafe { NativeReader::adopt(input) }, limits))
}

#[export_name = "reml_official_archive_close_v2"]
pub extern "C" fn archive_close(reader: Value) -> Value {
    struct Owned(Value);
    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { dec_ref(self.0) };
        }
    }
    boundary(|| {
        let reader = Owned(reader);
        let mut state = reader_state(&reader.0)?;
        if matches!(*state, ReaderState::Closed) {
            return Err(terminal());
        }
        *state = ReaderState::Closed;
        Ok(null_mut())
    })
}

fn terminal() -> Failure {
    Failure::new(Kind::ReaderTerminal, "ArchiveReaderは終了済みです")
}

fn read_entry_info(reader: Value) -> Vec<Value> {
    let entries = || -> Result<Vec<Value>> {
        let state = reader_state(&reader)?;
        let ReaderState::Ready(archive) = &*state else {
            return Err(terminal());
        };
        let mut scan = Scan::new(&archive.source, archive.limits);
        let mut seen = HashSet::new();
        let mut reports = Vec::new();
        loop {
            let entry = match scan.next() {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(error) => {
                    reports.push(outcome(Err(error)));
                    break;
                }
            };
            if !seen.insert(entry.path.clone()) {
                reports.push(outcome(Err(Failure::new(
                    Kind::DuplicatePath,
                    "正規化後のアーカイブ内の名前が重複しています",
                )
                .at(scan.progress, entry.offset, entry.path.to_str()))));
                break;
            }
            scan.progress.checked_entries += 1;
            scan.progress.output_bytes += entry.contents.len();
            let report = unsafe {
                runtime_owned_record(vec![
                    reml_box_bool(u8::from(entry.directory)),
                    text(&entry.path.to_string_lossy()),
                    uint(entry.contents.len()),
                ])
            };
            reports.push(outcome(Ok(report)));
        }
        Ok(reports)
    };
    entries().unwrap_or_else(|error| vec![outcome(Err(error))])
}

#[export_name = "reml_official_archive_entries_v2"]
pub extern "C" fn archive_entries(reader: Value) -> Value {
    let values = catch_unwind(AssertUnwindSafe(|| read_entry_info(reader)))
        .unwrap_or_else(|_| vec![outcome(Err(boundary_failure()))]);
    unsafe {
        let list = runtime_owned_list(values);
        let iter = reml_std_collections_list_iter(list);
        dec_ref(list);
        iter
    }
}

fn before_read(kind: Kind, message: &'static str) -> Failure {
    let mut error = Failure::new(kind, message);
    error.reader_reusable = true;
    error
}

fn extract(reader: Value, destination: Value, policy: Value, launch: u64) -> Result<Value> {
    let mut state = reader_state(&reader)?;
    let ReaderState::Ready(archive) = &*state else {
        return Err(terminal());
    };
    if native_launch_grant(launch, "filesystem")
        .flatten()
        .is_none()
    {
        return Err(before_read(
            Kind::PermissionDenied,
            "展開にはfilesystemの許可が必要です",
        ));
    }
    if rooted::check_provider().is_err() {
        return Err(before_read(
            Kind::UnsupportedPlatform,
            "この実行環境はファイルへの展開を提供しません",
        ));
    }
    let policy = p50_record_field(policy, 0, 1)
        .filter(|value| !value.is_null() && unsafe { reml_get_type_tag(*value) } == REML_TAG_BOOL)
        .ok_or_else(|| before_read(Kind::InvalidValue, "ExtractPolicyが不正です"))?;
    if unsafe { reml_unbox_bool(policy) } {
        return Err(before_read(
            Kind::UnsupportedPolicy,
            "この提供元で展開できるのは通常ファイルとディレクトリです",
        ));
    }
    let path = unsafe { rooted::read_path(destination) }
        .map_err(|_| before_read(Kind::InvalidPath, "展開先のパスが不正です"))?;
    let result = extract_to(archive, Path::new(&path));
    match result {
        Ok(progress) => unsafe {
            inc_ref(destination);
            Ok(runtime_owned_record(vec![
                destination,
                uint(progress.checked_entries),
                uint(progress.input_bytes),
                uint(progress.output_bytes),
            ]))
        },
        Err(error) => {
            if !error.reader_reusable {
                *state = ReaderState::Failed;
            }
            Err(error)
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn extract_to(archive: &Archive, destination: &Path) -> Result<Progress> {
    let mut stage = super::staging::Stage::prepare(destination)?;
    let mut scan = Scan::new(&archive.source, archive.limits);
    let mut seen = HashSet::new();
    let result: Result<Progress> = (|| {
        while let Some(entry) = scan.next()? {
            let result = if seen.insert(entry.path.clone()) {
                stage.write(&entry, &mut scan.progress)
            } else {
                Err(Failure::new(
                    Kind::DuplicatePath,
                    "正規化後のアーカイブ内の名前が重複しています",
                ))
            };
            result.map_err(|error| error.at(scan.progress, entry.offset, entry.path.to_str()))?;
            scan.progress.checked_entries += 1;
        }
        stage
            .publish()
            .map_err(|error| error.at(scan.progress, scan.progress.input_bytes, None))?;
        Ok(scan.progress)
    })();
    result.map_err(|mut error| {
        error.cleanup = stage.cleanup().err();
        error
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn extract_to(_: &Archive, _: &Path) -> Result<Progress> {
    Err(before_read(
        Kind::UnsupportedPlatform,
        "この環境は上書きなしの原子的な公開を提供しません",
    ))
}

#[export_name = "reml_official_archive_extract_v2"]
pub extern "C" fn archive_extract(
    reader: Value,
    destination: Value,
    policy: Value,
    launch: u64,
) -> Value {
    boundary(|| extract(reader, destination, policy, launch))
}

#[export_name = "reml_official_archive_create_v2"]
pub extern "C" fn archive_create(_: Value, _: Value, entries: Value, _: Value) -> Value {
    // USTAR作成を提供しない環境でも、ABIで受け取ったiteratorの所有参照は解放する。
    unsafe { dec_ref(entries) };
    outcome(Err(Failure::new(
        Kind::UnsupportedFormat,
        "この提供元はUSTARの作成を提供しません",
    )))
}

fn boundary_failure() -> Failure {
    Failure::new(Kind::IoFailure, "アーカイブの処理を続行できません")
}

fn boundary(operation: impl FnOnce() -> Result<Value>) -> Value {
    outcome(catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| Err(boundary_failure())))
}

fn text(s: &str) -> Value {
    unsafe { runtime_box_string(s) }
}

fn uint(n: usize) -> Value {
    unsafe { reml_box_i64(n as i64) }
}

fn optional_text(s: Option<&str>) -> Value {
    s.map_or(null_mut(), text)
}

fn outcome(result: Result<Value>) -> Value {
    unsafe {
        match result {
            Ok(value) => reml_result_ok_payload(value),
            Err(error) => {
                let cleanup_error = error
                    .cleanup
                    .as_ref()
                    .map(|c| sanitized(&c.error.to_string(), 256));
                let remaining_path = error
                    .cleanup
                    .as_ref()
                    .map(|c| c.remaining_path.to_string_lossy());
                let record = runtime_owned_record(vec![
                    error.offset.map_or(null_mut(), uint),
                    uint(error.progress.checked_entries),
                    optional_text(cleanup_error.as_deref()),
                    text(error.kind.code()),
                    optional_text(error.entry.as_deref()),
                    uint(error.progress.input_bytes),
                    error
                        .io_code
                        .map_or(null_mut(), |code| reml_box_i64(i64::from(code))),
                    reml_adt_new(error.kind as i32, null_mut()),
                    optional_text(error.limit),
                    text(&sanitized(&error.message, 256)),
                    uint(error.progress.output_bytes),
                    reml_box_bool(u8::from(error.reader_reusable)),
                    optional_text(remaining_path.as_deref()),
                ]);
                reml_result_err_payload(record)
            }
        }
    }
}
