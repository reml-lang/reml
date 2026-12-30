//! Bounded deterministic conformance provider for `reml-official-testing`.
//!
//! The public ABI accepts only Reml record, list, and sum carriers.
//! Package-specific `FuzzTarget` and `PropertyTest` values are foreign-owned
//! and stay outside the core standard library surface.

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use once_cell::sync::Lazy;

mod case_reports;
mod doctest_cases;
mod property_cases;

const MAX_NAME_BYTES: usize = 240;
const MAX_PATHS: usize = 4_096;
const MAX_CASES: usize = 100_000;
const MAX_SHRINKS: usize = 10_000;
const MAX_SIZE: usize = 1_048_576;
const MAX_OUTPUT_BYTES: usize = 16 * 1_048_576;
const MAX_BENCH_ITERATIONS: usize = 1_000_000;

static LIVE_RESULTS: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));
static FIXTURE_GENERATORS: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));

unsafe extern "C" {
    fn reml_generator_pull(generator: *mut c_void, value: *mut *mut c_void) -> bool;
}

#[derive(Debug)]
struct FixtureGenerator {
    values: Vec<RawValue>,
    cursor: Mutex<usize>,
}

impl Drop for FixtureGenerator {
    fn drop(&mut self) {
        for value in self.values.drain(..) {
            unsafe { crate::dec_ref(value.0) };
        }
    }
}

unsafe extern "C" fn release_fixture_generator(payload: *mut c_void) {
    if !payload.is_null() {
        FIXTURE_GENERATORS
            .lock()
            .unwrap()
            .remove(&(payload as usize));
        drop(unsafe { Box::from_raw(payload.cast::<FixtureGenerator>()) });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FailureCode {
    InvalidInput,
    InvalidLimit,
    CallbackFailure,
    GeneratorExhausted,
    IoFailure,
    SnapshotMissing,
    SnapshotMismatch,
    SnapshotReviewRequired,
    OutputLimit,
    DeadlineExceeded,
}

impl FailureCode {
    fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "official.testing.invalid_input",
            Self::InvalidLimit => "official.testing.invalid_limit",
            Self::CallbackFailure => "official.testing.callback_failure",
            Self::GeneratorExhausted => "official.testing.generator_exhausted",
            Self::IoFailure => "official.testing.io_failure",
            Self::SnapshotMissing => "official.testing.snapshot_missing",
            Self::SnapshotMismatch => "official.testing.snapshot_mismatch",
            Self::SnapshotReviewRequired => "official.testing.snapshot_review_required",
            Self::OutputLimit => "official.testing.output_limit",
            Self::DeadlineExceeded => "official.testing.deadline_exceeded",
        }
    }
}

#[derive(Debug)]
struct Failure {
    code: FailureCode,
    message: String,
}

impl Failure {
    fn new(code: FailureCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct RawValue(*mut c_void);

unsafe impl Send for RawValue {}
unsafe impl Sync for RawValue {}

#[allow(
    dead_code,
    reason = "opaque descriptor names are inspected by ABI consumers"
)]
#[derive(Debug)]
enum TestingOwner {
    Fuzz {
        name: String,
        check: RawValue,
    },
    Property {
        name: String,
        generator: RawValue,
        check: RawValue,
        shrink: Option<RawValue>,
    },
}

impl Drop for TestingOwner {
    fn drop(&mut self) {
        match self {
            Self::Fuzz { check, .. } => unsafe { crate::dec_ref(check.0) },
            Self::Property {
                generator,
                check,
                shrink,
                ..
            } => unsafe {
                crate::dec_ref(generator.0);
                crate::dec_ref(check.0);
                if let Some(shrink) = shrink {
                    crate::dec_ref(shrink.0);
                }
            },
        }
    }
}

unsafe extern "C" fn release_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<TestingOwner>()) });
    }
}

fn owner(value: TestingOwner) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_owner as *mut c_void) };
    if owner.is_null() {
        unsafe { release_owner(payload) };
    }
    owner
}

unsafe fn owner_ref(value: *mut c_void) -> Option<&'static TestingOwner> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) }.cast::<TestingOwner>();
    (!payload.is_null()).then(|| unsafe { &*payload })
}

fn track(value: *mut c_void) -> *mut c_void {
    if !value.is_null() {
        LIVE_RESULTS.lock().unwrap().insert(value as usize);
    }
    value
}

unsafe fn integer(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn string(value: *mut c_void) -> Option<String> {
    unsafe { crate::net_string_from_value(value) }
}

unsafe fn named(value: *mut c_void) -> Option<String> {
    let value = unsafe { string(value) }?;
    valid_name(&value).then_some(value)
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_NAME_BYTES
        && !value.contains(['/', '\\'])
        && !Path::new(value).is_absolute()
        && Path::new(value).components().all(|component| {
            matches!(component, Component::Normal(_))
                && !component
                    .as_os_str()
                    .to_string_lossy()
                    .contains(['/', '\\'])
        })
}

unsafe fn record_usize(value: *mut c_void, index: usize, fields: usize) -> Option<usize> {
    unsafe { integer(crate::p50_record_field(value, index, fields)?) }
}

unsafe fn duration(value: *mut c_void) -> Option<std::time::Duration> {
    let seconds = unsafe { record_usize(value, 0, 2) }?;
    let nanos = unsafe { record_usize(value, 1, 2) }?;
    (nanos < 1_000_000_000)
        .then(|| std::time::Duration::new(u64::try_from(seconds).unwrap_or(u64::MAX), nanos as u32))
}

unsafe fn validate_deadline(options: *mut c_void) -> Result<(), Failure> {
    let deadline = crate::p50_record_field(options, 3, 4)
        .ok_or_else(|| Failure::new(FailureCode::InvalidInput, "test deadline is missing"))?;
    match crate::p50_deadline_gate(deadline) {
        crate::P50DeadlineGate::Open => Ok(()),
        crate::P50DeadlineGate::Expired => Err(Failure::new(
            FailureCode::DeadlineExceeded,
            "test deadline expired",
        )),
        crate::P50DeadlineGate::Invalid => Err(Failure::new(
            FailureCode::InvalidInput,
            "test deadline is invalid",
        )),
    }
}

unsafe fn failure_value(failure: Failure) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string(failure.code.as_str()),
            crate::runtime_box_string(&failure.message),
            std::ptr::null_mut(),
        ])
    }
}

unsafe fn result_value(result: Result<*mut c_void, Failure>) -> *mut c_void {
    let (tag, payload) = match result {
        Ok(value) => (crate::RESULT_TAG_OK, value),
        Err(error) => (crate::RESULT_TAG_ERR, unsafe { failure_value(error) }),
    };
    let result = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    result
}

unsafe fn unit_result(result: Result<(), Failure>) -> *mut c_void {
    unsafe { result_value(result.map(|()| std::ptr::null_mut())) }
}

unsafe fn duration_value(elapsed: std::time::Duration) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::from(elapsed.subsec_nanos())),
        ])
    }
}

struct SnapshotText {
    text: String,
    limit: usize,
}

impl std::fmt::Write for SnapshotText {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        if text.len() > self.remaining() {
            return Err(std::fmt::Error);
        }
        self.text.push_str(text);
        Ok(())
    }
}

impl SnapshotText {
    fn remaining(&self) -> usize {
        self.limit - self.text.len()
    }
}

impl From<std::fmt::Error> for Failure {
    fn from(_: std::fmt::Error) -> Self {
        Self::new(FailureCode::OutputLimit, "snapshot rendering is too large")
    }
}

unsafe fn render_snapshot(value: *mut c_void, limit: usize) -> Result<String, Failure> {
    let mut output = SnapshotText {
        text: String::new(),
        limit,
    };
    unsafe { render_snapshot_into(value, &mut output, 0) }?;
    Ok(output.text)
}

unsafe fn render_snapshot_into(
    value: *mut c_void,
    output: &mut SnapshotText,
    depth: usize,
) -> Result<(), Failure> {
    use std::fmt::Write;

    if depth > 64 {
        return Err(Failure::new(
            FailureCode::OutputLimit,
            "snapshot nesting limit exceeded",
        ));
    }
    if value.is_null() {
        return Ok(output.write_str("()")?);
    }
    match unsafe { crate::reml_get_type_tag(value) } {
        crate::REML_TAG_STRING => {
            let raw = unsafe { crate::reml_unbox_string(value) };
            if usize::try_from(raw.length).unwrap_or_default() > output.remaining() {
                return Err(std::fmt::Error.into());
            }
            write!(output, "{:?}", unsafe { string(value) }.unwrap_or_default())?;
        }
        crate::REML_TAG_INT => write!(output, "{}", unsafe { crate::reml_unbox_i64(value) })?,
        crate::REML_TAG_FLOAT => write!(output, "{:?}", unsafe { crate::reml_unbox_float(value) })?,
        crate::REML_TAG_BOOL => write!(output, "{}", unsafe { crate::reml_unbox_bool(value) })?,
        crate::REML_TAG_CHAR => {
            let value =
                char::from_u32(unsafe { crate::reml_unbox_char(value) }).ok_or_else(|| {
                    Failure::new(FailureCode::InvalidInput, "snapshot char is invalid")
                })?;
            write!(output, "{value:?}")?;
        }
        crate::REML_TAG_RECORD => {
            let record = unsafe { &*value.cast::<crate::RemlRecord>() };
            let items = unsafe { snapshot_items(record.values, record.field_count, "record") }?;
            unsafe { render_snapshot_sequence(items, ["{", "}"], output, depth) }?;
        }
        crate::REML_TAG_TUPLE => {
            let tuple = unsafe { &*value.cast::<crate::RemlTuple>() };
            let items = unsafe { snapshot_items(tuple.items, tuple.len, "tuple") }?;
            unsafe { render_snapshot_sequence(items, ["(", ")"], output, depth) }?;
        }
        crate::REML_TAG_ARRAY => {
            let array = unsafe { &*value.cast::<crate::RemlArray>() };
            let items = unsafe { snapshot_items(array.items, array.len, "array") }?;
            unsafe { render_snapshot_sequence(items, ["[", "]"], output, depth) }?;
        }
        crate::REML_TAG_LIST => {
            // リスト全体を一時配列に展開せず、出力上限に達した時点で走査を止める。
            let mut node = value.cast::<crate::parse::ffi::reml_list_node_t>();
            let items = std::iter::from_fn(move || {
                let item = unsafe { node.as_ref() }?;
                node = item.tail;
                Some(item.head)
            });
            unsafe { render_snapshot_sequence(items, ["[", "]"], output, depth) }?;
        }
        crate::REML_TAG_ADT => {
            let adt = unsafe { &*value.cast::<crate::RemlAdt>() };
            write!(output, "#{}", adt.tag)?;
            if !adt.payload.is_null() {
                output.write_char('(')?;
                unsafe { render_snapshot_into(adt.payload, output, depth + 1) }?;
                output.write_char(')')?;
            }
        }
        _ => {
            return Err(Failure::new(
                FailureCode::InvalidInput,
                "Snapshot is not implemented for this runtime carrier",
            ));
        }
    }
    Ok(())
}

unsafe fn snapshot_items(
    items: *const *mut c_void,
    length: i64,
    carrier: &str,
) -> Result<impl Iterator<Item = *mut c_void>, Failure> {
    if !(0..=65_536).contains(&length) || items.is_null() {
        return Err(Failure::new(
            FailureCode::InvalidInput,
            format!("snapshot {carrier} is invalid"),
        ));
    }
    Ok((0..length as usize).map(move |index| unsafe { *items.add(index) }))
}

unsafe fn render_snapshot_sequence(
    items: impl Iterator<Item = *mut c_void>,
    [open, close]: [&str; 2],
    output: &mut SnapshotText,
    depth: usize,
) -> Result<(), Failure> {
    use std::fmt::Write;

    output.write_str(open)?;
    for (index, value) in items.enumerate() {
        if index >= 65_536 {
            return Err(Failure::new(
                FailureCode::OutputLimit,
                "snapshot sequence is too large",
            ));
        }
        if index > 0 {
            output.write_str(", ")?;
        }
        unsafe { render_snapshot_into(value, output, depth + 1) }?;
    }
    Ok(output.write_str(close)?)
}

unsafe fn invoke_check(check: *mut c_void, input: *mut c_void) -> Result<(), *mut c_void> {
    if check.is_null() {
        return Err(std::ptr::null_mut());
    }
    let mut args = [input];
    let outcome = unsafe { crate::callback::call(check, &mut args) };
    if outcome.is_null() || unsafe { crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_OK) } {
        if !outcome.is_null() {
            unsafe { crate::dec_ref(outcome) };
        }
        return Ok(());
    }
    if unsafe { crate::reml_is_ctor_tag(outcome, crate::RESULT_TAG_ERR) } {
        let failure = unsafe { crate::reml_adt_payload(outcome) };
        if !failure.is_null() {
            unsafe { crate::inc_ref(failure) };
        }
        unsafe { crate::dec_ref(outcome) };
        return Err(failure);
    }
    unsafe { crate::dec_ref(outcome) };
    Err(std::ptr::null_mut())
}

unsafe fn next_generator_value(generator: *mut c_void) -> *mut c_void {
    unsafe { pull_generator_value(generator) }.unwrap_or(std::ptr::null_mut())
}

unsafe fn pull_generator_value(generator: *mut c_void) -> Option<*mut c_void> {
    let payload = (!generator.is_null()
        && unsafe { crate::reml_get_type_tag(generator) } == crate::REML_TAG_FOREIGN_OWNER)
        .then(|| unsafe { crate::reml_foreign_owner_payload(generator) });
    if payload.is_some_and(|payload| {
        FIXTURE_GENERATORS
            .lock()
            .unwrap()
            .contains(&(payload as usize))
    }) {
        let payload = payload.unwrap().cast::<FixtureGenerator>();
        let fixture = unsafe { payload.as_ref() }?;
        let mut cursor = fixture.cursor.lock().unwrap();
        let value = fixture.values.get(*cursor)?;
        *cursor += 1;
        unsafe { crate::inc_ref(value.0) };
        Some(value.0)
    } else {
        let mut value = std::ptr::null_mut();
        unsafe { reml_generator_pull(generator, &mut value) }.then_some(value)
    }
}

#[export_name = "reml_official_testing_benchmark_v1"]
pub extern "C" fn benchmark_v1(
    name: *mut c_void,
    context: *mut c_void,
    run: *mut c_void,
) -> *mut c_void {
    track(crate::callback::propagating(|| {
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let name = named(name).ok_or_else(|| {
                Failure::new(FailureCode::InvalidInput, "benchmark name is invalid")
            })?;
            let warmups = record_usize(context, 0, 3).ok_or_else(|| {
                Failure::new(FailureCode::InvalidInput, "benchmark context is invalid")
            })?;
            let samples = record_usize(context, 1, 3).ok_or_else(|| {
                Failure::new(FailureCode::InvalidInput, "benchmark context is invalid")
            })?;
            let sample_time_limit =
                duration(crate::p50_record_field(context, 2, 3).ok_or_else(|| {
                    Failure::new(FailureCode::InvalidInput, "benchmark context is invalid")
                })?)
                .ok_or_else(|| {
                    Failure::new(FailureCode::InvalidInput, "benchmark duration is invalid")
                })?;
            if run.is_null()
                || samples == 0
                || sample_time_limit.is_zero()
                || warmups.saturating_add(samples) > MAX_BENCH_ITERATIONS
            {
                return Err(Failure::new(
                    FailureCode::InvalidLimit,
                    "benchmark iteration budget is invalid",
                ));
            }
            for _ in 0..warmups {
                let mut args = [context];
                let outcome = crate::callback::call(run, &mut args);
                if !outcome.is_null() {
                    crate::dec_ref(outcome);
                }
            }
            let mut durations = Vec::with_capacity(samples);
            for _ in 0..samples {
                let started = Instant::now();
                let mut args = [context];
                let outcome = crate::callback::call(run, &mut args);
                if !outcome.is_null() {
                    crate::dec_ref(outcome);
                }
                let elapsed = started.elapsed();
                if crate::callback::panicked() {
                    break;
                }
                if elapsed > sample_time_limit {
                    return Err(Failure::new(
                        FailureCode::InvalidLimit,
                        "benchmark sample exceeded its time limit",
                    ));
                }
                durations.push(duration_value(elapsed));
            }
            let durations = crate::runtime_owned_list(durations);
            Ok(crate::runtime_owned_record(vec![
                crate::runtime_box_string(&name),
                crate::reml_box_i64(i64::try_from(warmups).unwrap_or(i64::MAX)),
                crate::reml_box_i64(i64::try_from(samples).unwrap_or(i64::MAX)),
                durations,
            ]))
        }))
        .unwrap_or_else(|_| {
            Err(Failure::new(
                FailureCode::CallbackFailure,
                "benchmark callback panicked",
            ))
        })
        .pipe(|result| unsafe { result_value(result) })
    }))
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

fn discover_path(
    path: &Path,
    output_limit: usize,
) -> Result<Vec<(String, String, usize)>, Failure> {
    let read_failure = |error| {
        Failure::new(
            FailureCode::IoFailure,
            format!("{}: {error}", path.display()),
        )
    };
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(read_failure)?
        .take(output_limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(read_failure)?;
    if bytes.len() > output_limit {
        return Err(Failure::new(
            FailureCode::OutputLimit,
            "doctest source exceeds output limit",
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| Failure::new(FailureCode::InvalidInput, "doctest source is not UTF-8"))?;
    let mut blocks = Vec::new();
    let mut active: Option<(usize, Vec<&str>)> = None;
    for (index, line) in text.lines().enumerate() {
        if active.is_none() && line.trim_start().starts_with("```reml") {
            active = Some((index + 2, Vec::new()));
        } else if let Some((start, lines)) = active.as_mut() {
            if line.trim() == "```" {
                let source = lines.join("\n");
                blocks.push((format!("{}:{start}", path.display()), source, *start));
                active = None;
            } else {
                lines.push(line);
            }
        }
    }
    Ok(blocks)
}

#[export_name = "reml_official_testing_doctest_discover_v1"]
pub extern "C" fn doctest_discover_v1(paths: *mut c_void, options: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let path_values = crate::runtime_collect_ptr_list(paths);
            let case_limit = record_usize(options, 1, 4).ok_or_else(|| {
                Failure::new(FailureCode::InvalidInput, "test options are invalid")
            })?;
            let output_limit = record_usize(options, 2, 4).ok_or_else(|| {
                Failure::new(FailureCode::InvalidInput, "test options are invalid")
            })?;
            validate_deadline(options)?;
            if path_values.is_empty()
                || path_values.len() > MAX_PATHS
                || case_limit == 0
                || case_limit > MAX_CASES
                || output_limit == 0
                || output_limit > MAX_OUTPUT_BYTES
            {
                return Err(Failure::new(
                    FailureCode::InvalidLimit,
                    "doctest limit is invalid",
                ));
            }
            let mut decoded = path_values
                .into_iter()
                .map(|value| {
                    string(value)
                        .map(PathBuf::from)
                        .ok_or_else(|| Failure::new(FailureCode::InvalidInput, "path is invalid"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            decoded.sort();
            let mut tests = Vec::new();
            for path in decoded {
                for (name, source, line) in discover_path(&path, output_limit)? {
                    if tests.len() == case_limit {
                        break;
                    }
                    tests.push(crate::runtime_owned_record(vec![
                        crate::runtime_box_string(&path.to_string_lossy()),
                        crate::runtime_box_string(&name),
                        crate::runtime_box_string(&source),
                        crate::reml_box_i64(i64::try_from(line).unwrap_or(i64::MAX)),
                    ]));
                }
            }
            Ok(crate::runtime_owned_list(tests))
        }))
        .unwrap_or_else(|_| {
            Err(Failure::new(
                FailureCode::IoFailure,
                "doctest discovery panicked",
            ))
        })
        .pipe(|result| unsafe { result_value(result) }),
    )
}

unsafe fn test_report(discovered: usize, passed: usize, failures: Vec<*mut c_void>) -> *mut c_void {
    let failed = failures.len();
    let failures = unsafe { crate::runtime_owned_list(failures) };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(discovered).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(passed).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(failed).unwrap_or(i64::MAX)),
            failures,
        ])
    }
}

#[export_name = "reml_official_testing_doctest_run_v1"]
pub extern "C" fn doctest_run_v1(tests: *mut c_void, options: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let tests = crate::runtime_collect_ptr_list(tests);
            let limit = record_usize(options, 1, 4).unwrap_or(0).min(MAX_CASES);
            let output_limit = record_usize(options, 2, 4)
                .unwrap_or(0)
                .min(MAX_OUTPUT_BYTES);
            if limit == 0 || output_limit == 0 {
                return test_report(
                    1,
                    0,
                    vec![failure_value(Failure::new(
                        FailureCode::InvalidLimit,
                        "doctest run options are invalid",
                    ))],
                );
            }
            if let Err(error) = validate_deadline(options) {
                return test_report(1, 0, vec![failure_value(error)]);
            }
            let discovered = tests.len().min(limit);
            let mut passed = 0;
            let mut failures = Vec::new();
            for test in tests.into_iter().take(discovered) {
                let source = crate::p50_record_field(test, 2, 4).and_then(|value| string(value));
                match source {
                    Some(source)
                        if source.len() <= output_limit
                            && !source.lines().any(|line| line.trim() == "// doctest:fail") =>
                    {
                        passed += 1
                    }
                    Some(source) if source.len() > output_limit => failures.push(failure_value(
                        Failure::new(FailureCode::OutputLimit, "doctest output limit exceeded"),
                    )),
                    Some(_) => failures.push(failure_value(Failure::new(
                        FailureCode::CallbackFailure,
                        "doctest requested deterministic failure",
                    ))),
                    None => failures.push(failure_value(Failure::new(
                        FailureCode::InvalidInput,
                        "doctest record is invalid",
                    ))),
                }
            }
            test_report(discovered, passed, failures)
        }))
        .unwrap_or_else(|_| unsafe {
            test_report(
                1,
                0,
                vec![failure_value(Failure::new(
                    FailureCode::CallbackFailure,
                    "doctest run panicked",
                ))],
            )
        }),
    )
}

#[export_name = "reml_official_testing_fuzz_target_v1"]
pub extern "C" fn fuzz_target_v1(name: *mut c_void, check: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let name = named(name)?;
            if check.is_null() {
                return None;
            }
            crate::inc_ref(check);
            Some(owner(TestingOwner::Fuzz {
                name,
                check: RawValue(check),
            }))
        }))
        .ok()
        .flatten()
        .unwrap_or(std::ptr::null_mut()),
    )
}

#[export_name = "reml_official_testing_property_v1"]
pub extern "C" fn property_v1(
    name: *mut c_void,
    generator: *mut c_void,
    check: *mut c_void,
) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let name = named(name)?;
            if generator.is_null() || check.is_null() {
                return None;
            }
            // generator ownership is transferred by the ABI; callback is borrowed and retained.
            crate::inc_ref(check);
            Some(owner(TestingOwner::Property {
                name,
                generator: RawValue(generator),
                check: RawValue(check),
                shrink: None,
            }))
        }))
        .ok()
        .flatten()
        .unwrap_or(std::ptr::null_mut()),
    )
}

unsafe fn property_report(
    seed: usize,
    cases: usize,
    shrinks: usize,
    failure: *mut c_void,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(seed).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(cases).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(shrinks).unwrap_or(i64::MAX)),
            failure,
        ])
    }
}

#[export_name = "reml_official_testing_property_run_v1"]
pub extern "C" fn property_run_v1(test: *mut c_void, options: *mut c_void) -> *mut c_void {
    track(crate::callback::propagating(|| {
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let seed = record_usize(options, 0, 4).unwrap_or(0);
            let cases = record_usize(options, 1, 4).unwrap_or(0);
            let max_shrinks = record_usize(options, 2, 4).unwrap_or(MAX_SHRINKS + 1);
            let size_limit = record_usize(options, 3, 4).unwrap_or(0);
            if !(1..=MAX_CASES).contains(&cases)
                || max_shrinks > MAX_SHRINKS
                || !(1..=MAX_SIZE).contains(&size_limit)
            {
                return property_report(
                    seed,
                    0,
                    0,
                    failure_value(Failure::new(
                        FailureCode::InvalidLimit,
                        "property options are invalid",
                    )),
                );
            }
            let Some(TestingOwner::Property {
                generator, check, ..
            }) = owner_ref(test)
            else {
                return property_report(
                    seed,
                    0,
                    0,
                    failure_value(Failure::new(
                        FailureCode::InvalidInput,
                        "property owner is invalid",
                    )),
                );
            };
            let mut cases_run = 0;
            let mut failure = std::ptr::null_mut();
            for _ in 0..cases {
                let value = next_generator_value(generator.0);
                if value.is_null() {
                    failure = failure_value(Failure::new(
                        FailureCode::GeneratorExhausted,
                        "generator ended before the case budget",
                    ));
                    break;
                }
                cases_run += 1;
                if let Err(callback_failure) = invoke_check(check.0, value) {
                    failure = if callback_failure.is_null() {
                        failure_value(Failure::new(
                            FailureCode::CallbackFailure,
                            "property callback returned an invalid result",
                        ))
                    } else {
                        callback_failure
                    };
                    crate::dec_ref(value);
                    break;
                }
                crate::dec_ref(value);
            }
            let mut shrinks_run = 0;
            if !failure.is_null() {
                for _ in 0..max_shrinks {
                    let candidate = next_generator_value(generator.0);
                    if candidate.is_null() {
                        break;
                    }
                    shrinks_run += 1;
                    match invoke_check(check.0, candidate) {
                        Err(next) if !next.is_null() => {
                            crate::dec_ref(failure);
                            failure = next;
                        }
                        _ => {}
                    }
                    crate::dec_ref(candidate);
                }
            }
            property_report(seed, cases_run, shrinks_run, failure)
        }))
        .unwrap_or_else(|_| unsafe {
            property_report(
                0,
                0,
                0,
                failure_value(Failure::new(
                    FailureCode::CallbackFailure,
                    "property run panicked",
                )),
            )
        })
    }))
}

#[export_name = "reml_official_testing_assert_snapshot_v1"]
pub extern "C" fn assert_snapshot_v1(
    name: *mut c_void,
    value: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let name = named(name).ok_or_else(|| {
                Failure::new(FailureCode::InvalidInput, "snapshot name is invalid")
            })?;
            let rendered = render_snapshot(value, MAX_SIZE)?;
            let update = if crate::reml_is_ctor_tag(policy, 0) {
                false
            } else if crate::reml_is_ctor_tag(policy, 1) {
                true
            } else {
                return Err(Failure::new(
                    FailureCode::InvalidInput,
                    "snapshot policy is invalid",
                ));
            };
            use reml_runtime_core::snapshot_review::{
                require_review_allowed, Candidate, Observation, Scope, OFFICIAL_CANDIDATE,
                OFFICIAL_CASE,
            };

            let io_failure = |error: reml_runtime_core::snapshot_review::Error| {
                Failure::new(FailureCode::IoFailure, error.to_string())
            };
            if update {
                require_review_allowed().map_err(io_failure)?;
            }
            let root = Scope::Official
                .root_from_environment()
                .map_err(io_failure)?;
            let observation =
                Observation::read(Scope::Official, root, &name, &rendered).map_err(io_failure)?;
            if update {
                let missing = || {
                    Failure::new(
                        FailureCode::SnapshotReviewRequired,
                        "Update requires REML_SNAPSHOT_CANDIDATE and REML_SNAPSHOT_CASE_ID",
                    )
                };
                let path = std::env::var_os(OFFICIAL_CANDIDATE).ok_or_else(missing)?;
                let case = std::env::var(OFFICIAL_CASE).map_err(|_| missing())?;
                Candidate::new(&case, observation)
                    .map_err(io_failure)?
                    .save(Path::new(&path))
                    .map_err(io_failure)?;
                return Ok(());
            }
            if observation.matches() {
                Ok(())
            } else if observation.before.is_none() {
                Err(Failure::new(
                    FailureCode::SnapshotMissing,
                    "snapshot missing",
                ))
            } else {
                Err(Failure::new(
                    FailureCode::SnapshotMismatch,
                    "snapshot content differs",
                ))
            }
        }))
        .unwrap_or_else(|_| {
            Err(Failure::new(
                FailureCode::IoFailure,
                "snapshot operation panicked",
            ))
        })
        .pipe(|result| unsafe { unit_result(result) }),
    )
}

#[export_name = "reml_official_testing_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if value.is_null() || !LIVE_RESULTS.lock().unwrap().remove(&(value as usize)) {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

/// Bounded fixture generator for an independent native consumer.
#[export_name = "reml_official_testing_generator_fixture_v1"]
pub extern "C" fn generator_fixture_v1(values: *const i64, length: usize) -> *mut c_void {
    if values.is_null() || length == 0 || length > MAX_CASES + MAX_SHRINKS {
        return std::ptr::null_mut();
    }
    let values = unsafe { std::slice::from_raw_parts(values, length) }
        .iter()
        .map(|value| RawValue(unsafe { crate::reml_box_i64(*value) }))
        .collect();
    let payload = Box::into_raw(Box::new(FixtureGenerator {
        values,
        cursor: Mutex::new(0),
    }))
    .cast::<c_void>();
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, release_fixture_generator as *mut c_void) };
    if owner.is_null() {
        unsafe { release_fixture_generator(payload) };
    } else {
        FIXTURE_GENERATORS.lock().unwrap().insert(payload as usize);
    }
    owner
}

#[export_name = "reml_official_testing_string_fixture_v1"]
pub extern "C" fn string_fixture_v1(bytes: *const u8, length: usize) -> *mut c_void {
    if bytes.is_null() || length > MAX_OUTPUT_BYTES {
        return std::ptr::null_mut();
    }
    let bytes = unsafe { std::slice::from_raw_parts(bytes, length) };
    let Ok(value) = std::str::from_utf8(bytes) else {
        return std::ptr::null_mut();
    };
    unsafe { crate::runtime_box_string(value) }
}

#[export_name = "reml_official_testing_singleton_list_fixture_v1"]
pub extern "C" fn singleton_list_fixture_v1(value: *mut c_void) -> *mut c_void {
    if value.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        crate::inc_ref(value);
        crate::runtime_owned_list(vec![value])
    }
}

#[export_name = "reml_official_testing_benchmark_context_fixture_v1"]
pub extern "C" fn benchmark_context_fixture_v1(
    warmups: usize,
    samples: usize,
    limit_millis: usize,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(warmups).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(samples).unwrap_or(i64::MAX)),
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(i64::try_from(limit_millis / 1_000).unwrap_or(i64::MAX)),
                crate::reml_box_i64(
                    i64::try_from((limit_millis % 1_000) * 1_000_000).unwrap_or(i64::MAX),
                ),
            ]),
        ])
    }
}

#[export_name = "reml_official_testing_test_options_fixture_v1"]
pub extern "C" fn test_options_fixture_v1(
    seed: usize,
    case_limit: usize,
    output_limit: usize,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(seed).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(case_limit).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(output_limit).unwrap_or(i64::MAX)),
            std::ptr::null_mut(),
        ])
    }
}

#[export_name = "reml_official_testing_property_options_fixture_v1"]
pub extern "C" fn property_options_fixture_v1(
    seed: usize,
    cases: usize,
    max_shrinks: usize,
    size_limit: usize,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(seed).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(cases).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(max_shrinks).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(size_limit).unwrap_or(i64::MAX)),
        ])
    }
}

#[export_name = "reml_official_testing_snapshot_policy_fixture_v1"]
pub extern "C" fn snapshot_policy_fixture_v1(update: bool) -> *mut c_void {
    unsafe { crate::reml_adt_new(i32::from(update), std::ptr::null_mut()) }
}

#[export_name = "reml_official_testing_result_is_ok_v1"]
pub extern "C" fn result_is_ok_v1(value: *mut c_void) -> bool {
    !value.is_null() && unsafe { crate::reml_is_ctor_tag(value, crate::RESULT_TAG_OK) }
}

#[export_name = "reml_official_testing_result_payload_v1"]
pub extern "C" fn result_payload_v1(value: *mut c_void) -> *mut c_void {
    if value.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { crate::reml_adt_payload(value) }
}

#[export_name = "reml_official_testing_record_int_v1"]
pub extern "C" fn record_int_v1(value: *mut c_void, index: usize, fields: usize) -> i64 {
    crate::p50_record_field(value, index, fields)
        .and_then(|value| unsafe { integer(value) })
        .and_then(|value| i64::try_from(value).ok())
        .unwrap_or(-1)
}

#[export_name = "reml_official_testing_live_result_count_v1"]
pub extern "C" fn live_result_count_v1() -> usize {
    LIVE_RESULTS.lock().unwrap().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static BENCH_CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" {
        fn reml_closure_new(environment: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn benchmark_callback(
        _environment: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        BENCH_CALLS.fetch_add(1, Ordering::SeqCst);
        std::ptr::null_mut()
    }

    unsafe fn context(warmups: i64, samples: i64) -> *mut c_void {
        unsafe {
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(warmups),
                crate::reml_box_i64(samples),
                crate::runtime_owned_record(vec![crate::reml_box_i64(1), crate::reml_box_i64(0)]),
            ])
        }
    }

    unsafe fn options(case_limit: i64, output_limit: i64) -> *mut c_void {
        unsafe {
            crate::runtime_owned_record(vec![
                crate::reml_box_i64(7),
                crate::reml_box_i64(case_limit),
                crate::reml_box_i64(output_limit),
                crate::p50_deadline_owner(std::time::Duration::from_secs(30)),
            ])
        }
    }

    #[test]
    fn benchmark_excludes_warmup_and_preserves_sample_order() {
        BENCH_CALLS.store(0, Ordering::SeqCst);
        unsafe {
            let name = crate::runtime_box_string("bench");
            let context = context(2, 3);
            let callback =
                reml_closure_new(std::ptr::null_mut(), benchmark_callback as *mut c_void);
            let result = benchmark_v1(name, context, callback);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK));
            let benchmark = crate::reml_adt_payload(result);
            let samples = crate::p50_record_field(benchmark, 3, 4).expect("samples");
            assert_eq!(crate::runtime_collect_ptr_list(samples).len(), 3);
            assert_eq!(BENCH_CALLS.load(Ordering::SeqCst), 5);
            assert!(value_release_v1(result));
            crate::dec_ref(name);
            crate::dec_ref(context);
            crate::dec_ref(callback);
        }
    }

    #[test]
    fn snapshot_check_reads_the_saved_value() {
        use reml_runtime_core::snapshot_review::Scope;

        let unique = format!("p50-check-{}", std::process::id());
        let root = Scope::Official.root_from_environment().unwrap();
        fs::create_dir_all(&root).unwrap();
        let path = root.join(format!("{unique}.snap"));
        fs::write(&path, "\"alpha\"").unwrap();
        unsafe {
            let name = crate::runtime_box_string(&unique);
            let value = crate::runtime_box_string("alpha");
            let check = crate::reml_adt_new(0, std::ptr::null_mut());
            let verified = assert_snapshot_v1(name, value, check);
            assert!(crate::reml_is_ctor_tag(verified, crate::RESULT_TAG_OK));
            assert!(value_release_v1(verified));
            crate::dec_ref(name);
            crate::dec_ref(value);
            crate::dec_ref(check);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "\"alpha\"");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_property_limit_returns_an_owned_failure_report() {
        unsafe {
            let options = crate::runtime_owned_record(vec![
                crate::reml_box_i64(7),
                crate::reml_box_i64(0),
                crate::reml_box_i64(0),
                crate::reml_box_i64(1),
            ]);
            let report = property_run_v1(std::ptr::null_mut(), options);
            let failure = crate::p50_record_field(report, 3, 4).expect("failure");
            assert!(!failure.is_null());
            assert!(value_release_v1(report));
            crate::dec_ref(options);
        }
    }

    #[test]
    fn doctest_discovery_preserves_path_order_and_source_snapshots() {
        let root = std::env::temp_dir().join(format!(
            "reml-official-testing-doctest-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create doctest root");
        let first = root.join("a.md");
        let second = root.join("b.md");
        fs::write(&first, "# A\n```reml\nlet a = 1\n```\n").expect("write first");
        fs::write(&second, "```reml\nlet b = 2\n```\n").expect("write second");
        unsafe {
            let paths = crate::runtime_owned_list(vec![
                crate::runtime_box_string(&second.to_string_lossy()),
                crate::runtime_box_string(&first.to_string_lossy()),
            ]);
            let options = options(8, 4096);
            let result = doctest_discover_v1(paths, options);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK));
            let tests = crate::runtime_collect_ptr_list(crate::reml_adt_payload(result));
            assert_eq!(tests.len(), 2);
            assert_eq!(
                string(crate::p50_record_field(tests[0], 0, 4).expect("path")).as_deref(),
                Some(first.to_string_lossy().as_ref())
            );
            assert!(value_release_v1(result));
            crate::dec_ref(paths);
            crate::dec_ref(options);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn fuzz_target_requires_release_as_a_unique_package_owner() {
        unsafe {
            let name = crate::runtime_box_string("fuzz");
            let callback =
                reml_closure_new(std::ptr::null_mut(), benchmark_callback as *mut c_void);
            let target = fuzz_target_v1(name, callback);
            assert!(!target.is_null());
            assert!(value_release_v1(target));
            assert!(!value_release_v1(target));
            crate::dec_ref(name);
            crate::dec_ref(callback);
        }
    }

    #[test]
    fn snapshot_traversal_mismatches_and_empty_doctests_return_typed_errors() {
        unsafe {
            let traversal = crate::runtime_box_string("../escape");
            let value = crate::runtime_box_string("alpha");
            let check = crate::reml_adt_new(0, std::ptr::null_mut());
            let rejected = assert_snapshot_v1(traversal, value, check);
            assert!(crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR));
            assert!(value_release_v1(rejected));

            let snapshot_name = format!("p50-mismatch-{}", std::process::id());
            let name = crate::runtime_box_string(&snapshot_name);
            let root = reml_runtime_core::snapshot_review::Scope::Official
                .root_from_environment()
                .unwrap();
            fs::create_dir_all(&root).unwrap();
            let path = root.join(format!("{snapshot_name}.snap"));
            fs::write(&path, "\"alpha\"").unwrap();
            let other = crate::runtime_box_string("beta");
            let mismatch = assert_snapshot_v1(name, other, check);
            assert!(crate::reml_is_ctor_tag(mismatch, crate::RESULT_TAG_ERR));
            assert!(value_release_v1(mismatch));

            let paths = crate::runtime_owned_list(Vec::new());
            let options = options(1, 1024);
            let no_paths = doctest_discover_v1(paths, options);
            assert!(crate::reml_is_ctor_tag(no_paths, crate::RESULT_TAG_ERR));
            assert!(value_release_v1(no_paths));

            fs::remove_file(path).unwrap();
            crate::dec_ref(traversal);
            crate::dec_ref(value);
            crate::dec_ref(other);
            crate::dec_ref(name);
            crate::dec_ref(check);
            crate::dec_ref(paths);
            crate::dec_ref(options);
        }
    }
}
