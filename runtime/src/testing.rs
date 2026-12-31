//! portable `std.testing` assertion / fixture provider.

use std::collections::{HashSet, VecDeque};
use std::convert::Infallible;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use once_cell::sync::Lazy;
use reml_contracts::testing::assertion::{
    equality_failure, AssertionDisplay, ASSERTION_FAILURE_CODE,
};

use crate::parse::ffi::reml_string_t;
use reml_contracts::testing::value_runner::{
    case_seed, generated_case_id, report_output_limit_extensions, valid_explicit_id, valid_name,
    AttemptOutcome, CaseExecution, CaseStatus, ReportAttempt, ReportCase, ReportFailure, RunPolicy,
    ValueReport, MAX_CASES as MAX_TEST_CASES, MAX_OUTPUT_BYTES, REPORT_OUTPUT_LIMIT_CODE,
    REPORT_OUTPUT_LIMIT_MESSAGE,
};

unsafe extern "C" {
    fn reml_closure_code_ptr(closure: *mut c_void) -> *mut c_void;
    fn reml_option_payload(option: *mut c_void) -> *mut c_void;
    fn reml_callback_call_isolated_v1(
        closure: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
        result: *mut *mut c_void,
    ) -> bool;
}

const MAX_CAPTURE_BYTES: usize = 16 * 1_048_576;
const MAX_NETWORK_ENDPOINTS: usize = 1_024;
const MAX_NETWORK_QUEUE: usize = 4_096;
const MAX_NETWORK_PAYLOAD_BYTES: usize = 1_048_576;
const FIXTURE_MAGIC: u64 = 0x5245_4D4C_5445_5354;
const TEST_CASE_MAGIC: u64 = 0x5245_4D4C_4341_5345;
const TEST_GROUP_MAGIC: u64 = 0x5245_4D4C_4752_4F55;
const FIXTURE_CLEANUP_CAUSE: &[u8] = b"testing.fixture.cleanup";
static LIVE_FIXTURES: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));
static LIVE_TEST_CASES: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));
static LIVE_TEST_GROUPS: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));
static ACTIVE_STDIO_CAPTURE: Lazy<Mutex<bool>> = Lazy::new(|| Mutex::new(false));
static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug)]
enum FailureCode {
    Assertion,
    InvalidInput,
    InvalidLimit,
    Callback,
    Fixture,
    Deadline,
    OutputLimit,
}

impl FailureCode {
    fn text(self) -> &'static str {
        match self {
            Self::Assertion => ASSERTION_FAILURE_CODE,
            Self::InvalidInput => "testing.invalid_input",
            Self::InvalidLimit => "testing.invalid_limit",
            Self::Callback => "testing.callback_failure",
            Self::Fixture => "testing.fixture_failure",
            Self::Deadline => "testing.deadline_exceeded",
            Self::OutputLimit => REPORT_OUTPUT_LIMIT_CODE,
        }
    }
}

#[derive(Clone, Debug)]
struct Failure(FailureCode, String);

#[derive(Clone, Debug, Eq, PartialEq)]
struct CapturedSnapshot {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdout_truncated: bool,
    stderr_truncated: bool,
}

#[cfg(unix)]
#[derive(Debug)]
struct CaptureState {
    saved_stdout: i32,
    saved_stderr: i32,
    stdout_file: *mut libc::FILE,
    stderr_file: *mut libc::FILE,
    stdout_limit: usize,
    stderr_limit: usize,
    finished: Option<Result<CapturedSnapshot, Failure>>,
}

#[cfg(not(unix))]
#[derive(Debug)]
struct CaptureState;

#[derive(Debug)]
struct ClockState {
    start_nanos: i64,
    current_nanos: AtomicI64,
}

#[derive(Debug)]
struct NetworkState {
    seed: u64,
    endpoint_limit: usize,
    queue_limit: usize,
    payload_limit: usize,
    packets: Mutex<VecDeque<(u64, Vec<u8>)>>,
}

#[derive(Debug)]
struct RandomState {
    state: AtomicU64,
}

#[derive(Debug)]
struct TempDirState {
    path: PathBuf,
}

#[derive(Debug)]
enum FixtureKind {
    Capture(CaptureState),
    Clock(ClockState),
    Network(NetworkState),
    Random(RandomState),
    TempDir(TempDirState),
}

#[derive(Debug)]
struct FixtureOwner {
    magic: u64,
    handle: AtomicUsize,
    kind: FixtureKind,
    deadline: *mut c_void,
    cleanup_started: bool,
}

impl FixtureOwner {
    fn cleanup(&mut self) -> Result<(), Failure> {
        if std::mem::replace(&mut self.cleanup_started, true) {
            return Ok(());
        }
        let handle = self.handle.swap(0, Ordering::AcqRel);
        if handle != 0 {
            LIVE_FIXTURES.lock().unwrap().remove(&handle);
        }
        match &mut self.kind {
            #[cfg(unix)]
            FixtureKind::Capture(capture) => {
                let result = unsafe { capture.finish() }.map(|_| ());
                *ACTIVE_STDIO_CAPTURE.lock().unwrap() = false;
                result
            }
            FixtureKind::TempDir(temp) => match std::fs::remove_dir_all(&temp.path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(Failure(
                    FailureCode::Fixture,
                    format!("failed to remove temporary directory: {error}"),
                )),
            },
            _ => Ok(()),
        }
    }
}

impl Drop for FixtureOwner {
    fn drop(&mut self) {
        let _ = self.cleanup();
        if !self.deadline.is_null() {
            unsafe { crate::dec_ref(self.deadline) };
        }
    }
}

#[derive(Debug)]
struct TestCaseOwner {
    magic: u64,
    handle: AtomicUsize,
    name: String,
    id: Option<String>,
    body: *mut c_void,
}

impl Drop for TestCaseOwner {
    fn drop(&mut self) {
        let handle = self.handle.load(Ordering::Acquire);
        if handle != 0 {
            LIVE_TEST_CASES.lock().unwrap().remove(&handle);
        }
        if !self.body.is_null() {
            unsafe { crate::dec_ref(self.body) };
        }
    }
}

#[derive(Debug)]
struct TestGroupOwner {
    magic: u64,
    handle: AtomicUsize,
    name: String,
    tests: *mut c_void,
}

impl Drop for TestGroupOwner {
    fn drop(&mut self) {
        let handle = self.handle.load(Ordering::Acquire);
        if handle != 0 {
            LIVE_TEST_GROUPS.lock().unwrap().remove(&handle);
        }
        if !self.tests.is_null() {
            unsafe { crate::dec_ref(self.tests) };
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ContextState {
    seed: u64,
    output_byte_limit: usize,
    deadline: *mut c_void,
}

#[derive(Clone, Copy, Debug)]
struct TestOptionsState {
    seed: u64,
    case_limit: usize,
    output_byte_limit: usize,
    deadline: *mut c_void,
}

#[cfg(unix)]
impl CaptureState {
    unsafe fn start(stdout_limit: usize, stderr_limit: usize) -> Result<Self, Failure> {
        unsafe { libc::fflush(std::ptr::null_mut()) };
        let stdout_file = unsafe { libc::tmpfile() };
        let stderr_file = unsafe { libc::tmpfile() };
        if stdout_file.is_null() || stderr_file.is_null() {
            if !stdout_file.is_null() {
                unsafe { libc::fclose(stdout_file) };
            }
            if !stderr_file.is_null() {
                unsafe { libc::fclose(stderr_file) };
            }
            return Err(Failure(
                FailureCode::Fixture,
                "failed to allocate stdio capture files".into(),
            ));
        }
        let saved_stdout = unsafe { libc::dup(libc::STDOUT_FILENO) };
        let saved_stderr = unsafe { libc::dup(libc::STDERR_FILENO) };
        if saved_stdout < 0 || saved_stderr < 0 {
            if saved_stdout >= 0 {
                unsafe { libc::close(saved_stdout) };
            }
            if saved_stderr >= 0 {
                unsafe { libc::close(saved_stderr) };
            }
            unsafe {
                libc::fclose(stdout_file);
                libc::fclose(stderr_file);
            }
            return Err(Failure(
                FailureCode::Fixture,
                "failed to duplicate stdio descriptors".into(),
            ));
        }
        let redirect_ok = unsafe {
            libc::dup2(libc::fileno(stdout_file), libc::STDOUT_FILENO) >= 0
                && libc::dup2(libc::fileno(stderr_file), libc::STDERR_FILENO) >= 0
        };
        if !redirect_ok {
            unsafe {
                libc::dup2(saved_stdout, libc::STDOUT_FILENO);
                libc::dup2(saved_stderr, libc::STDERR_FILENO);
                libc::close(saved_stdout);
                libc::close(saved_stderr);
                libc::fclose(stdout_file);
                libc::fclose(stderr_file);
            }
            return Err(Failure(
                FailureCode::Fixture,
                "failed to redirect stdio descriptors".into(),
            ));
        }
        Ok(Self {
            saved_stdout,
            saved_stderr,
            stdout_file,
            stderr_file,
            stdout_limit,
            stderr_limit,
            finished: None,
        })
    }

    unsafe fn read_bounded(
        file: *mut libc::FILE,
        limit: usize,
    ) -> Result<(Vec<u8>, bool), Failure> {
        if unsafe { libc::fflush(file) } != 0
            || unsafe { libc::fseek(file, 0, libc::SEEK_END) } != 0
        {
            return Err(Failure(
                FailureCode::Fixture,
                "failed to flush capture".into(),
            ));
        }
        let length = unsafe { libc::ftell(file) };
        if length < 0 || unsafe { libc::fseek(file, 0, libc::SEEK_SET) } != 0 {
            return Err(Failure(
                FailureCode::Fixture,
                "failed to seek capture".into(),
            ));
        }
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        let retained = length.min(limit);
        let mut bytes = vec![0_u8; retained];
        let read = if retained == 0 {
            0
        } else {
            unsafe { libc::fread(bytes.as_mut_ptr().cast(), 1, retained, file) }
        };
        bytes.truncate(read);
        Ok((bytes, length > limit))
    }

    unsafe fn finish(&mut self) -> Result<CapturedSnapshot, Failure> {
        if let Some(result) = &self.finished {
            return result.clone();
        }
        let result = unsafe { self.restore_and_read() };
        self.finished = Some(result.clone());
        result
    }

    unsafe fn restore_and_read(&mut self) -> Result<CapturedSnapshot, Failure> {
        unsafe { libc::fflush(std::ptr::null_mut()) };
        let stdout_restored = unsafe { libc::dup2(self.saved_stdout, libc::STDOUT_FILENO) >= 0 };
        let stderr_restored = unsafe { libc::dup2(self.saved_stderr, libc::STDERR_FILENO) >= 0 };
        unsafe {
            libc::close(self.saved_stdout);
            libc::close(self.saved_stderr);
        }
        self.saved_stdout = -1;
        self.saved_stderr = -1;
        let stdout = unsafe { Self::read_bounded(self.stdout_file, self.stdout_limit) };
        let stderr = unsafe { Self::read_bounded(self.stderr_file, self.stderr_limit) };
        unsafe {
            libc::fclose(self.stdout_file);
            libc::fclose(self.stderr_file);
        }
        self.stdout_file = std::ptr::null_mut();
        self.stderr_file = std::ptr::null_mut();
        if !stdout_restored || !stderr_restored {
            return Err(Failure(
                FailureCode::Fixture,
                "failed to restore stdio descriptors".into(),
            ));
        }
        let (stdout, stdout_truncated) = stdout?;
        let (stderr, stderr_truncated) = stderr?;
        Ok(CapturedSnapshot {
            stdout,
            stderr,
            stdout_truncated,
            stderr_truncated,
        })
    }
}

unsafe extern "C" fn release_fixture_payload(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<FixtureOwner>()) });
    }
}

fn fixture(kind: FixtureKind, deadline: *mut c_void) -> *mut c_void {
    if !deadline.is_null() {
        unsafe { crate::inc_ref(deadline) };
    }
    let payload = Box::into_raw(Box::new(FixtureOwner {
        magic: FIXTURE_MAGIC,
        handle: AtomicUsize::new(0),
        kind,
        deadline,
        cleanup_started: false,
    }));
    let handle = unsafe {
        crate::reml_foreign_owner_new(payload.cast(), release_fixture_payload as *mut c_void)
    };
    if handle.is_null() {
        unsafe { release_fixture_payload(payload.cast()) };
        return std::ptr::null_mut();
    }
    unsafe { (*payload).handle.store(handle as usize, Ordering::Release) };
    LIVE_FIXTURES.lock().unwrap().insert(handle as usize);
    handle
}

fn fixture_owner(value: *mut c_void) -> Option<&'static mut FixtureOwner> {
    if value.is_null() || !LIVE_FIXTURES.lock().unwrap().contains(&(value as usize)) {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) }.cast::<FixtureOwner>();
    if payload.is_null() || unsafe { (*payload).magic } != FIXTURE_MAGIC {
        return None;
    }
    Some(unsafe { &mut *payload })
}

unsafe extern "C" fn release_test_case_payload(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<TestCaseOwner>()) });
    }
}

unsafe extern "C" fn release_test_group_payload(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<TestGroupOwner>()) });
    }
}

fn test_case_owner(value: *mut c_void) -> Option<&'static TestCaseOwner> {
    if value.is_null() || !LIVE_TEST_CASES.lock().unwrap().contains(&(value as usize)) {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) }.cast::<TestCaseOwner>();
    if payload.is_null() || unsafe { (*payload).magic } != TEST_CASE_MAGIC {
        return None;
    }
    Some(unsafe { &*payload })
}

fn new_test_case(name: String, id: Option<String>, body: *mut c_void) -> *mut c_void {
    let payload = Box::into_raw(Box::new(TestCaseOwner {
        magic: TEST_CASE_MAGIC,
        handle: AtomicUsize::new(0),
        name,
        id,
        body,
    }));
    let handle = unsafe {
        crate::reml_foreign_owner_new(payload.cast(), release_test_case_payload as *mut c_void)
    };
    if handle.is_null() {
        unsafe { release_test_case_payload(payload.cast()) };
        return std::ptr::null_mut();
    }
    unsafe { (*payload).handle.store(handle as usize, Ordering::Release) };
    LIVE_TEST_CASES.lock().unwrap().insert(handle as usize);
    handle
}

fn new_test_group(name: String, tests: *mut c_void) -> *mut c_void {
    let payload = Box::into_raw(Box::new(TestGroupOwner {
        magic: TEST_GROUP_MAGIC,
        handle: AtomicUsize::new(0),
        name,
        tests,
    }));
    let handle = unsafe {
        crate::reml_foreign_owner_new(payload.cast(), release_test_group_payload as *mut c_void)
    };
    if handle.is_null() {
        unsafe { release_test_group_payload(payload.cast()) };
        return std::ptr::null_mut();
    }
    unsafe { (*payload).handle.store(handle as usize, Ordering::Release) };
    LIVE_TEST_GROUPS.lock().unwrap().insert(handle as usize);
    handle
}

fn test_group_owner(value: *mut c_void) -> Option<&'static mut TestGroupOwner> {
    if value.is_null() || !LIVE_TEST_GROUPS.lock().unwrap().contains(&(value as usize)) {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) }.cast::<TestGroupOwner>();
    if payload.is_null()
        || unsafe { (*payload).magic } != TEST_GROUP_MAGIC
        || !valid_name(unsafe { &(*payload).name })
    {
        return None;
    }
    Some(unsafe { &mut *payload })
}

unsafe fn failure_value(failure: Failure) -> *mut c_void {
    unsafe { failure_with_diagnostic(failure, std::ptr::null_mut()) }
}

unsafe fn failure_with_diagnostic(failure: Failure, diagnostic: *mut c_void) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string(failure.0.text()),
            crate::runtime_box_string(&failure.1),
            diagnostic,
        ])
    }
}

unsafe fn result_value(result: Result<*mut c_void, Failure>) -> *mut c_void {
    let (tag, payload) = match result {
        Ok(payload) => (crate::RESULT_TAG_OK, payload),
        Err(failure) => (crate::RESULT_TAG_ERR, unsafe { failure_value(failure) }),
    };
    let value = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    value
}

unsafe fn unit_result(result: Result<(), Failure>) -> *mut c_void {
    unsafe { result_value(result.map(|()| std::ptr::null_mut())) }
}

unsafe fn report_value(
    discovered: usize,
    passed: usize,
    failures: Vec<*mut c_void>,
    skips: Vec<*mut c_void>,
) -> *mut c_void {
    let failed = failures.len();
    let skipped = skips.len();
    let failures = unsafe { crate::runtime_owned_list(failures) };
    let skips = unsafe { crate::runtime_owned_list(skips) };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(discovered as i64),
            crate::reml_box_i64(passed as i64),
            crate::reml_box_i64(failed as i64),
            crate::reml_box_i64(skipped as i64),
            failures,
            skips,
        ])
    }
}

unsafe fn failure_report(failure: Failure) -> *mut c_void {
    unsafe { report_value(0, 0, vec![failure_value(failure)], Vec::new()) }
}

unsafe fn abi_string(value: reml_string_t) -> Option<String> {
    if value.length < 0 || (value.length > 0 && value.data.is_null()) {
        return None;
    }
    let bytes = if value.length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(value.data, value.length as usize) }
    };
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

unsafe fn context_state(context: *mut c_void) -> Result<ContextState, Failure> {
    let seed = crate::p50_record_field(context, 0, 3)
        .and_then(|value| unsafe {
            (crate::reml_get_type_tag(value) == crate::REML_TAG_INT)
                .then(|| crate::reml_unbox_i64(value))
        })
        .and_then(|value| u64::try_from(value).ok())
        .ok_or_else(|| Failure(FailureCode::InvalidInput, "invalid seed".into()))?;
    let output_byte_limit = crate::p50_record_field(context, 1, 3)
        .and_then(|value| unsafe {
            (crate::reml_get_type_tag(value) == crate::REML_TAG_INT)
                .then(|| crate::reml_unbox_i64(value))
        })
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value > 0 && *value <= MAX_CAPTURE_BYTES)
        .ok_or_else(|| {
            Failure(
                FailureCode::InvalidLimit,
                "invalid output_byte_limit".into(),
            )
        })?;
    let deadline = crate::p50_record_field(context, 2, 3)
        .ok_or_else(|| Failure(FailureCode::InvalidInput, "missing deadline".into()))?;
    check_fixture_deadline(deadline)?;
    Ok(ContextState {
        seed,
        output_byte_limit,
        deadline,
    })
}

fn check_fixture_deadline(deadline: *mut c_void) -> Result<(), Failure> {
    match crate::p50_deadline_gate(deadline) {
        crate::P50DeadlineGate::Open => Ok(()),
        crate::P50DeadlineGate::Expired => Err(Failure(
            FailureCode::Deadline,
            "test deadline expired".into(),
        )),
        crate::P50DeadlineGate::Invalid => Err(Failure(
            FailureCode::InvalidInput,
            "invalid deadline".into(),
        )),
    }
}

unsafe fn test_options_state(
    options: *mut c_void,
    accept_expired: bool,
) -> Result<TestOptionsState, Failure> {
    let integer = |index| {
        crate::p50_record_field(options, index, 4)
            .filter(|value| unsafe { crate::reml_get_type_tag(*value) } == crate::REML_TAG_INT)
            .map(|value| unsafe { crate::reml_unbox_i64(value) })
    };
    let seed = integer(0)
        .and_then(|value| u64::try_from(value).ok())
        .ok_or_else(|| Failure(FailureCode::InvalidInput, "invalid test seed".into()))?;
    let case_limit = integer(1)
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value > 0 && *value <= MAX_TEST_CASES)
        .ok_or_else(|| Failure(FailureCode::InvalidLimit, "invalid case_limit".into()))?;
    let output_byte_limit = integer(2)
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| (1..=MAX_OUTPUT_BYTES).contains(value))
        .ok_or_else(|| {
            Failure(
                FailureCode::InvalidLimit,
                "invalid output_byte_limit".into(),
            )
        })?;
    let deadline = crate::p50_record_field(options, 3, 4)
        .ok_or_else(|| Failure(FailureCode::InvalidInput, "missing test deadline".into()))?;
    match crate::p50_deadline_gate(deadline) {
        crate::P50DeadlineGate::Invalid => {
            return Err(Failure(
                FailureCode::InvalidInput,
                "invalid test deadline".into(),
            ));
        }
        crate::P50DeadlineGate::Expired if !accept_expired => {
            return Err(Failure(
                FailureCode::Deadline,
                "test deadline expired".into(),
            ));
        }
        _ => {}
    }
    Ok(TestOptionsState {
        seed,
        case_limit,
        output_byte_limit,
        deadline,
    })
}

unsafe fn equivalent(left: *mut c_void, right: *mut c_void, depth: usize) -> bool {
    if left == right {
        return left.is_null()
            || unsafe { crate::reml_get_type_tag(left) } != crate::REML_TAG_FLOAT
            || !unsafe { crate::reml_unbox_float(left) }.is_nan();
    }
    if left.is_null() || right.is_null() || depth > 64 {
        return false;
    }
    let left_tag = unsafe { crate::reml_get_type_tag(left) };
    if left_tag != unsafe { crate::reml_get_type_tag(right) } {
        return false;
    }
    match left_tag {
        crate::REML_TAG_INT => unsafe {
            crate::reml_unbox_i64(left) == crate::reml_unbox_i64(right)
        },
        crate::REML_TAG_FLOAT => unsafe {
            crate::reml_unbox_float(left) == crate::reml_unbox_float(right)
        },
        crate::REML_TAG_BOOL => unsafe {
            crate::reml_unbox_bool(left) == crate::reml_unbox_bool(right)
        },
        crate::REML_TAG_CHAR => unsafe {
            crate::reml_unbox_char(left) == crate::reml_unbox_char(right)
        },
        crate::REML_TAG_STRING => unsafe {
            crate::net_string_from_value(left) == crate::net_string_from_value(right)
        },
        crate::REML_TAG_ADT => {
            let left = unsafe { &*left.cast::<crate::RemlAdt>() };
            let right = unsafe { &*right.cast::<crate::RemlAdt>() };
            left.tag == right.tag && unsafe { equivalent(left.payload, right.payload, depth + 1) }
        }
        crate::REML_TAG_RECORD => {
            let left = unsafe { &*left.cast::<crate::RemlRecord>() };
            let right = unsafe { &*right.cast::<crate::RemlRecord>() };
            left.field_count == right.field_count
                && left.field_count >= 0
                && (0..left.field_count as usize).all(|index| unsafe {
                    equivalent(*left.values.add(index), *right.values.add(index), depth + 1)
                })
        }
        crate::REML_TAG_TUPLE => {
            let left = unsafe { &*left.cast::<crate::RemlTuple>() };
            let right = unsafe { &*right.cast::<crate::RemlTuple>() };
            left.len == right.len
                && left.len >= 0
                && (0..left.len as usize).all(|index| unsafe {
                    equivalent(*left.items.add(index), *right.items.add(index), depth + 1)
                })
        }
        _ => false,
    }
}

#[export_name = "reml_std_testing_assert_v1"]
pub extern "C" fn assert_v1(condition: bool, message: reml_string_t) -> *mut c_void {
    let result = if condition {
        Ok(())
    } else {
        let message = unsafe { abi_string(message) }
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "assertion failed".into());
        Err(Failure(FailureCode::Assertion, message))
    };
    unsafe { unit_result(result) }
}

#[export_name = "reml_std_testing_assert_equal_v1"]
pub extern "C" fn assert_equal_v1(actual: *mut c_void, expected: *mut c_void) -> *mut c_void {
    unsafe {
        if equivalent(actual, expected, 0) {
            return unit_result(Ok(()));
        }
        assertion_mismatch(assertion_display(actual), assertion_display(expected))
    }
}

#[no_mangle]
pub extern "C" fn reml_testing_assertion_mismatch_v1(
    actual: *mut c_void,
    expected: *mut c_void,
) -> *mut c_void {
    unsafe { assertion_mismatch(assertion_display(actual), assertion_display(expected)) }
}

unsafe fn assertion_mismatch(
    actual: Option<AssertionDisplay>,
    expected: Option<AssertionDisplay>,
) -> *mut c_void {
    let (message, extensions) = equality_failure(actual, expected);
    unsafe {
        let diagnostic = crate::runtime_build_guard_diagnostic_payload(
            &crate::prelude::ensure::GuardDiagnostic {
                code: ASSERTION_FAILURE_CODE,
                domain: "runtime",
                severity: crate::prelude::ensure::DiagnosticSeverity::Error,
                message: message.clone(),
                notes: Vec::new(),
                extensions,
                audit_metadata: serde_json::Map::new(),
            },
        );
        crate::reml_result_err_payload(failure_with_diagnostic(
            Failure(FailureCode::Assertion, message),
            diagnostic,
        ))
    }
}

unsafe fn assertion_display(value: *mut c_void) -> Option<AssertionDisplay> {
    if value.is_null() {
        return Some(AssertionDisplay::new("()"));
    }
    let text = match unsafe { crate::reml_get_type_tag(value) } {
        crate::REML_TAG_INT if unsafe { crate::reml_boxed_int_is_unsigned(value) } => {
            (unsafe { crate::reml_unbox_i64(value) } as u64).to_string()
        }
        crate::REML_TAG_INT => unsafe { crate::reml_unbox_i64(value) }.to_string(),
        crate::REML_TAG_FLOAT => format!("{:?}", unsafe { crate::reml_unbox_float(value) }),
        crate::REML_TAG_BOOL => unsafe { crate::reml_unbox_bool(value) }.to_string(),
        crate::REML_TAG_CHAR => format!(
            "{:?}",
            char::from_u32(unsafe { crate::reml_unbox_char(value) })?
        ),
        crate::REML_TAG_STRING => {
            let raw = unsafe { crate::reml_unbox_string(value) };
            let length = usize::try_from(raw.length).ok()?;
            let text = if length == 0 {
                ""
            } else if raw.data.is_null() {
                return None;
            } else {
                std::str::from_utf8(unsafe { std::slice::from_raw_parts(raw.data, length) }).ok()?
            };
            return Some(AssertionDisplay::new(text));
        }
        _ => return None,
    };
    Some(AssertionDisplay::new(&text))
}

#[export_name = "reml_std_testing_assert_error_v1"]
pub extern "C" fn assert_error_v1(result: *mut c_void) -> *mut c_void {
    let outcome = unsafe {
        if result.is_null() || crate::reml_get_type_tag(result) != crate::REML_TAG_ADT {
            Err(Failure(
                FailureCode::InvalidInput,
                "expected Result value".into(),
            ))
        } else {
            let adt = &*result.cast::<crate::RemlAdt>();
            if adt.tag == crate::RESULT_TAG_ERR {
                let payload = adt.payload;
                if !payload.is_null() {
                    crate::inc_ref(payload)
                };
                Ok(payload)
            } else {
                Err(Failure(
                    FailureCode::Assertion,
                    "expected Err, received Ok".into(),
                ))
            }
        }
    };
    if !result.is_null() {
        unsafe { crate::dec_ref(result) }
    };
    unsafe { result_value(outcome) }
}

#[export_name = "reml_std_testing_assert_match_v1"]
pub extern "C" fn assert_match_v1(value: *mut c_void, pattern: *mut c_void) -> *mut c_void {
    let outcome = catch_unwind(AssertUnwindSafe(|| unsafe {
        if pattern.is_null() {
            return Err(Failure(FailureCode::InvalidInput, "null pattern".into()));
        }
        let mut args = [value];
        let mut matched = std::ptr::null_mut();
        if !reml_callback_call_isolated_v1(pattern, 1, args.as_mut_ptr(), &mut matched) {
            return Err(Failure(
                FailureCode::Callback,
                "pattern callback panicked".into(),
            ));
        }
        if matched.is_null() || crate::reml_get_type_tag(matched) != crate::REML_TAG_BOOL {
            if !matched.is_null() {
                crate::dec_ref(matched)
            };
            return Err(Failure(
                FailureCode::Callback,
                "pattern did not return Bool".into(),
            ));
        }
        let success = crate::reml_unbox_bool(matched);
        crate::dec_ref(matched);
        success
            .then_some(())
            .ok_or_else(|| Failure(FailureCode::Assertion, "pattern did not match".into()))
    }))
    .unwrap_or_else(|_| {
        Err(Failure(
            FailureCode::Callback,
            "pattern callback panicked".into(),
        ))
    });
    unsafe { unit_result(outcome) }
}

#[export_name = "reml_std_testing_fixture_capture_stdio_v1"]
pub extern "C" fn capture_stdio_v1(context: *mut c_void, limits: *mut c_void) -> *mut c_void {
    let outcome = unsafe { context_state(context) }.and_then(|context| {
        let read_limit = |index| unsafe {
            crate::p50_record_field(limits, index, 2)
                .filter(|value| crate::reml_get_type_tag(*value) == crate::REML_TAG_INT)
                .map(|value| crate::reml_unbox_i64(value))
                .and_then(|value| usize::try_from(value).ok())
                .filter(|value| *value > 0 && *value <= MAX_CAPTURE_BYTES)
        };
        let stdout_limit = read_limit(0)
            .ok_or_else(|| Failure(FailureCode::InvalidLimit, "invalid stdout limit".into()))?
            .min(context.output_byte_limit);
        let stderr_limit = read_limit(1)
            .ok_or_else(|| Failure(FailureCode::InvalidLimit, "invalid stderr limit".into()))?
            .min(context.output_byte_limit);
        let mut active = ACTIVE_STDIO_CAPTURE.lock().unwrap();
        if *active {
            return Err(Failure(
                FailureCode::Fixture,
                "stdio capture already active".into(),
            ));
        }
        *active = true;
        #[cfg(unix)]
        let capture = unsafe { CaptureState::start(stdout_limit, stderr_limit) };
        #[cfg(not(unix))]
        let capture: Result<CaptureState, Failure> = Err(Failure(
            FailureCode::Fixture,
            "stdio capture is unsupported on this target".into(),
        ));
        let capture = match capture {
            Ok(capture) => capture,
            Err(failure) => {
                *active = false;
                return Err(failure);
            }
        };
        drop(active);
        let fixture = fixture(FixtureKind::Capture(capture), context.deadline);
        if fixture.is_null() {
            Err(Failure(
                FailureCode::Fixture,
                "failed to allocate fixture".into(),
            ))
        } else {
            Ok(fixture)
        }
    });
    unsafe { result_value(outcome) }
}

#[export_name = "reml_std_testing_fixture_cleanup_v1"]
pub extern "C" fn cleanup_v1(fixture: *mut c_void) -> *mut c_void {
    unsafe { unit_result(consume_fixture(fixture)) }
}

fn consume_fixture(fixture: *mut c_void) -> Result<(), Failure> {
    let owner = fixture_owner(fixture)
        .ok_or_else(|| Failure(FailureCode::Fixture, "stale or foreign fixture".into()))?;
    let result = owner.cleanup();
    unsafe { crate::dec_ref(fixture) };
    result
}

#[export_name = "reml_std_testing_fixture_fake_clock_v1"]
pub extern "C" fn fake_clock_v1(context: *mut c_void, start: *mut c_void) -> *mut c_void {
    let Ok(context) = (unsafe { context_state(context) }) else {
        return std::ptr::null_mut();
    };
    let Ok(start) = (unsafe { crate::time::carrier::instant_from_record(start) }) else {
        return std::ptr::null_mut();
    };
    let Ok(start_nanos) = i64::try_from(start.total_nanoseconds()) else {
        return std::ptr::null_mut();
    };
    fixture(
        FixtureKind::Clock(ClockState {
            start_nanos,
            current_nanos: AtomicI64::new(start_nanos),
        }),
        context.deadline,
    )
}

#[export_name = "reml_std_testing_fixture_fake_network_v1"]
pub extern "C" fn fake_network_v1(context: *mut c_void) -> *mut c_void {
    let Ok(context) = (unsafe { context_state(context) }) else {
        return std::ptr::null_mut();
    };
    fixture(
        FixtureKind::Network(NetworkState {
            seed: context.seed,
            endpoint_limit: MAX_NETWORK_ENDPOINTS,
            queue_limit: MAX_NETWORK_QUEUE,
            payload_limit: MAX_NETWORK_PAYLOAD_BYTES.min(context.output_byte_limit),
            packets: Mutex::new(VecDeque::new()),
        }),
        context.deadline,
    )
}

#[export_name = "reml_std_testing_fixture_seeded_random_v1"]
pub extern "C" fn seeded_random_v1(context: *mut c_void, seed: u64) -> *mut c_void {
    let Ok(context) = (unsafe { context_state(context) }) else {
        return std::ptr::null_mut();
    };
    fixture(
        FixtureKind::Random(RandomState {
            state: AtomicU64::new(seed),
        }),
        context.deadline,
    )
}

#[export_name = "reml_std_testing_fixture_temp_dir_v1"]
pub extern "C" fn temp_dir_v1(context: *mut c_void) -> *mut c_void {
    let outcome = unsafe { context_state(context) }.and_then(|state| {
        let counter = TEMP_DIR_COUNTER.fetch_add(1, Ordering::AcqRel);
        let name = format!(
            "reml-testing-{}-{:016x}-{:016x}",
            std::process::id(),
            state.seed,
            counter
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).map_err(|error| {
            Failure(
                FailureCode::Fixture,
                format!("failed to create temporary directory: {error}"),
            )
        })?;
        let value = fixture(FixtureKind::TempDir(TempDirState { path }), state.deadline);
        if value.is_null() {
            Err(Failure(
                FailureCode::Fixture,
                "failed to allocate temporary directory fixture".into(),
            ))
        } else {
            Ok(value)
        }
    });
    unsafe { result_value(outcome) }
}

#[export_name = "reml_std_testing_fixture_use_v1"]
pub extern "C" fn use_v1(fixture: *mut c_void, run: *mut c_void) -> *mut c_void {
    let Some(owner) = fixture_owner(fixture) else {
        return unsafe {
            result_value(Err(Failure(
                FailureCode::InvalidInput,
                "invalid fixture".into(),
            )))
        };
    };
    let outcome = unsafe { invoke_fixture_callback(fixture, run, owner.deadline) };
    if fixture_owner(fixture).is_none() {
        if let Ok(result) = outcome {
            unsafe { crate::dec_ref(result) };
        }
        return unsafe {
            result_value(Err(Failure(
                FailureCode::Callback,
                "fixture callback consumed its borrow".into(),
            )))
        };
    }
    let result = outcome.unwrap_or_else(|failure| unsafe { result_value(Err(failure)) });
    match consume_fixture(fixture) {
        Ok(()) => result,
        Err(cleanup) => unsafe {
            if crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) {
                combine_fixture_failures(result, cleanup)
            } else {
                crate::dec_ref(result);
                result_value(Err(cleanup))
            }
        },
    }
}

unsafe fn invoke_fixture_callback(
    fixture: *mut c_void,
    run: *mut c_void,
    deadline: *mut c_void,
) -> Result<*mut c_void, Failure> {
    check_fixture_deadline(deadline)?;
    if run.is_null()
        || unsafe { crate::reml_get_type_tag(run) } != crate::REML_TAG_CLOSURE
        || unsafe { reml_closure_code_ptr(run) }.is_null()
    {
        return Err(Failure(
            FailureCode::InvalidInput,
            "invalid fixture callback".into(),
        ));
    }
    let mut arguments = [fixture];
    let mut result = std::ptr::null_mut();
    if !unsafe { reml_callback_call_isolated_v1(run, 1, arguments.as_mut_ptr(), &mut result) } {
        return Err(Failure(
            FailureCode::Callback,
            "fixture callback panicked".into(),
        ));
    }
    if unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) } {
        if let Err(failure) = check_fixture_deadline(deadline) {
            unsafe { crate::dec_ref(result) };
            return Err(failure);
        }
        return Ok(result);
    }
    if unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) }
        && crate::p50_record_field(unsafe { crate::reml_adt_payload(result) }, 2, 3).is_some()
    {
        return Ok(result);
    }
    if !result.is_null() {
        unsafe { crate::dec_ref(result) };
    }
    Err(Failure(
        FailureCode::Callback,
        "fixture callback returned an invalid result".into(),
    ))
}

unsafe fn combine_fixture_failures(primary: *mut c_void, cleanup: Failure) -> *mut c_void {
    let failure = unsafe { crate::reml_adt_payload(primary) };
    let Some(mut fields) = (unsafe { crate::p50_errors_record_fields(failure, 3) }) else {
        unsafe { crate::dec_ref(primary) };
        return unsafe { result_value(Err(cleanup)) };
    };
    let existing = fields[2];
    let diagnostic = if crate::p50_record_field(
        existing,
        19,
        crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
    )
    .is_some()
    {
        unsafe { crate::inc_ref(existing) };
        existing
    } else {
        unsafe {
            crate::runtime_build_guard_diagnostic_payload(
                &crate::prelude::ensure::GuardDiagnostic {
                    code: FailureCode::Callback.text(),
                    domain: "runtime",
                    severity: crate::prelude::ensure::DiagnosticSeverity::Error,
                    message: crate::net_string_from_value(fields[1])
                        .unwrap_or_else(|| "fixture callback failed".into()),
                    notes: Vec::new(),
                    extensions: serde_json::Map::new(),
                    audit_metadata: serde_json::Map::new(),
                },
            )
        }
    };
    let cause = crate::runtime_json_value(crate::data::json::Json::from_serde(serde_json::json!({
        "code": cleanup.0.text(),
        "message": cleanup.1,
    })));
    let key = reml_string_t {
        data: FIXTURE_CLEANUP_CAUSE.as_ptr(),
        length: FIXTURE_CLEANUP_CAUSE.len() as i64,
    };
    unsafe {
        let diagnostic = crate::reml_std_errors_diagnostic_with_context_v1(diagnostic, key, cause);
        crate::dec_ref(cause);
        // The native Option<Diagnostic> carrier is a nullable diagnostic pointer.
        fields[2] = diagnostic;
        let merged = crate::reml_record_from(fields.len() as i64, fields.as_mut_ptr());
        crate::dec_ref(diagnostic);
        crate::dec_ref(primary);
        crate::reml_result_err_payload(merged)
    }
}

#[export_name = "reml_std_testing_test_v1"]
pub extern "C" fn test_v1(name: reml_string_t, body: *mut c_void) -> *mut c_void {
    test_case_from_abi(name, Ok(None), body)
}

#[export_name = "reml_std_testing_test_with_id_v1"]
pub extern "C" fn test_with_id_v1(
    id: reml_string_t,
    name: reml_string_t,
    body: *mut c_void,
) -> *mut c_void {
    let id = unsafe { abi_string(id) }.filter(|id| valid_explicit_id(id));
    test_case_from_abi(name, id.map(Some).ok_or(()), body)
}

fn test_case_from_abi(
    name: reml_string_t,
    id: Result<Option<String>, ()>,
    body: *mut c_void,
) -> *mut c_void {
    let valid_body = !body.is_null()
        && unsafe { crate::reml_get_type_tag(body) } == crate::REML_TAG_CLOSURE
        && !unsafe { reml_closure_code_ptr(body) }.is_null();
    let Some((name, id)) = (unsafe { abi_string(name) })
        .filter(|name| valid_body && valid_name(name))
        .zip(id.ok())
    else {
        if !body.is_null() {
            unsafe { crate::dec_ref(body) };
        }
        return std::ptr::null_mut();
    };
    new_test_case(name, id, body)
}

#[export_name = "reml_std_testing_group_v1"]
pub extern "C" fn group_v1(name: reml_string_t, tests: *mut c_void) -> *mut c_void {
    let valid = (unsafe { abi_string(name) })
        .filter(|name| valid_name(name))
        .and_then(|name| {
            (!tests.is_null() && unsafe { crate::reml_get_type_tag(tests) } == crate::REML_TAG_LIST)
                .then_some(name)
        });
    let Some(name) = valid else {
        if !tests.is_null() {
            unsafe { crate::dec_ref(tests) };
        }
        return std::ptr::null_mut();
    };
    let items = unsafe { crate::runtime_collect_ptr_list(tests) };
    if items.len() > MAX_TEST_CASES || items.iter().any(|item| test_case_owner(*item).is_none()) {
        unsafe { crate::dec_ref(tests) };
        return std::ptr::null_mut();
    }
    new_test_group(name, tests)
}

#[export_name = "reml_std_testing_skip_v1"]
pub extern "C" fn skip_v1(reason: reml_string_t) -> *mut c_void {
    let reason = unsafe { abi_string(reason) }
        .filter(|reason| valid_name(reason))
        .unwrap_or_else(|| "invalid skip reason".into());
    unsafe {
        let skip = crate::runtime_owned_record(vec![crate::runtime_box_string(&reason)]);
        let result = crate::reml_adt_new(crate::RESULT_TAG_ERR, skip);
        crate::dec_ref(skip);
        result
    }
}

type NativeAttempt = AttemptOutcome<*mut c_void, *mut c_void>;

unsafe fn execute_case(
    case: &TestCaseOwner,
    options: TestOptionsState,
    index: usize,
) -> Option<NativeAttempt> {
    if !matches!(
        crate::p50_deadline_gate(options.deadline),
        crate::P50DeadlineGate::Open
    ) {
        return None;
    }
    unsafe { crate::inc_ref(options.deadline) };
    let context = unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(case_seed(options.seed, index) as i64),
            crate::reml_box_i64(options.output_byte_limit as i64),
            options.deadline,
        ])
    };
    let mut arguments = [context];
    let mut result = std::ptr::null_mut();
    let completed = unsafe {
        reml_callback_call_isolated_v1(case.body, 1, arguments.as_mut_ptr(), &mut result)
    };
    unsafe { crate::dec_ref(context) };
    if !completed {
        return Some(AttemptOutcome::Failed(unsafe {
            failure_value(Failure(
                FailureCode::Callback,
                format!("test '{}' panicked", case.name),
            ))
        }));
    }
    if result.is_null() || unsafe { crate::reml_get_type_tag(result) } != crate::REML_TAG_ADT {
        if !result.is_null() {
            unsafe { crate::dec_ref(result) };
        }
        return Some(AttemptOutcome::Failed(unsafe {
            failure_value(Failure(
                FailureCode::Callback,
                format!("test '{}' returned an invalid result", case.name),
            ))
        }));
    }
    let adt = unsafe { &*result.cast::<crate::RemlAdt>() };
    let outcome = if adt.tag == crate::RESULT_TAG_OK {
        if case.id.is_some() && !adt.payload.is_null() {
            let reason = crate::p50_record_field(adt.payload, 0, 1)
                .and_then(|value| unsafe { crate::net_string_from_value(value) });
            if reason.is_some_and(|reason| valid_name(&reason)) {
                unsafe { crate::inc_ref(adt.payload) };
                AttemptOutcome::Skipped(adt.payload)
            } else {
                AttemptOutcome::Failed(unsafe {
                    failure_value(Failure(
                        FailureCode::InvalidInput,
                        "invalid skip reason".into(),
                    ))
                })
            }
        } else {
            AttemptOutcome::Passed
        }
    } else if adt.tag == crate::RESULT_TAG_ERR && !adt.payload.is_null() {
        let payload = adt.payload;
        let field_count = if unsafe { crate::reml_get_type_tag(payload) } == crate::REML_TAG_RECORD
        {
            unsafe { (*payload.cast::<crate::RemlRecord>()).field_count }
        } else {
            0
        };
        match field_count {
            1 => {
                unsafe { crate::inc_ref(payload) };
                AttemptOutcome::Skipped(payload)
            }
            3 => {
                unsafe { crate::inc_ref(payload) };
                AttemptOutcome::Failed(payload)
            }
            _ => AttemptOutcome::Failed(unsafe {
                failure_value(Failure(
                    FailureCode::Callback,
                    format!("test '{}' returned an invalid failure", case.name),
                ))
            }),
        }
    } else {
        AttemptOutcome::Failed(unsafe {
            failure_value(Failure(
                FailureCode::Callback,
                format!("test '{}' returned an invalid Result tag", case.name),
            ))
        })
    };
    unsafe { crate::dec_ref(result) };
    Some(outcome)
}

#[export_name = "reml_std_testing_run_v1"]
pub extern "C" fn run_v1(tests: *mut c_void, options: *mut c_void) -> *mut c_void {
    let options = unsafe { test_options_state(options, false) };
    let items = if tests.is_null() {
        Vec::new()
    } else if unsafe { crate::reml_get_type_tag(tests) } == crate::REML_TAG_LIST {
        unsafe { crate::runtime_collect_ptr_list(tests) }
    } else {
        Vec::new()
    };
    let outcome = match options {
        Err(failure) => unsafe { failure_report(failure) },
        Ok(options) if items.len() > options.case_limit || items.len() > MAX_TEST_CASES => unsafe {
            failure_report(Failure(
                FailureCode::InvalidLimit,
                "test case count exceeds case_limit".into(),
            ))
        },
        Ok(options) => {
            let executed = catch_unwind(AssertUnwindSafe(|| {
                let mut passed = 0usize;
                let mut failures = Vec::new();
                let mut skips = Vec::new();
                for (index, item) in items.iter().enumerate() {
                    let Some(case) = test_case_owner(*item) else {
                        failures.push(unsafe {
                            failure_value(Failure(
                                FailureCode::InvalidInput,
                                "stale or foreign TestCase".into(),
                            ))
                        });
                        continue;
                    };
                    match unsafe { execute_case(case, options, index) } {
                        Some(AttemptOutcome::Passed) => passed += 1,
                        Some(AttemptOutcome::Failed(failure)) => failures.push(failure),
                        Some(AttemptOutcome::Skipped(skip)) => skips.push(skip),
                        None => failures.push(unsafe {
                            failure_value(Failure(
                                FailureCode::Deadline,
                                format!("test '{}' exceeded its deadline", case.name),
                            ))
                        }),
                    }
                }
                unsafe { report_value(items.len(), passed, failures, skips) }
            }));
            executed.unwrap_or_else(|_| unsafe {
                failure_report(Failure(
                    FailureCode::Callback,
                    "test runner panicked".into(),
                ))
            })
        }
    };
    if !tests.is_null() {
        unsafe { crate::dec_ref(tests) };
    }
    outcome
}

#[export_name = "reml_std_testing_render_v1"]
pub extern "C" fn render_v1(report: *mut c_void, format: u32) -> *mut c_void {
    let read = |index| unsafe {
        crate::p50_record_field(report, index, 6)
            .filter(|value| crate::reml_get_type_tag(*value) == crate::REML_TAG_INT)
            .map(|value| crate::reml_unbox_i64(value))
    };
    let Some(discovered) = read(0) else {
        return std::ptr::null_mut();
    };
    let Some(passed) = read(1) else {
        return std::ptr::null_mut();
    };
    let Some(failed) = read(2) else {
        return std::ptr::null_mut();
    };
    let Some(skipped) = read(3) else {
        return std::ptr::null_mut();
    };
    let rendered = match format {
        0 => format!(
            "tests: {discovered}; passed: {passed}; failed: {failed}; skipped: {skipped}"
        ),
        1 => format!(
            "{{\"discovered\":{discovered},\"passed\":{passed},\"failed\":{failed},\"skipped\":{skipped}}}"
        ),
        _ => return std::ptr::null_mut(),
    };
    if rendered.len() <= MAX_CAPTURE_BYTES {
        unsafe { crate::runtime_box_string(&rendered) }
    } else {
        std::ptr::null_mut()
    }
}

#[derive(Default)]
struct CaseReportBuilder {
    passed: usize,
    not_run: usize,
    excluded: usize,
    failures: Vec<*mut c_void>,
    skips: Vec<*mut c_void>,
    cases: Vec<*mut c_void>,
}

impl CaseReportBuilder {
    unsafe fn push(
        &mut self,
        id: &str,
        name: &str,
        seed: u64,
        execution: CaseExecution<*mut c_void, *mut c_void>,
    ) {
        let none = std::ptr::null_mut();
        let (status, reason, attempts) = match execution {
            CaseExecution::Omitted(omission) => {
                let status = omission.status();
                match status {
                    CaseStatus::Excluded => self.excluded += 1,
                    _ => self.not_run += 1,
                }
                (
                    status,
                    unsafe { crate::runtime_box_string(omission.reason()) },
                    none,
                )
            }
            CaseExecution::Tried {
                attempts,
                retry_expired,
            } => {
                let final_attempt = attempts.last().expect("開始した試行が必要");
                let status = final_attempt.status();
                let mut reason = none;
                match final_attempt {
                    AttemptOutcome::Passed => self.passed += 1,
                    AttemptOutcome::Failed(failure) => {
                        unsafe { crate::inc_ref(*failure) };
                        self.failures.push(*failure);
                        if retry_expired {
                            reason = unsafe { crate::runtime_box_string("deadline") };
                        }
                    }
                    AttemptOutcome::Skipped(skip) => {
                        unsafe { crate::inc_ref(*skip) };
                        self.skips.push(*skip);
                        reason = unsafe { retain_skip_reason(*skip) };
                    }
                }
                let attempt_records = attempts
                    .into_iter()
                    .enumerate()
                    .map(|(index, outcome)| unsafe { attempt_record(index, seed, outcome) })
                    .collect();
                (status, reason, unsafe {
                    crate::runtime_owned_list(attempt_records)
                })
            }
        };
        let status_value = unsafe { crate::reml_adt_new(status as i32, none) };
        self.cases.push(unsafe {
            crate::runtime_owned_record(vec![
                crate::runtime_box_string(id),
                crate::runtime_box_string(name),
                status_value,
                reason,
                attempts,
            ])
        });
    }

    unsafe fn output_limit_failure(&self, limit: usize) -> *mut c_void {
        let summary = ValueReport {
            discovered: self.cases.len() as u64,
            passed: self.passed as u64,
            failed: self.failures.len() as u64,
            skipped: self.skips.len() as u64,
            not_run: self.not_run as u64,
            excluded: self.excluded as u64,
            error: None,
            cases: Vec::new(),
        };
        let cases = self.cases.iter().map(|&case| unsafe { report_case(case) });
        if summary.exceeds_output_limit(limit, cases) != Some(true) {
            return std::ptr::null_mut();
        }
        let message = REPORT_OUTPUT_LIMIT_MESSAGE.to_owned();
        unsafe {
            let diagnostic = crate::runtime_build_guard_diagnostic_payload(
                &crate::prelude::ensure::GuardDiagnostic {
                    code: REPORT_OUTPUT_LIMIT_CODE,
                    domain: "runtime",
                    severity: crate::prelude::ensure::DiagnosticSeverity::Error,
                    message: message.clone(),
                    notes: Vec::new(),
                    extensions: report_output_limit_extensions(limit),
                    audit_metadata: serde_json::Map::new(),
                },
            );
            failure_with_diagnostic(Failure(FailureCode::OutputLimit, message), diagnostic)
        }
    }

    unsafe fn finish(self, error: *mut c_void) -> *mut c_void {
        unsafe {
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(self.cases.len() as i64),
                crate::reml_box_i64(self.passed as i64),
                crate::reml_box_i64(self.failures.len() as i64),
                crate::reml_box_i64(self.skips.len() as i64),
                crate::runtime_owned_list(self.failures),
                crate::runtime_owned_list(self.skips),
                crate::reml_box_i64(self.not_run as i64),
                crate::reml_box_i64(self.excluded as i64),
                error,
                crate::runtime_owned_list(self.cases),
            ])
        }
    }
}

unsafe fn retain_skip_reason(skip: *mut c_void) -> *mut c_void {
    let reason = crate::p50_record_field(skip, 0, 1).unwrap_or(std::ptr::null_mut());
    unsafe { crate::inc_ref(reason) };
    reason
}

unsafe fn attempt_record(index: usize, seed: u64, outcome: NativeAttempt) -> *mut c_void {
    let none = std::ptr::null_mut();
    let status = outcome.status();
    let (failure, reason) = match outcome {
        AttemptOutcome::Passed => (none, none),
        AttemptOutcome::Failed(failure) => (failure, none),
        AttemptOutcome::Skipped(skip) => {
            let reason = unsafe { retain_skip_reason(skip) };
            unsafe { crate::dec_ref(skip) };
            (none, reason)
        }
    };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(index as i64 + 1),
            crate::reml_adt_new(status as i32, none),
            crate::reml_box_i64(seed as i64),
            failure,
            reason,
        ])
    }
}

#[export_name = "reml_std_testing_run_v2"]
pub extern "C" fn run_v2(tests: *mut c_void, options: *mut c_void) -> *mut c_void {
    run_case_report(tests, options, Ok(RunPolicy::default()))
}

#[export_name = "reml_std_testing_run_with_v1"]
pub extern "C" fn run_with_v1(
    tests: *mut c_void,
    options: *mut c_void,
    selected_ids: *mut c_void,
    retries: u64,
) -> *mut c_void {
    run_case_report(tests, options, unsafe { run_policy(selected_ids, retries) })
}

unsafe fn run_policy(selected_ids: *mut c_void, retries: u64) -> Result<RunPolicy, Failure> {
    let selected_ids = if selected_ids.is_null() {
        None
    } else {
        let decode = || unsafe {
            report_list(reml_option_payload(selected_ids))?
                .into_iter()
                .map(|id| crate::config_string_from_value(id).ok().flatten())
                .collect::<Option<HashSet<_>>>()
        };
        Some(
            decode()
                .ok_or_else(|| Failure(FailureCode::InvalidInput, "invalid selected_ids".into()))?,
        )
    };
    RunPolicy::new(selected_ids, retries)
        .ok_or_else(|| Failure(FailureCode::InvalidLimit, "invalid retries".into()))
}

fn run_case_report(
    tests: *mut c_void,
    options: *mut c_void,
    policy: Result<RunPolicy, Failure>,
) -> *mut c_void {
    let report = catch_unwind(AssertUnwindSafe(|| unsafe {
        let policy = policy?;
        let options = test_options_state(options, true)?;
        let items = report_list(tests)
            .ok_or_else(|| Failure(FailureCode::InvalidInput, "invalid TestCase list".into()))?;
        if items.len() > MAX_TEST_CASES {
            return Err(Failure(
                FailureCode::InvalidLimit,
                "test case count exceeds implementation limit".into(),
            ));
        }
        let mut used_ids = HashSet::new();
        let mut cases = Vec::with_capacity(items.len());
        for item in items {
            let case = test_case_owner(item).ok_or_else(|| {
                Failure(
                    FailureCode::InvalidInput,
                    "stale or foreign TestCase".into(),
                )
            })?;
            if let Some(id) = &case.id {
                if !used_ids.insert(id.clone()) {
                    return Err(Failure(
                        FailureCode::InvalidInput,
                        format!("duplicate test case ID '{id}'"),
                    ));
                }
            }
            cases.push(case);
        }
        let mut report = CaseReportBuilder::default();
        let mut remaining = options.case_limit;
        for (index, case) in cases.into_iter().enumerate() {
            let id = case.id.clone().unwrap_or_else(|| generated_case_id(index));
            let execution = match policy.admit(&id, &mut remaining) {
                Ok(()) => policy
                    .try_case(|| Ok::<_, Infallible>(execute_case(case, options, index)))
                    .unwrap_or_else(|never| match never {}),
                Err(omission) => CaseExecution::Omitted(omission),
            };
            report.push(&id, &case.name, case_seed(options.seed, index), execution);
        }
        Ok((report, options.output_byte_limit))
    }))
    .unwrap_or_else(|_| {
        Err(Failure(
            FailureCode::Callback,
            "test runner panicked".into(),
        ))
    });
    unsafe { crate::dec_ref(tests) };
    unsafe {
        match report {
            Ok((report, limit)) => {
                let error = report.output_limit_failure(limit);
                report.finish(error)
            }
            Err(error) => CaseReportBuilder::default().finish(failure_value(error)),
        }
    }
}

unsafe fn report_list(value: *mut c_void) -> Option<Vec<*mut c_void>> {
    (value.is_null() || unsafe { crate::reml_get_type_tag(value) } == crate::REML_TAG_LIST)
        .then(|| unsafe { crate::runtime_collect_ptr_list(value) })
}

fn report_count(value: *mut c_void) -> Option<u64> {
    (unsafe { crate::reml_get_type_tag(value) } == crate::REML_TAG_INT)
        .then(|| unsafe { crate::reml_unbox_i64(value) })
        .and_then(|value| u64::try_from(value).ok())
}

fn report_status(value: *mut c_void) -> Option<CaseStatus> {
    CaseStatus::ALL
        .into_iter()
        .find(|status| unsafe { crate::reml_is_ctor_tag(value, *status as i32) })
}

unsafe fn report_failure(value: *mut c_void) -> Option<ReportFailure> {
    let string =
        |index| unsafe { crate::net_string_from_value(crate::p50_record_field(value, index, 3)?) };
    let diagnostic = crate::p50_record_field(value, 2, 3)?;
    let diagnostic = unsafe { crate::p50_errors_record_fields(diagnostic, crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS) }.map(|fields| {
        serde_json::json!({
            "code": unsafe { crate::net_string_from_value(fields[7]) },
            "message": unsafe { crate::net_string_from_value(fields[2]) },
            "extensions": crate::diagnostic_payload_abi::json_map_fields(fields[19]).unwrap_or_default(),
        })
    });
    Some(ReportFailure {
        code: string(0)?,
        message: string(1)?,
        diagnostic,
    })
}

unsafe fn report_case(value: *mut c_void) -> Option<ReportCase> {
    let field = |index| crate::p50_record_field(value, index, 5);
    let attempts = unsafe { report_list(field(4)?) }?;
    Some(ReportCase {
        id: unsafe { crate::net_string_from_value(field(0)?) }?,
        name: unsafe { crate::net_string_from_value(field(1)?) }?,
        status: report_status(field(2)?)?,
        reason: unsafe { crate::net_string_from_value(field(3)?) },
        attempts: attempts
            .into_iter()
            .map(|attempt| {
                let field = |index| crate::p50_record_field(attempt, index, 5);
                Some(ReportAttempt {
                    attempt: report_count(field(0)?)?,
                    status: report_status(field(1)?)?,
                    seed: report_count(field(2)?)?,
                    failure: unsafe { report_failure(field(3)?) },
                    reason: unsafe { crate::net_string_from_value(field(4)?) },
                })
            })
            .collect::<Option<_>>()?,
    })
}

#[export_name = "reml_std_testing_render_v2"]
pub extern "C" fn render_v2(report: *mut c_void, format: u32) -> *mut c_void {
    if format > 1 {
        return std::ptr::null_mut();
    }
    let field = |index| crate::p50_record_field(report, index, 10);
    let rendered = (|| unsafe {
        let mut report = ValueReport {
            discovered: report_count(field(0)?)?,
            passed: report_count(field(1)?)?,
            failed: report_count(field(2)?)?,
            skipped: report_count(field(3)?)?,
            not_run: report_count(field(6)?)?,
            excluded: report_count(field(7)?)?,
            error: report_failure(field(8)?),
            cases: Vec::new(),
        };
        if report.output_limit().is_none() {
            report.cases = report_list(field(9)?)?
                .into_iter()
                .map(|case| report_case(case))
                .collect::<Option<_>>()?;
        }
        report.render(format == 1)
    })();
    rendered.map_or(std::ptr::null_mut(), |text| unsafe {
        crate::runtime_box_string(&text)
    })
}

#[export_name = "reml_std_testing_case_release_v1"]
pub extern "C" fn case_release_v1(case: *mut c_void) {
    if test_case_owner(case).is_some() {
        unsafe { crate::dec_ref(case) };
    }
}

#[export_name = "reml_std_testing_group_release_v1"]
pub extern "C" fn group_release_v1(group: *mut c_void) {
    if test_group_owner(group).is_some() {
        unsafe { crate::dec_ref(group) };
    }
}

#[export_name = "reml_std_testing_fixture_release_v1"]
pub extern "C" fn fixture_release_v1(fixture: *mut c_void) {
    if fixture_owner(fixture).is_some() {
        unsafe { crate::dec_ref(fixture) };
    }
}

fn finish_capture_fixture(fixture: *mut c_void) -> Result<CapturedSnapshot, Failure> {
    let owner = fixture_owner(fixture)
        .ok_or_else(|| Failure(FailureCode::Fixture, "stale capture fixture".into()))?;
    match &mut owner.kind {
        #[cfg(unix)]
        FixtureKind::Capture(capture) => unsafe { capture.finish() },
        _ => Err(Failure(
            FailureCode::InvalidInput,
            "fixture is not a stdio capture".into(),
        )),
    }
}

fn advance_fake_clock(fixture: *mut c_void, delta_nanos: i64) -> Result<i64, Failure> {
    if delta_nanos < 0 {
        return Err(Failure(
            FailureCode::InvalidInput,
            "clock cannot move backwards".into(),
        ));
    }
    let owner = fixture_owner(fixture)
        .ok_or_else(|| Failure(FailureCode::Fixture, "stale clock fixture".into()))?;
    let FixtureKind::Clock(clock) = &owner.kind else {
        return Err(Failure(
            FailureCode::InvalidInput,
            "fixture is not a fake clock".into(),
        ));
    };
    clock
        .current_nanos
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            current.checked_add(delta_nanos)
        })
        .map(|previous| previous + delta_nanos)
        .map_err(|_| Failure(FailureCode::InvalidLimit, "clock overflow".into()))
}

/// Lets `std.time.testing` reuse the existing `std.testing.fixture.FakeClock` identity.
pub(crate) fn time_fake_clock(start_nanos: i64) -> *mut c_void {
    fixture(
        FixtureKind::Clock(ClockState {
            start_nanos,
            current_nanos: AtomicI64::new(start_nanos),
        }),
        std::ptr::null_mut(),
    )
}

/// Shared fixture operation for `std.time.testing.advance`.
pub(crate) fn time_advance_fake_clock(
    fixture: *mut c_void,
    delta_nanos: i64,
) -> Result<(), &'static str> {
    advance_fake_clock(fixture, delta_nanos)
        .map(|_| ())
        .map_err(|failure| match failure.0 {
            FailureCode::InvalidLimit => "fake clock advance overflowed",
            FailureCode::InvalidInput => "fake clock cannot move backwards",
            _ => "stale or foreign fake clock",
        })
}

fn fake_network_send(fixture: *mut c_void, endpoint: u64, payload: &[u8]) -> Result<(), Failure> {
    let owner = fixture_owner(fixture)
        .ok_or_else(|| Failure(FailureCode::Fixture, "stale network fixture".into()))?;
    let FixtureKind::Network(network) = &owner.kind else {
        return Err(Failure(
            FailureCode::InvalidInput,
            "fixture is not a fake network".into(),
        ));
    };
    if endpoint as usize >= network.endpoint_limit || payload.len() > network.payload_limit {
        return Err(Failure(
            FailureCode::InvalidLimit,
            "network endpoint or payload exceeds limit".into(),
        ));
    }
    let mut packets = network.packets.lock().unwrap();
    if packets.len() >= network.queue_limit {
        return Err(Failure(
            FailureCode::InvalidLimit,
            "network queue exceeds limit".into(),
        ));
    }
    packets.push_back((endpoint ^ network.seed, payload.to_vec()));
    Ok(())
}

fn seeded_random_next(fixture: *mut c_void) -> Result<u64, Failure> {
    let owner = fixture_owner(fixture)
        .ok_or_else(|| Failure(FailureCode::Fixture, "stale random fixture".into()))?;
    let FixtureKind::Random(random) = &owner.kind else {
        return Err(Failure(
            FailureCode::InvalidInput,
            "fixture is not a seeded random generator".into(),
        ));
    };
    Ok(random
        .state
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |state| {
            let mut next = state;
            next ^= next << 13;
            next ^= next >> 7;
            next ^= next << 17;
            Some(next)
        })
        .map(|previous| {
            let mut next = previous;
            next ^= next << 13;
            next ^= next >> 7;
            next ^ (next << 17)
        })
        .unwrap_or(0))
}

fn temp_dir_path(fixture: *mut c_void) -> Result<&'static std::path::Path, Failure> {
    let owner = fixture_owner(fixture)
        .ok_or_else(|| Failure(FailureCode::Fixture, "stale temp-dir fixture".into()))?;
    let FixtureKind::TempDir(temp) = &owner.kind else {
        return Err(Failure(
            FailureCode::InvalidInput,
            "fixture is not a temporary directory".into(),
        ));
    };
    Ok(temp.path.as_path())
}

/// `TestContext` fixture for an independent native consumer.
#[export_name = "reml_std_testing_context_fixture_v1"]
pub extern "C" fn context_fixture_v1(
    seed: u64,
    output_byte_limit: usize,
    deadline_after_millis: u64,
) -> *mut c_void {
    let Ok(seed) = i64::try_from(seed) else {
        return std::ptr::null_mut();
    };
    let Ok(output_byte_limit) = i64::try_from(output_byte_limit) else {
        return std::ptr::null_mut();
    };
    let deadline = crate::p50_deadline_owner(Duration::from_millis(deadline_after_millis));
    if deadline.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(seed),
            crate::reml_box_i64(output_byte_limit),
            deadline,
        ])
    }
}

/// `CaptureLimits` fixture for an independent native consumer.
#[export_name = "reml_std_testing_capture_limits_fixture_v1"]
pub extern "C" fn capture_limits_fixture_v1(
    stdout_byte_limit: usize,
    stderr_byte_limit: usize,
) -> *mut c_void {
    let Ok(stdout_byte_limit) = i64::try_from(stdout_byte_limit) else {
        return std::ptr::null_mut();
    };
    let Ok(stderr_byte_limit) = i64::try_from(stderr_byte_limit) else {
        return std::ptr::null_mut();
    };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(stdout_byte_limit),
            crate::reml_box_i64(stderr_byte_limit),
        ])
    }
}

/// Transfers ownership from the result to its payload in an AOT fixture.
#[export_name = "reml_std_testing_result_take_ok_fixture_v1"]
pub extern "C" fn result_take_ok_fixture_v1(result: *mut c_void) -> *mut c_void {
    if result.is_null() || unsafe { !crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) } {
        return std::ptr::null_mut();
    }
    let payload = unsafe { crate::reml_adt_payload(result) };
    if payload.is_null() || fixture_owner(payload).is_none() {
        return std::ptr::null_mut();
    }
    unsafe {
        crate::inc_ref(payload);
        crate::dec_ref(result);
    }
    payload
}

/// Lets an independent native consumer check the result tag.
#[export_name = "reml_std_testing_result_is_ok_fixture_v1"]
pub extern "C" fn result_is_ok_fixture_v1(result: *mut c_void) -> bool {
    !result.is_null() && unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) }
}

/// Ends capture and checks the bounded snapshot.
#[export_name = "reml_std_testing_capture_matches_fixture_v1"]
pub extern "C" fn capture_matches_fixture_v1(
    fixture: *mut c_void,
    stdout: *const u8,
    stdout_length: usize,
    stderr: *const u8,
    stderr_length: usize,
    stdout_truncated: bool,
    stderr_truncated: bool,
) -> bool {
    if (stdout_length > 0 && stdout.is_null()) || (stderr_length > 0 && stderr.is_null()) {
        return false;
    }
    let expected_stdout = if stdout_length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(stdout, stdout_length) }
    };
    let expected_stderr = if stderr_length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(stderr, stderr_length) }
    };
    finish_capture_fixture(fixture).is_ok_and(|snapshot| {
        snapshot.stdout == expected_stdout
            && snapshot.stderr == expected_stderr
            && snapshot.stdout_truncated == stdout_truncated
            && snapshot.stderr_truncated == stderr_truncated
    })
}

/// Checks the fake clock's starting value and monotonic advancement.
#[export_name = "reml_std_testing_clock_advance_fixture_v1"]
pub extern "C" fn clock_advance_fixture_v1(
    fixture: *mut c_void,
    expected_start_nanos: i64,
    delta_nanos: i64,
) -> i64 {
    let Some(owner) = fixture_owner(fixture) else {
        return i64::MIN;
    };
    let FixtureKind::Clock(clock) = &owner.kind else {
        return i64::MIN;
    };
    if clock.start_nanos != expected_start_nanos {
        return i64::MIN;
    }
    advance_fake_clock(fixture, delta_nanos).unwrap_or(i64::MIN)
}

/// Checks fake network seed conversion and bounded queue behavior.
#[export_name = "reml_std_testing_network_roundtrip_fixture_v1"]
pub extern "C" fn network_roundtrip_fixture_v1(
    fixture: *mut c_void,
    endpoint: u64,
    payload: *const u8,
    payload_length: usize,
    expected_transformed_endpoint: u64,
) -> bool {
    if payload_length > 0 && payload.is_null() {
        return false;
    }
    let payload = if payload_length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(payload, payload_length) }
    };
    if fake_network_send(fixture, endpoint, payload).is_err() {
        return false;
    }
    let Some(owner) = fixture_owner(fixture) else {
        return false;
    };
    let FixtureKind::Network(network) = &owner.kind else {
        return false;
    };
    network
        .packets
        .lock()
        .unwrap()
        .back()
        .is_some_and(|packet| {
            packet.0 == expected_transformed_endpoint && packet.1.as_slice() == payload
        })
}

/// Returns the number of unique fixtures left at AOT fixture exit.
#[export_name = "reml_std_testing_live_fixture_count_v1"]
pub extern "C" fn live_fixture_count_v1() -> usize {
    LIVE_FIXTURES.lock().unwrap().len()
}

#[export_name = "reml_std_testing_options_fixture_v1"]
pub extern "C" fn options_fixture_v1(
    seed: u64,
    case_limit: usize,
    output_byte_limit: usize,
    deadline_after_millis: u64,
) -> *mut c_void {
    let (Ok(seed), Ok(case_limit), Ok(output_byte_limit)) = (
        i64::try_from(seed),
        i64::try_from(case_limit),
        i64::try_from(output_byte_limit),
    ) else {
        return std::ptr::null_mut();
    };
    let deadline = crate::p50_deadline_owner(Duration::from_millis(deadline_after_millis));
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(seed),
            crate::reml_box_i64(case_limit),
            crate::reml_box_i64(output_byte_limit),
            deadline,
        ])
    }
}

#[export_name = "reml_std_testing_test_list_fixture_v1"]
pub extern "C" fn test_list_fixture_v1(
    first: *mut c_void,
    second: *mut c_void,
    third: *mut c_void,
) -> *mut c_void {
    let values = [first, second, third]
        .into_iter()
        .filter(|value| !value.is_null())
        .collect::<Vec<_>>();
    if values.iter().any(|value| test_case_owner(*value).is_none()) {
        return std::ptr::null_mut();
    }
    unsafe { crate::runtime_owned_list(values) }
}

#[export_name = "reml_std_testing_random_draw_fixture_v1"]
pub extern "C" fn random_draw_fixture_v1(fixture: *mut c_void) -> u64 {
    seeded_random_next(fixture).unwrap_or(u64::MAX)
}

#[export_name = "reml_std_testing_temp_dir_exists_fixture_v1"]
pub extern "C" fn temp_dir_exists_fixture_v1(fixture: *mut c_void) -> bool {
    temp_dir_path(fixture).is_ok_and(std::path::Path::is_dir)
}

#[export_name = "reml_std_testing_report_counts_fixture_v1"]
pub extern "C" fn report_counts_fixture_v1(
    report: *mut c_void,
    discovered: usize,
    passed: usize,
    failed: usize,
    skipped: usize,
) -> bool {
    let expected = [discovered, passed, failed, skipped];
    expected.iter().enumerate().all(|(index, expected)| unsafe {
        crate::p50_record_field(report, index, 6)
            .filter(|value| crate::reml_get_type_tag(*value) == crate::REML_TAG_INT)
            .map(|value| crate::reml_unbox_i64(value))
            .and_then(|value| usize::try_from(value).ok())
            == Some(*expected)
    })
}

#[export_name = "reml_std_testing_render_matches_fixture_v1"]
pub extern "C" fn render_matches_fixture_v1(
    report: *mut c_void,
    format: u32,
    expected: reml_string_t,
) -> bool {
    let Some(expected) = (unsafe { abi_string(expected) }) else {
        return false;
    };
    let rendered = render_v1(report, format);
    let matches = unsafe { crate::net_string_from_value(rendered) }.as_deref() == Some(&expected);
    if !rendered.is_null() {
        unsafe { crate::dec_ref(rendered) };
    }
    matches
}

#[export_name = "reml_std_testing_live_runner_owner_count_v1"]
pub extern "C" fn live_runner_owner_count_v1() -> usize {
    LIVE_TEST_CASES.lock().unwrap().len() + LIVE_TEST_GROUPS.lock().unwrap().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    static DEADLINE_CALLBACK_CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" {
        fn reml_closure_new(environment: *mut c_void, code: *mut c_void) -> *mut c_void;
        fn reml_panic_raise(data: *const u8, length: i64);
    }

    unsafe extern "C" fn ok_callback(
        _environment: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        unsafe { crate::reml_adt_new(crate::RESULT_TAG_OK, std::ptr::null_mut()) }
    }

    unsafe extern "C" fn failed_callback(
        _environment: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        assert_v1(
            false,
            reml_string_t {
                data: b"expected failure".as_ptr(),
                length: 16,
            },
        )
    }

    unsafe extern "C" fn skipped_callback(
        _environment: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        skip_v1(reml_string_t {
            data: b"not applicable".as_ptr(),
            length: 14,
        })
    }

    unsafe extern "C" fn invalid_callback(
        _environment: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        std::ptr::null_mut()
    }

    unsafe extern "C" fn saved_result_callback(
        result: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        unsafe { crate::inc_ref(result) };
        result
    }

    unsafe extern "C" fn panicking_fixture_callback(
        _environment: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        let message = b"fixture panic";
        unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
        std::ptr::null_mut()
    }

    unsafe extern "C" fn deadline_callback(
        _environment: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        DEADLINE_CALLBACK_CALLS.fetch_add(1, Ordering::AcqRel);
        unsafe { crate::reml_adt_new(crate::RESULT_TAG_OK, std::ptr::null_mut()) }
    }

    fn context(after: Duration, output_limit: i64, seed: i64) -> *mut c_void {
        let deadline = crate::p50_deadline_owner(after);
        unsafe {
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(seed),
                crate::reml_box_i64(output_limit),
                deadline,
            ])
        }
    }

    fn limits(stdout: i64, stderr: i64) -> *mut c_void {
        unsafe {
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(stdout),
                crate::reml_box_i64(stderr),
            ])
        }
    }

    fn options(after: Duration, case_limit: i64, output_limit: i64, seed: i64) -> *mut c_void {
        let deadline = crate::p50_deadline_owner(after);
        unsafe {
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(seed),
                crate::reml_box_i64(case_limit),
                crate::reml_box_i64(output_limit),
                deadline,
            ])
        }
    }

    unsafe fn take_ok_payload(result: *mut c_void) -> *mut c_void {
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
        let payload = unsafe { (*result.cast::<crate::RemlAdt>()).payload };
        assert!(!payload.is_null());
        unsafe {
            crate::inc_ref(payload);
            crate::dec_ref(result);
        }
        payload
    }

    #[test]
    fn assertion_success_and_failure_are_owned_results() {
        let message = reml_string_t {
            data: b"nope".as_ptr(),
            length: 4,
        };
        let ok = assert_v1(true, message);
        let error = assert_v1(false, message);
        assert!(unsafe { crate::reml_is_ctor_tag(ok, crate::RESULT_TAG_OK) });
        assert!(unsafe { crate::reml_is_ctor_tag(error, crate::RESULT_TAG_ERR) });
        unsafe {
            crate::dec_ref(ok);
            crate::dec_ref(error)
        };
    }

    #[test]
    fn structural_equal_supports_primitive_values() {
        let left = unsafe { crate::reml_box_i64(7) };
        let right = unsafe { crate::reml_box_i64(7) };
        let result = assert_equal_v1(left, right);
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
        unsafe {
            crate::dec_ref(left);
            crate::dec_ref(right);
            crate::dec_ref(result)
        };
    }

    #[test]
    fn assert_equal_uses_numeric_equality_and_displays_a_mismatch() {
        unsafe {
            let positive = crate::reml_box_float(0.0);
            let negative = crate::reml_box_float(-0.0);
            let nan = crate::reml_box_float(f64::NAN);
            let eleven = crate::reml_box_i64(11);
            let twenty_two = crate::reml_box_i64(22);
            let max_unsigned = crate::reml_box_u64(u64::MAX);
            let equal = assert_equal_v1(positive, negative);
            let unordered = assert_equal_v1(nan, nan);
            let different = assert_equal_v1(eleven, twenty_two);
            assert!(crate::reml_is_ctor_tag(equal, crate::RESULT_TAG_OK));
            assert!(crate::reml_is_ctor_tag(unordered, crate::RESULT_TAG_ERR));
            assert!(crate::reml_is_ctor_tag(different, crate::RESULT_TAG_ERR));
            let failure = crate::reml_adt_payload(different);
            let message = crate::p50_record_field(failure, 1, 3).unwrap();
            assert_eq!(
                crate::net_string_from_value(message).unwrap(),
                "actual=11, expected=22"
            );
            assert_eq!(
                equality_failure(assertion_display(max_unsigned), None).1["actual"],
                u64::MAX.to_string()
            );
            for value in [
                eleven,
                twenty_two,
                max_unsigned,
                positive,
                negative,
                nan,
                equal,
                unordered,
                different,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn assert_error_preserves_payload_identity_and_releases_owned_inputs_once() {
        use std::sync::Arc;

        unsafe extern "C" fn count_drop(payload: *mut c_void) {
            let count = unsafe { Box::from_raw(payload.cast::<Arc<AtomicUsize>>()) };
            count.fetch_add(1, Ordering::Relaxed);
        }

        let drops = Arc::new(AtomicUsize::new(0));
        let wrap = |tag| unsafe {
            let counter = Box::into_raw(Box::new(Arc::clone(&drops)));
            let owner = crate::reml_foreign_owner_new(counter.cast(), count_drop as *mut c_void);
            let input = crate::reml_adt_new(tag, owner);
            crate::dec_ref(owner);
            (input, owner)
        };

        unsafe {
            let (input, original) = wrap(crate::RESULT_TAG_ERR);
            let returned = assert_error_v1(input);
            assert!(crate::reml_is_ctor_tag(returned, crate::RESULT_TAG_OK));
            assert_eq!(crate::reml_adt_payload(returned), original);
            assert_eq!(drops.load(Ordering::Relaxed), 0);
            crate::dec_ref(returned);
            assert_eq!(drops.load(Ordering::Relaxed), 1);

            let (input, _) = wrap(crate::RESULT_TAG_OK);
            let failure = assert_error_v1(input);
            assert!(crate::reml_is_ctor_tag(failure, crate::RESULT_TAG_ERR));
            assert_eq!(drops.load(Ordering::Relaxed), 2);
            crate::dec_ref(failure);
            assert_eq!(drops.load(Ordering::Relaxed), 2);
        }
    }

    #[cfg(unix)]
    #[test]
    fn stdio_capture_is_bounded_and_restores_descriptors() {
        let context = context(Duration::from_secs(10), 4, 7);
        let limits = limits(16, 3);
        let result = capture_stdio_v1(context, limits);
        let fixture = unsafe { take_ok_payload(result) };
        let stdout = b"abcdef";
        let stderr = b"wxyz";
        unsafe {
            assert_eq!(
                libc::write(libc::STDOUT_FILENO, stdout.as_ptr().cast(), stdout.len()),
                stdout.len() as isize
            );
            assert_eq!(
                libc::write(libc::STDERR_FILENO, stderr.as_ptr().cast(), stderr.len()),
                stderr.len() as isize
            );
        }
        let snapshot = finish_capture_fixture(fixture).expect("capture snapshot");
        assert_eq!(snapshot.stdout, b"abcd");
        assert_eq!(snapshot.stderr, b"wxy");
        assert!(snapshot.stdout_truncated);
        assert!(snapshot.stderr_truncated);
        let cleanup = cleanup_v1(fixture);
        assert!(unsafe { crate::reml_is_ctor_tag(cleanup, crate::RESULT_TAG_OK) });
        let duplicate = cleanup_v1(fixture);
        assert!(unsafe { crate::reml_is_ctor_tag(duplicate, crate::RESULT_TAG_ERR) });
        unsafe {
            crate::dec_ref(context);
            crate::dec_ref(limits);
            crate::dec_ref(cleanup);
            crate::dec_ref(duplicate);
        }
    }

    #[test]
    fn virtual_clock_and_network_are_finite_and_deterministic() {
        let context = context(Duration::from_secs(10), 8, 11);
        let start = crate::time::carrier::instant_into_record(
            crate::time::Instant::try_from_parts(0, 100).unwrap(),
        );
        let clock = fake_clock_v1(context, start);
        assert!(!clock.is_null());
        assert_eq!(advance_fake_clock(clock, 5).expect("advance"), 105);
        assert!(advance_fake_clock(clock, -1).is_err());
        let clock_owner = fixture_owner(clock).expect("clock owner");
        let FixtureKind::Clock(clock_state) = &clock_owner.kind else {
            panic!("clock fixture kind")
        };
        assert_eq!(clock_state.start_nanos, 100);

        let network = fake_network_v1(context);
        assert!(!network.is_null());
        fake_network_send(network, 2, b"ping").expect("bounded packet");
        assert!(fake_network_send(network, 2, b"payload-too-large").is_err());
        let network_owner = fixture_owner(network).expect("network owner");
        let FixtureKind::Network(network_state) = &network_owner.kind else {
            panic!("network fixture kind")
        };
        assert_eq!(
            network_state.packets.lock().unwrap().front(),
            Some(&(2 ^ 11, b"ping".to_vec()))
        );

        let clock_cleanup = cleanup_v1(clock);
        let network_cleanup = cleanup_v1(network);
        unsafe {
            crate::dec_ref(start);
            crate::dec_ref(context);
            crate::dec_ref(clock_cleanup);
            crate::dec_ref(network_cleanup);
        }
    }

    #[test]
    fn expired_context_fails_before_fixture_allocation() {
        let context = context(Duration::ZERO, 8, 1);
        let limits = limits(8, 8);
        let result = capture_stdio_v1(context, limits);
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) });
        assert!(!*ACTIVE_STDIO_CAPTURE.lock().unwrap());
        unsafe {
            crate::dec_ref(context);
            crate::dec_ref(limits);
            crate::dec_ref(result);
        }
    }

    #[test]
    fn seeded_random_temp_dir_and_use_are_deterministic_and_balanced() {
        let context = context(Duration::from_secs(10), 4_096, 17);
        let left = seeded_random_v1(context, 91);
        let right = seeded_random_v1(context, 91);
        assert_eq!(
            seeded_random_next(left).expect("left draw"),
            seeded_random_next(right).expect("right draw")
        );

        let temp_result = temp_dir_v1(context);
        let temp = unsafe { take_ok_payload(temp_result) };
        let path = temp_dir_path(temp).expect("temp path").to_path_buf();
        assert!(path.is_dir());
        let temp_cleanup = cleanup_v1(temp);
        assert!(!path.exists());

        let callback =
            unsafe { reml_closure_new(std::ptr::null_mut(), ok_callback as *mut c_void) };
        let used = use_v1(left, callback);
        assert!(unsafe { crate::reml_is_ctor_tag(used, crate::RESULT_TAG_OK) });
        assert!(fixture_owner(left).is_none());
        let right_cleanup = cleanup_v1(right);
        assert_eq!(live_fixture_count_v1(), 0);
        unsafe {
            crate::dec_ref(context);
            crate::dec_ref(temp_cleanup);
            crate::dec_ref(callback);
            crate::dec_ref(used);
            crate::dec_ref(right_cleanup);
        }
    }

    #[test]
    fn fixture_use_invalid_callback_still_cleans_owner() {
        let context = context(Duration::from_secs(10), 4_096, 17);
        let fixture = seeded_random_v1(context, 91);
        let callback =
            unsafe { reml_closure_new(std::ptr::null_mut(), invalid_callback as *mut c_void) };
        let result = use_v1(fixture, callback);
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) });
        assert!(fixture_owner(fixture).is_none());
        assert_eq!(live_fixture_count_v1(), 0);
        unsafe {
            crate::dec_ref(context);
            crate::dec_ref(callback);
            crate::dec_ref(result);
        }
    }

    unsafe fn assert_fixture_failure(result: *mut c_void, code: &str) -> *mut c_void {
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) });
        let failure = unsafe { crate::reml_adt_payload(result) };
        let actual = crate::p50_record_field(failure, 0, 3).unwrap();
        assert_eq!(
            unsafe { crate::net_string_from_value(actual) }.unwrap(),
            code
        );
        failure
    }

    #[test]
    fn fixture_cleanup_reports_failure_and_does_not_retry_on_drop() {
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("fixture");
        std::fs::write(&path, b"not a directory").unwrap();
        let owner = fixture(
            FixtureKind::TempDir(TempDirState { path: path.clone() }),
            std::ptr::null_mut(),
        );
        unsafe { crate::inc_ref(owner) };
        let failure = cleanup_v1(owner);
        unsafe { assert_fixture_failure(failure, "testing.fixture_failure") };
        assert!(fixture_owner(owner).is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"not a directory");

        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let retry = cleanup_v1(owner);
        unsafe {
            assert_fixture_failure(retry, "testing.fixture_failure");
            for value in [failure, retry, owner] {
                crate::dec_ref(value);
            }
        }
        assert!(path.is_dir());
    }

    #[test]
    fn fixture_use_preserves_the_primary_diagnostic_and_links_cleanup_failure() {
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("fixture");
        std::fs::write(&path, b"not a directory").unwrap();
        let acquire = || {
            fixture(
                FixtureKind::TempDir(TempDirState { path: path.clone() }),
                std::ptr::null_mut(),
            )
        };

        unsafe {
            let ok = reml_closure_new(std::ptr::null_mut(), ok_callback as *mut c_void);
            let cleanup_failure = use_v1(acquire(), ok);
            assert_fixture_failure(cleanup_failure, "testing.fixture_failure");

            let diagnostic = crate::runtime_build_guard_diagnostic_payload(
                &crate::prelude::ensure::GuardDiagnostic {
                    code: "testing.original",
                    domain: "runtime",
                    severity: crate::prelude::ensure::DiagnosticSeverity::Error,
                    message: "original diagnostic".into(),
                    notes: Vec::new(),
                    extensions: serde_json::Map::from_iter([(
                        "cause".into(),
                        serde_json::json!("original cause"),
                    )]),
                    audit_metadata: serde_json::Map::new(),
                },
            );
            let original = crate::reml_result_err_payload(crate::runtime_owned_record(vec![
                crate::runtime_box_string("testing.primary"),
                crate::runtime_box_string("primary message"),
                diagnostic,
            ]));
            let callback = reml_closure_new(original, saved_result_callback as *mut c_void);
            let owner = acquire();
            let combined = use_v1(owner, callback);
            let failure = assert_fixture_failure(combined, "testing.primary");
            let message = crate::p50_record_field(failure, 1, 3).unwrap();
            assert_eq!(
                crate::net_string_from_value(message).unwrap(),
                "primary message"
            );
            let diagnostic = crate::p50_record_field(failure, 2, 3).unwrap();
            let message = crate::p50_record_field(
                diagnostic,
                2,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
            )
            .unwrap();
            assert_eq!(
                crate::net_string_from_value(message).unwrap(),
                "original diagnostic"
            );
            let extensions = crate::p50_record_field(
                diagnostic,
                19,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS,
            )
            .unwrap();
            let lookup = |key: &[u8]| {
                crate::Map_u002Eget(
                    extensions,
                    reml_string_t {
                        data: key.as_ptr(),
                        length: key.len() as i64,
                    },
                )
            };
            let original_cause = crate::runtime_json_from_value(lookup(b"cause"))
                .unwrap()
                .as_serde();
            assert_eq!(original_cause.as_str(), Some("original cause"));
            let cleanup = crate::runtime_json_from_value(lookup(FIXTURE_CLEANUP_CAUSE))
                .unwrap()
                .as_serde();
            assert_eq!(cleanup["code"], "testing.fixture_failure");
            assert!(cleanup["message"]
                .as_str()
                .unwrap()
                .contains("failed to remove temporary directory"));
            assert!(fixture_owner(owner).is_none());
            assert!(path.is_file());

            for value in [ok, cleanup_failure, original, callback, combined] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn fixture_use_releases_on_callback_panic_and_expired_deadline() {
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("fixture");
        let acquire = |deadline| {
            std::fs::create_dir(&path).unwrap();
            fixture(
                FixtureKind::TempDir(TempDirState { path: path.clone() }),
                deadline,
            )
        };
        unsafe {
            let callback = reml_closure_new(
                std::ptr::null_mut(),
                panicking_fixture_callback as *mut c_void,
            );
            let panicked = use_v1(acquire(std::ptr::null_mut()), callback);
            assert_fixture_failure(panicked, "testing.callback_failure");
            assert!(!path.exists());

            DEADLINE_CALLBACK_CALLS.store(0, Ordering::Release);
            let deadline = crate::p50_deadline_owner(Duration::ZERO);
            let owner = acquire(deadline);
            crate::dec_ref(deadline);
            let expired_callback =
                reml_closure_new(std::ptr::null_mut(), deadline_callback as *mut c_void);
            let expired = use_v1(owner, expired_callback);
            assert_fixture_failure(expired, "testing.deadline_exceeded");
            assert_eq!(DEADLINE_CALLBACK_CALLS.load(Ordering::Acquire), 0);
            assert!(!path.exists());

            for value in [callback, panicked, expired_callback, expired] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn runner_counts_pass_failure_skip_and_renders_stably() {
        let callbacks = unsafe {
            [
                reml_closure_new(std::ptr::null_mut(), ok_callback as *mut c_void),
                reml_closure_new(std::ptr::null_mut(), failed_callback as *mut c_void),
                reml_closure_new(std::ptr::null_mut(), skipped_callback as *mut c_void),
            ]
        };
        let names = ["pass", "fail", "skip"];
        let mut cases = Vec::new();
        for (name, callback) in names.into_iter().zip(callbacks) {
            let case = test_v1(
                reml_string_t {
                    data: name.as_ptr(),
                    length: name.len() as i64,
                },
                callback,
            );
            assert!(!case.is_null());
            unsafe { crate::inc_ref(case) };
            cases.push(case);
        }
        let list = unsafe { crate::runtime_owned_list(cases.clone()) };
        for case in cases {
            unsafe { crate::dec_ref(case) };
        }
        let options = options(Duration::from_secs(10), 3, 4_096, 23);
        let report = run_v1(list, options);
        let count = |index| unsafe {
            crate::p50_record_field(report, index, 6)
                .map(|value| crate::reml_unbox_i64(value))
                .expect("report count")
        };
        assert_eq!((count(0), count(1), count(2), count(3)), (3, 1, 1, 1));
        let human = render_v1(report, 0);
        let json = render_v1(report, 1);
        assert_eq!(
            unsafe { crate::net_string_from_value(human) }.as_deref(),
            Some("tests: 3; passed: 1; failed: 1; skipped: 1")
        );
        assert_eq!(
            unsafe { crate::net_string_from_value(json) }.as_deref(),
            Some("{\"discovered\":3,\"passed\":1,\"failed\":1,\"skipped\":1}")
        );
        assert!(LIVE_TEST_CASES.lock().unwrap().is_empty());
        unsafe {
            crate::dec_ref(options);
            crate::dec_ref(report);
            crate::dec_ref(human);
            crate::dec_ref(json);
        }
    }

    #[test]
    fn runner_deadline_fails_before_callback_and_releases_case() {
        DEADLINE_CALLBACK_CALLS.store(0, Ordering::Release);
        let callback =
            unsafe { reml_closure_new(std::ptr::null_mut(), deadline_callback as *mut c_void) };
        let case = test_v1(
            reml_string_t {
                data: b"deadline".as_ptr(),
                length: 8,
            },
            callback,
        );
        unsafe { crate::inc_ref(case) };
        let list = unsafe { crate::runtime_owned_list(vec![case]) };
        unsafe { crate::dec_ref(case) };
        let options = options(Duration::ZERO, 1, 4_096, 23);
        let report = run_v1(list, options);
        let count = |index| unsafe {
            crate::p50_record_field(report, index, 6)
                .map(|value| crate::reml_unbox_i64(value))
                .expect("report count")
        };
        assert_eq!((count(0), count(1), count(2), count(3)), (0, 0, 1, 0));
        assert_eq!(DEADLINE_CALLBACK_CALLS.load(Ordering::Acquire), 0);
        assert!(LIVE_TEST_CASES.lock().unwrap().is_empty());
        unsafe {
            crate::dec_ref(options);
            crate::dec_ref(report);
        }
    }

    #[test]
    fn group_owns_case_list_until_release() {
        let callback =
            unsafe { reml_closure_new(std::ptr::null_mut(), ok_callback as *mut c_void) };
        let case = test_v1(
            reml_string_t {
                data: b"case".as_ptr(),
                length: 4,
            },
            callback,
        );
        unsafe { crate::inc_ref(case) };
        let list = unsafe { crate::runtime_owned_list(vec![case]) };
        unsafe { crate::dec_ref(case) };
        let group = group_v1(
            reml_string_t {
                data: b"group".as_ptr(),
                length: 5,
            },
            list,
        );
        let owner = test_group_owner(group).expect("group owner");
        assert_eq!(owner.name, "group");
        assert_eq!(
            unsafe { crate::runtime_collect_ptr_list(owner.tests) }.len(),
            1
        );
        group_release_v1(group);
        assert!(LIVE_TEST_GROUPS.lock().unwrap().is_empty());
        assert!(LIVE_TEST_CASES.lock().unwrap().is_empty());
    }
}
