//! Minimal implementation of `std.test`.
//! Stores snapshots in process memory. Filesystem integration is planned for a later phase.

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::{Map as JsonMap, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::io::Write;
use std::panic::{AssertUnwindSafe, UnwindSafe};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::audit::{AuditEnvelope, AuditEvent, AuditEventKind};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic};

/// Default maximum snapshot size in bytes.
const DEFAULT_SNAPSHOT_MAX_BYTES: usize = 1024 * 1024;
/// Audit version of the snapshot hash algorithm.
pub(crate) const SNAPSHOT_HASH_VERSION: &str = "fnv1a64-v1";

/// Entry point for the `std.test` DSL.
pub mod dsl;

/// In-process store indexed by snapshot name.
type SnapshotStore = HashMap<String, SnapshotEntry>;

/// In-process snapshot storage.
static SNAPSHOTS: Lazy<Mutex<SnapshotStore>> = Lazy::new(|| Mutex::new(HashMap::new()));
/// Temporary buffer for audit events produced by tests.
static TEST_AUDIT_EVENTS: Lazy<Mutex<Vec<AuditEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));
/// Temporary buffer for diagnostics produced by tests.
static TEST_DIAGNOSTICS: Lazy<Mutex<Vec<GuardDiagnostic>>> = Lazy::new(|| Mutex::new(Vec::new()));
/// Temporary buffer for structured per-case events.
static TEST_EVENTS: Lazy<Mutex<Vec<TestEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));
static TEST_NAMESPACE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static SNAPSHOT_NAMESPACES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Guard that restores the thread-local snapshot namespace when the scope ends.
#[derive(Debug)]
pub struct TestIsolationGuard {
    namespace: String,
}

impl TestIsolationGuard {
    /// Starts a unique snapshot namespace.
    pub fn begin(label: impl AsRef<str>) -> Self {
        let sequence = TEST_NAMESPACE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let namespace = format!("{}::{sequence}", label.as_ref());
        SNAPSHOT_NAMESPACES.with(|namespaces| namespaces.borrow_mut().push(namespace.clone()));
        Self { namespace }
    }

    /// Returns the current namespace.
    pub fn namespace(&self) -> &str {
        &self.namespace
    }
}

impl Drop for TestIsolationGuard {
    fn drop(&mut self) {
        SNAPSHOT_NAMESPACES.with(|namespaces| {
            let mut namespaces = namespaces.borrow_mut();
            debug_assert_eq!(namespaces.last(), Some(&self.namespace));
            namespaces.pop();
        });
        let prefix = format!("{}::", self.namespace);
        let mut snapshots = SNAPSHOTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        snapshots.retain(|key, _| !key.starts_with(&prefix));
        drop(snapshots);

        TEST_AUDIT_EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|event| {
                event
                    .extensions
                    .get("test.isolation.namespace")
                    .and_then(Value::as_str)
                    != Some(self.namespace.as_str())
            });
        TEST_DIAGNOSTICS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|diagnostic| {
                diagnostic
                    .extensions
                    .get("test.isolation.namespace")
                    .and_then(Value::as_str)
                    != Some(self.namespace.as_str())
            });
        TEST_EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|event| !event.case.starts_with(&prefix));
    }
}

fn current_test_namespace() -> Option<String> {
    SNAPSHOT_NAMESPACES.with(|namespaces| namespaces.borrow().last().cloned())
}

fn namespaced_snapshot_key(name: String) -> String {
    current_test_namespace()
        .map(|namespace| format!("{namespace}::{name}"))
        .unwrap_or(name)
}

/// Result type for the test API.
pub type TestResult = Result<(), TestError>;

/// Stable per-case event passed to the test runner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TestEvent {
    /// schema version.
    pub schema_version: u32,
    /// Case name.
    pub case: String,
    /// `passed` or `failed`.
    pub status: String,
    /// Execution engine supplied by the driver through an environment variable.
    pub engine: String,
    /// Failure diagnostic code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_code: Option<String>,
    /// Source-level representation of the actual value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    /// Source-level representation of the expected value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Source-level representation of the span or offset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<String>,
}

impl TestEvent {
    fn passed(case: String) -> Self {
        Self {
            schema_version: 1,
            case,
            status: "passed".into(),
            engine: current_test_engine(),
            diagnostic_code: None,
            actual: None,
            expected: None,
            span: None,
        }
    }

    fn failed(case: &str, error: &TestError) -> Self {
        Self {
            schema_version: 1,
            case: case.into(),
            status: "failed".into(),
            engine: current_test_engine(),
            diagnostic_code: Some(error.diagnostic_code().into()),
            actual: error.context.get("actual").cloned(),
            expected: error.context.get("expected").cloned(),
            span: error
                .context
                .get("span")
                .or_else(|| error.context.get("at"))
                .cloned(),
        }
    }
}

fn current_test_engine() -> String {
    std::env::var("REML_EXECUTION_ENGINE").unwrap_or_else(|_| "unknown".into())
}

/// Error returned by `std.test`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestError {
    /// Error kind.
    pub kind: TestErrorKind,
    /// Human-readable message.
    pub message: String,
    /// Additional key-value context.
    pub context: BTreeMap<String, String>,
    /// Failure causes retained alongside the primary error.
    pub causes: Vec<TestFailureCause>,
}

/// Individual failure from the test body or artifact sink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestFailureCause {
    /// Phase such as `body.panic`, `sink.open`, `sink.write`, or `sink.flush`.
    pub phase: String,
    /// Owned message preserving the panic payload or I/O error.
    pub message: String,
}

impl TestError {
    /// Creates an error from its kind and message.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{TestError, TestErrorKind};
    ///
    /// let err = TestError::new(TestErrorKind::AssertionFailed, "oops");
    /// assert_eq!(err.kind, TestErrorKind::AssertionFailed);
    /// ```
    pub fn new(kind: TestErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            context: BTreeMap::new(),
            causes: Vec::new(),
        }
    }

    /// Adds an entry to the error context.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{TestError, TestErrorKind};
    ///
    /// let err = TestError::new(TestErrorKind::AssertionFailed, "oops")
    ///     .with_context("case", "a-1");
    /// assert_eq!(err.context.get("case").unwrap(), "a-1");
    /// ```
    pub fn with_context(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.context.insert(key.into(), value.into());
        self
    }

    /// Adds the case name to the error context.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{TestError, TestErrorKind};
    ///
    /// let err = TestError::new(TestErrorKind::AssertionFailed, "oops")
    ///     .with_case_name("case-a");
    /// assert_eq!(err.context.get("case_name").unwrap(), "case-a");
    /// ```
    pub fn with_case_name(self, case_name: impl Into<String>) -> Self {
        self.with_context("case_name", case_name)
    }

    /// Appends a failure cause while retaining existing causes.
    pub fn with_cause(mut self, phase: impl Into<String>, message: impl Into<String>) -> Self {
        self.causes.push(TestFailureCause {
            phase: phase.into(),
            message: message.into(),
        });
        self.context
            .insert("failure_count".into(), self.causes.len().to_string());
        self
    }

    fn diagnostic_code(&self) -> &'static str {
        match self.kind {
            TestErrorKind::Panic => "test.panic",
            TestErrorKind::ArtifactSinkFailure => "test.artifact_sink_failed",
            _ => "test.failed",
        }
    }

    /// Converts the error to a guard diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{TestError, TestErrorKind};
    ///
    /// let err = TestError::new(TestErrorKind::AssertionFailed, "oops");
    /// let diagnostic = err.to_diagnostic();
    /// assert_eq!(diagnostic.code, "test.failed");
    /// ```
    pub fn to_diagnostic(&self) -> GuardDiagnostic {
        let mut extensions = JsonMap::new();
        for field in ["actual", "expected"] {
            if let Some(value) = self.context.get(field) {
                extensions.insert(field.into(), Value::String(value.clone()));
            }
        }
        let mut test_payload = JsonMap::new();
        if let Some(case_name) = self.context.get("case_name") {
            test_payload.insert("case_name".into(), Value::String(case_name.clone()));
        }
        if !test_payload.is_empty() {
            extensions.insert("test".into(), Value::Object(test_payload));
        }
        GuardDiagnostic {
            code: self.diagnostic_code(),
            domain: "test",
            severity: DiagnosticSeverity::Error,
            message: self.message.clone(),
            notes: Vec::new(),
            extensions,
            audit_metadata: JsonMap::new(),
        }
    }
}

/// Test failure kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestErrorKind {
    /// Assertion values differ.
    AssertionFailed,
    /// Snapshot content differs.
    SnapshotMismatch,
    /// The snapshot has not been recorded.
    SnapshotMissing,
    /// Internal test harness failure.
    HarnessFailure,
    /// The fuzz test panicked.
    FuzzCrash,
    /// The ordinary test body panicked.
    Panic,
    /// A test artifact sink, such as JSONL, failed.
    ArtifactSinkFailure,
}

/// Snapshot policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotPolicy {
    /// Verification, update, or record mode.
    pub mode: SnapshotMode,
    /// Whether to normalize text.
    pub normalize: bool,
    /// Maximum snapshot size in bytes.
    pub max_bytes: usize,
}

impl SnapshotPolicy {
    /// Returns the default verification policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::SnapshotPolicy;
    ///
    /// let policy = SnapshotPolicy::verify();
    /// assert!(policy.normalize);
    /// ```
    pub fn verify() -> Self {
        Self {
            mode: SnapshotMode::Verify,
            normalize: true,
            max_bytes: DEFAULT_SNAPSHOT_MAX_BYTES,
        }
    }

    /// Returns the default update policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{SnapshotMode, SnapshotPolicy};
    ///
    /// let policy = SnapshotPolicy::update();
    /// assert_eq!(policy.mode, SnapshotMode::Update);
    /// ```
    pub fn update() -> Self {
        Self {
            mode: SnapshotMode::Update,
            normalize: true,
            max_bytes: DEFAULT_SNAPSHOT_MAX_BYTES,
        }
    }

    /// Returns the default recording policy.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{SnapshotMode, SnapshotPolicy};
    ///
    /// let policy = SnapshotPolicy::record();
    /// assert_eq!(policy.mode, SnapshotMode::Record);
    /// ```
    pub fn record() -> Self {
        Self {
            mode: SnapshotMode::Record,
            normalize: true,
            max_bytes: DEFAULT_SNAPSHOT_MAX_BYTES,
        }
    }
}

/// Snapshot update mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotMode {
    /// Verifies a match against an existing snapshot.
    Verify,
    /// Updates an existing snapshot.
    Update,
    /// Records a snapshot when none exists.
    Record,
}

/// Test case.
pub struct TestCase {
    /// Case name.
    pub name: String,
    /// Function that executes the test body.
    pub body: Box<dyn Fn() -> TestResult + Send + Sync>,
}

impl TestCase {
    /// Creates a test case.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::test::{TestCase, TestResult};
    ///
    /// let _case = TestCase::new("case-a", || Ok(()));
    /// ```
    pub fn new(
        name: impl Into<String>,
        body: impl Fn() -> TestResult + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            body: Box::new(body),
        }
    }
}

/// Input to a table-driven test.
pub struct TableCase<T> {
    /// Input value.
    pub input: T,
    /// Expected result.
    pub expected: String,
}

/// Checks that the values are equal.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::assert_eq;
///
/// assert_eq(1, 1).unwrap();
/// ```
///
/// # Errors
///
/// Returns `TestErrorKind::AssertionFailed` if the values differ.
pub fn assert_eq<T: Eq + Debug>(actual: T, expected: T) -> TestResult {
    if actual == expected {
        Ok(())
    } else {
        Err(TestError::new(
            TestErrorKind::AssertionFailed,
            format!("assert_eq failed: actual={actual:?} expected={expected:?}"),
        ))
    }
}

/// Verifies a snapshot using the default verification policy.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::{assert_snapshot, assert_snapshot_with, SnapshotPolicy};
///
/// let _ = assert_snapshot_with(
///     SnapshotPolicy::record(),
///     "doc_example_snapshot_verify",
///     "value",
/// );
/// assert_snapshot("doc_example_snapshot_verify", "value").unwrap();
/// ```
///
/// # Errors
///
/// - Returns `TestErrorKind::SnapshotMissing` if the snapshot is absent.
/// - Returns `TestErrorKind::SnapshotMismatch` if the content differs.
/// - Returns `TestErrorKind::HarnessFailure` if the harness lock cannot be acquired.
pub fn assert_snapshot(name: impl Into<String>, value: impl Into<String>) -> TestResult {
    assert_snapshot_with(SnapshotPolicy::verify(), name, value)
}

/// Verifies a snapshot using the specified policy.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::{assert_snapshot_with, SnapshotPolicy};
///
/// assert_snapshot_with(
///     SnapshotPolicy::record(),
///     "doc_example_snapshot_record",
///     "value",
/// )
/// .unwrap();
/// ```
///
/// # Errors
///
/// - Returns `TestErrorKind::HarnessFailure` if the size exceeds the limit.
/// - In `SnapshotMode::Verify`, returns `TestErrorKind::SnapshotMissing` if the snapshot is absent.
/// - In `SnapshotMode::Verify`, returns `TestErrorKind::SnapshotMismatch` if the content differs.
/// - Returns `TestErrorKind::HarnessFailure` if the harness lock cannot be acquired.
pub fn assert_snapshot_with(
    policy: SnapshotPolicy,
    name: impl Into<String>,
    value: impl Into<String>,
) -> TestResult {
    let name = namespaced_snapshot_key(name.into());
    let mut value = value.into();
    if policy.normalize {
        value = normalize_snapshot(&value);
    }
    if value.len() > policy.max_bytes {
        return Err(TestError::new(
            TestErrorKind::HarnessFailure,
            format!(
                "snapshot size exceeded: {} bytes (max {})",
                value.len(),
                policy.max_bytes
            ),
        )
        .with_context("snapshot.name", name));
    }

    let mut snapshots = SNAPSHOTS
        .lock()
        .map_err(|_| TestError::new(TestErrorKind::HarnessFailure, "snapshot lock poisoned"))?;
    match policy.mode {
        SnapshotMode::Verify => verify_snapshot(&mut snapshots, &name, &value),
        SnapshotMode::Update => update_snapshot(&mut snapshots, &name, &value),
        SnapshotMode::Record => record_snapshot(&mut snapshots, &name, &value),
    }
}

/// Executes a test block.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::test;
///
/// test("case-a", || Ok(())).unwrap();
/// ```
///
/// # Errors
///
/// Propagates the error from `body` with the case name attached.
pub fn test(name: impl Into<String>, body: impl Fn() -> TestResult) -> TestResult {
    test_with(SnapshotPolicy::verify(), name, body)
}

/// Executes a test block with the specified policy.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::{test_with, SnapshotPolicy};
///
/// test_with(SnapshotPolicy::verify(), "case-a", || Ok(())).unwrap();
/// ```
///
/// # Errors
///
/// Propagates the error from `body` with the case name attached.
pub fn test_with(
    _policy: SnapshotPolicy,
    name: impl Into<String>,
    body: impl Fn() -> TestResult,
) -> TestResult {
    let name = name.into();
    let outcome = std::panic::catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|payload| {
        let message = panic_payload_message(payload.as_ref());
        Err(TestError::new(TestErrorKind::Panic, "test body panicked")
            .with_cause("body.panic", message))
    });
    record_test_outcome(name, outcome)
}

/// Runs a table-driven test.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::{table_test, TableCase};
///
/// let cases = [TableCase {
///     input: 1,
///     expected: "1".to_string(),
/// }];
/// table_test(&cases, |input| input.to_string()).unwrap();
/// ```
///
/// # Errors
///
/// Returns `TestErrorKind::AssertionFailed` if an output differs from its expected value.
pub fn table_test<T>(cases: &[TableCase<T>], render: impl Fn(&T) -> String) -> TestResult {
    for (index, case) in cases.iter().enumerate() {
        let actual = render(&case.input);
        if actual != case.expected {
            return Err(
                TestError::new(TestErrorKind::AssertionFailed, "table_test mismatch")
                    .with_context("case_index", index.to_string())
                    .with_context("expected", case.expected.clone())
                    .with_context("actual", actual),
            );
        }
    }
    Ok(())
}

/// Runs a minimal fuzz test.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::{fuzz_bytes, FuzzConfig};
///
/// let config = FuzzConfig {
///     seed: vec![1, 2, 3],
///     max_cases: 2,
///     max_bytes: 4,
/// };
/// fuzz_bytes(&config, |_bytes| Ok(())).unwrap();
/// ```
///
/// # Errors
///
/// - Propagates errors returned by `f` unchanged.
/// - Returns `TestErrorKind::FuzzCrash` if `f` panics.
pub fn fuzz_bytes(config: &FuzzConfig, f: impl Fn(&[u8]) -> TestResult + UnwindSafe) -> TestResult {
    fuzz_bytes_with_selection(config, |_| true, f)
}

pub(crate) fn fuzz_bytes_with_selection(
    config: &FuzzConfig,
    selected: impl Fn(usize) -> bool,
    f: impl Fn(&[u8]) -> TestResult + UnwindSafe,
) -> TestResult {
    let mut generator = FuzzGenerator::new(&config.seed);
    let max_cases = config.max_cases.max(1);
    let max_bytes = config.max_bytes.max(1);
    for index in 0..max_cases {
        let bytes = generator.next_bytes(max_bytes);
        if !selected(index) {
            continue;
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&bytes)));
        match result {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                let shrunk = shrink_failing_bytes(bytes, &f);
                return Err(err
                    .with_context("fuzz.seed", encode_hex(&config.seed))
                    .with_context("fuzz.shrunk_hex", encode_hex(&shrunk)));
            }
            Err(_) => {
                let shrunk = shrink_failing_bytes(bytes, &f);
                return Err(
                    TestError::new(TestErrorKind::FuzzCrash, "fuzz case panicked")
                        .with_context("fuzz.seed", encode_hex(&config.seed))
                        .with_context("fuzz.shrunk_hex", encode_hex(&shrunk)),
                );
            }
        }
    }
    Ok(())
}

fn shrink_failing_bytes(mut bytes: Vec<u8>, f: &impl Fn(&[u8]) -> TestResult) -> Vec<u8> {
    let mut index = 0;
    while index < bytes.len() {
        let mut candidate = bytes.clone();
        candidate.remove(index);
        let still_fails = !matches!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&candidate))),
            Ok(Ok(()))
        );
        if still_fails {
            bytes = candidate;
        } else {
            index += 1;
        }
    }
    bytes
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Fuzz test settings.
#[derive(Clone, Debug)]
pub struct FuzzConfig {
    /// Seed for the random number generator.
    pub seed: Vec<u8>,
    /// Maximum number of cases to execute.
    pub max_cases: usize,
    /// Maximum number of bytes per case.
    pub max_bytes: usize,
}

/// Internal snapshot value and hash.
#[derive(Clone, Debug)]
struct SnapshotEntry {
    /// Serialized snapshot text.
    value: String,
    /// Hash of the snapshot value.
    hash: u64,
}

/// Normalizes snapshot line endings to LF.
pub(crate) fn normalize_snapshot(value: &str) -> String {
    value.replace("\r\n", "\n").replace('\r', "\n")
}

/// Verifies against an existing snapshot.
fn verify_snapshot(store: &mut SnapshotStore, name: &str, value: &str) -> TestResult {
    match store.get(name) {
        Some(entry) if entry.value == value => Ok(()),
        Some(entry) => Err(
            TestError::new(TestErrorKind::SnapshotMismatch, "snapshot mismatch")
                .with_context("snapshot.name", name)
                .with_context("snapshot.expected_hash", entry.hash.to_string())
                .with_context("snapshot.actual_hash", snapshot_hash(value).to_string()),
        ),
        None => Err(
            TestError::new(TestErrorKind::SnapshotMissing, "snapshot missing")
                .with_context("snapshot.name", name),
        ),
    }
}

/// Stores a snapshot for the first time.
fn record_snapshot(store: &mut SnapshotStore, name: &str, value: &str) -> TestResult {
    if store.contains_key(name) {
        return verify_snapshot(store, name, value);
    }
    let hash = snapshot_hash(value);
    store.insert(
        name.to_string(),
        SnapshotEntry {
            value: value.to_string(),
            hash,
        },
    );
    record_snapshot_updated(name, hash, SnapshotMode::Record, value.len());
    Ok(())
}

/// Saves an updated snapshot.
fn update_snapshot(store: &mut SnapshotStore, name: &str, value: &str) -> TestResult {
    let hash = snapshot_hash(value);
    store.insert(
        name.to_string(),
        SnapshotEntry {
            value: value.to_string(),
            hash,
        },
    );
    record_snapshot_updated(name, hash, SnapshotMode::Update, value.len());
    Ok(())
}

/// Hashes the snapshot contents.
pub(crate) fn snapshot_hash(value: &str) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    value
        .as_bytes()
        .iter()
        .fold(FNV_OFFSET_BASIS, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
        })
}

/// Records a snapshot update audit event.
pub(crate) fn record_snapshot_updated(name: &str, hash: u64, mode: SnapshotMode, bytes: usize) {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let mut metadata = JsonMap::new();
    metadata.insert(
        "event.kind".into(),
        Value::String(AuditEventKind::SnapshotUpdated.as_str().into_owned()),
    );
    metadata.insert("event.domain".into(), Value::String("test".into()));
    metadata.insert("snapshot.name".into(), Value::String(name.to_string()));
    metadata.insert("snapshot.hash".into(), Value::String(hash.to_string()));
    metadata.insert(
        "snapshot.hash.version".into(),
        Value::String(SNAPSHOT_HASH_VERSION.into()),
    );
    metadata.insert(
        "snapshot.mode".into(),
        Value::String(
            match mode {
                SnapshotMode::Verify => "verify",
                SnapshotMode::Update => "update",
                SnapshotMode::Record => "record",
            }
            .into(),
        ),
    );
    metadata.insert("snapshot.bytes".into(), Value::String(bytes.to_string()));
    let envelope = AuditEnvelope::from_parts(metadata, None, None, Some("test".into()));
    let mut event = AuditEvent::new(timestamp, envelope);
    if let Some(namespace) = current_test_namespace() {
        event
            .extensions
            .insert("test.isolation.namespace".into(), Value::String(namespace));
    }
    let mut events = TEST_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.push(event);
}

/// Records a test diagnostic in the buffer.
pub(crate) fn record_test_diagnostic(error: &TestError) {
    let mut diagnostic = error.to_diagnostic();
    if let Some(namespace) = current_test_namespace() {
        diagnostic
            .extensions
            .insert("test.isolation.namespace".into(), Value::String(namespace));
    }
    let mut diagnostics = TEST_DIAGNOSTICS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    diagnostics.push(diagnostic);
}

fn panic_payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else {
        "non-string panic payload".to_string()
    }
}

pub(crate) fn record_test_outcome(case: String, outcome: TestResult) -> TestResult {
    record_test_outcome_with(case, outcome, record_test_event)
}

fn record_test_outcome_with(
    case: String,
    outcome: TestResult,
    mut recorder: impl FnMut(TestEvent) -> TestResult,
) -> TestResult {
    match outcome {
        Ok(()) => match recorder(TestEvent::passed(case.clone())) {
            Ok(()) => Ok(()),
            Err(error) => {
                let error = error.with_case_name(case.clone());
                buffer_test_event(TestEvent::failed(&case, &error));
                record_test_diagnostic(&error);
                Err(error)
            }
        },
        Err(error) => {
            let mut error = error.with_case_name(case.clone());
            if let Err(sink_error) = recorder(TestEvent::failed(&case, &error)) {
                for cause in sink_error.causes {
                    error = error.with_cause(cause.phase, cause.message);
                }
            }
            record_test_diagnostic(&error);
            Err(error)
        }
    }
}

/// Records the case event in the buffer and appends it to an explicit JSONL sink when configured.
pub(crate) fn record_test_event(event: TestEvent) -> TestResult {
    buffer_test_event(event.clone());
    let Ok(path) = std::env::var("REML_TEST_EVENTS_PATH") else {
        return Ok(());
    };
    if path.is_empty() {
        return Ok(());
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| test_sink_error("sink.open", error))?;
    write_test_event(&mut file, &event)
}

fn buffer_test_event(mut event: TestEvent) {
    if let Some(namespace) = current_test_namespace() {
        event.case = format!("{namespace}::{}", event.case);
    }
    let mut events = TEST_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.push(event);
}

fn write_test_event(writer: &mut dyn Write, event: &TestEvent) -> TestResult {
    let encoded = serde_json::to_string(event).map_err(|error| {
        TestError::new(
            TestErrorKind::ArtifactSinkFailure,
            "test event JSON serialization failed",
        )
        .with_cause("sink.serialize", error.to_string())
    })?;
    writeln!(writer, "{encoded}").map_err(|error| test_sink_error("sink.write", error))?;
    writer
        .flush()
        .map_err(|error| test_sink_error("sink.flush", error))
}

fn test_sink_error(phase: &str, error: std::io::Error) -> TestError {
    TestError::new(
        TestErrorKind::ArtifactSinkFailure,
        "test event artifact sink failed",
    )
    .with_cause(phase, error.to_string())
}

/// Drains the recorded case events.
pub fn take_test_events() -> Vec<TestEvent> {
    let mut events = TEST_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let drained = events.clone();
    events.clear();
    drained
}

/// Drains the recorded test diagnostics.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::take_test_diagnostics;
///
/// let diagnostics = take_test_diagnostics();
/// let _ = diagnostics;
/// ```
pub fn take_test_diagnostics() -> Vec<GuardDiagnostic> {
    let mut diagnostics = TEST_DIAGNOSTICS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let drained = diagnostics.clone();
    diagnostics.clear();
    drained
}

/// Drains the recorded audit events.
///
/// # Examples
///
/// ```
/// use reml_runtime::test::take_test_audit_events;
///
/// let events = take_test_audit_events();
/// let _ = events;
/// ```
pub fn take_test_audit_events() -> Vec<AuditEvent> {
    let mut events = TEST_AUDIT_EVENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let drained = events.clone();
    events.clear();
    drained
}

/// Minimal PRNG that produces byte sequences for fuzz testing from a seed.
struct FuzzGenerator {
    /// Internal state.
    state: u64,
}

impl FuzzGenerator {
    /// Initializes the generator from its seed.
    fn new(seed: &[u8]) -> Self {
        let mut state = 0u64;
        for (idx, byte) in seed.iter().enumerate() {
            let shift = (idx % 8) * 8;
            state ^= (*byte as u64) << shift;
        }
        if state == 0 {
            state = 0x6f_72_65_6d_6c;
        }
        Self { state }
    }

    /// Returns the next 64-bit pseudorandom value.
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.state
    }

    /// Generates a byte sequence up to the given maximum length.
    fn next_bytes(&mut self, max_bytes: usize) -> Vec<u8> {
        let len = (self.next_u64() % max_bytes as u64) as usize;
        let mut out = vec![0u8; len];
        for chunk in out.chunks_mut(8) {
            let value = self.next_u64().to_le_bytes();
            let copy_len = chunk.len();
            chunk.copy_from_slice(&value[..copy_len]);
        }
        out
    }
}

#[cfg(test)]
mod cycle4_isolation_tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn concurrent_same_named_snapshots_use_distinct_namespaces() {
        let barrier = Arc::new(Barrier::new(9));
        let mut workers = Vec::new();
        for worker in 0..8 {
            let barrier = Arc::clone(&barrier);
            workers.push(std::thread::spawn(move || {
                barrier.wait();
                for iteration in 0..100 {
                    let guard = TestIsolationGuard::begin(format!("worker-{worker}-{iteration}"));
                    assert_snapshot_with(SnapshotPolicy::record(), "same", "value").unwrap();
                    assert_snapshot("same", "value").unwrap();
                    drop(guard);
                }
            }));
        }
        barrier.wait();
        for worker in workers {
            worker.join().unwrap();
        }
        assert!(SNAPSHOTS
            .lock()
            .unwrap()
            .keys()
            .all(|key| !key.contains("worker-")));
    }

    #[test]
    fn isolation_guard_removes_snapshots_after_panic() {
        let namespace = std::sync::Mutex::new(String::new());
        let result = std::panic::catch_unwind(|| {
            let guard = TestIsolationGuard::begin("panic");
            *namespace.lock().unwrap() = guard.namespace().to_string();
            assert_snapshot_with(SnapshotPolicy::record(), "same", "value").unwrap();
            let failure = TestError::new(TestErrorKind::AssertionFailed, "fixture");
            record_snapshot_updated("same", snapshot_hash("value"), SnapshotMode::Record, 5);
            record_test_diagnostic(&failure);
            buffer_test_event(TestEvent::failed("same", &failure));
            panic!("fixture");
        });
        assert!(result.is_err());
        let namespace = namespace.into_inner().unwrap();
        let prefix = format!("{namespace}::");
        assert!(SNAPSHOTS
            .lock()
            .unwrap()
            .keys()
            .all(|key| !key.starts_with(&prefix)));
        assert!(TEST_EVENTS
            .lock()
            .unwrap()
            .iter()
            .all(|event| !event.case.starts_with(&prefix)));
        assert!(TEST_DIAGNOSTICS.lock().unwrap().iter().all(|diagnostic| {
            diagnostic
                .extensions
                .get("test.isolation.namespace")
                .and_then(Value::as_str)
                != Some(namespace.as_str())
        }));
        assert!(TEST_AUDIT_EVENTS.lock().unwrap().iter().all(|event| {
            event
                .extensions
                .get("test.isolation.namespace")
                .and_then(Value::as_str)
                != Some(namespace.as_str())
        }));
    }
}

#[cfg(test)]
mod deterministic_snapshot_hash_tests {
    use super::*;

    #[test]
    fn fnv1a64_v1_matches_golden_vectors() {
        assert_eq!(SNAPSHOT_HASH_VERSION, "fnv1a64-v1");
        assert_eq!(snapshot_hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(snapshot_hash("hello"), 0xa430_d846_80aa_bd0b);
    }

    #[test]
    fn snapshot_update_records_hash_version() {
        let _ = take_test_audit_events();
        record_snapshot_updated("golden", snapshot_hash("value"), SnapshotMode::Record, 5);
        let events = take_test_audit_events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0]
                .envelope
                .metadata
                .get("snapshot.hash.version")
                .and_then(Value::as_str),
            Some(SNAPSHOT_HASH_VERSION)
        );
    }
}

#[cfg(test)]
mod fail_visible_tests {
    use super::*;
    use std::io;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    struct FailingWriter {
        fail_write: bool,
        fail_flush: bool,
    }

    impl Write for FailingWriter {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            if self.fail_write {
                Err(io::Error::other("write fixture failed"))
            } else {
                Ok(buffer.len())
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.fail_flush {
                Err(io::Error::other("flush fixture failed"))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn ordinary_test_panic_becomes_failure_event_and_diagnostic() {
        let _guard = TEST_LOCK.lock().unwrap();
        let _ = take_test_events();
        let _ = take_test_diagnostics();
        let previous_sink = std::env::var_os("REML_TEST_EVENTS_PATH");
        std::env::remove_var("REML_TEST_EVENTS_PATH");

        let error = test("panic-case", || panic!("panic fixture payload"))
            .expect_err("panic must not escape test boundary");
        assert_eq!(error.kind, TestErrorKind::Panic);
        assert!(error.causes.iter().any(|cause| {
            cause.phase == "body.panic" && cause.message == "panic fixture payload"
        }));
        let events = take_test_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].status, "failed");
        assert_eq!(events[0].diagnostic_code.as_deref(), Some("test.panic"));
        assert_eq!(take_test_diagnostics()[0].code, "test.panic");

        if let Some(path) = previous_sink {
            std::env::set_var("REML_TEST_EVENTS_PATH", path);
        }
    }

    #[test]
    fn jsonl_write_and_flush_failures_are_typed() {
        let _guard = TEST_LOCK.lock().unwrap();
        let event = TestEvent::passed("sink-case".into());
        let write_error = write_test_event(
            &mut FailingWriter {
                fail_write: true,
                fail_flush: false,
            },
            &event,
        )
        .unwrap_err();
        assert_eq!(write_error.kind, TestErrorKind::ArtifactSinkFailure);
        assert_eq!(write_error.causes[0].phase, "sink.write");

        let flush_error = write_test_event(
            &mut FailingWriter {
                fail_write: false,
                fail_flush: true,
            },
            &event,
        )
        .unwrap_err();
        assert_eq!(flush_error.kind, TestErrorKind::ArtifactSinkFailure);
        assert_eq!(flush_error.causes[0].phase, "sink.flush");
    }

    #[test]
    fn memory_event_success_does_not_hide_sink_failure() {
        let _guard = TEST_LOCK.lock().unwrap();
        let _ = take_test_events();
        let result = record_test_outcome_with("sink-case".into(), Ok(()), |event| {
            buffer_test_event(event);
            Err(test_sink_error(
                "sink.write",
                io::Error::other("file sink failed"),
            ))
        });
        let error = result.expect_err("file sink failure must make the test fail");
        assert_eq!(error.kind, TestErrorKind::ArtifactSinkFailure);
        let events = take_test_events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].status, "passed");
        assert_eq!(events[1].status, "failed");
    }

    #[test]
    fn body_and_sink_failures_are_both_preserved() {
        let _guard = TEST_LOCK.lock().unwrap();
        let body_error = TestError::new(TestErrorKind::AssertionFailed, "body failed")
            .with_cause("body.assertion", "expected 1, got 2");
        let error = record_test_outcome_with("multi-failure".into(), Err(body_error), |_| {
            Err(test_sink_error(
                "sink.flush",
                io::Error::other("flush failed"),
            ))
        })
        .unwrap_err();
        assert_eq!(error.kind, TestErrorKind::AssertionFailed);
        assert_eq!(error.causes.len(), 2);
        assert_eq!(error.causes[0].phase, "body.assertion");
        assert_eq!(error.causes[1].phase, "sink.flush");
        assert_eq!(
            error.context.get("failure_count").map(String::as_str),
            Some("2")
        );
    }
}
