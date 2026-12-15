//! Versioned contract for static discovery, selection, and execution of first-class tests.

pub mod assertion;
pub mod summary;
pub mod value_runner;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const TEST_DISCOVERY_SCHEMA: &str = "reml.test-discovery/1";
pub const TEST_EVENT_V2_SCHEMA: &str = "reml.test-event/2";
pub const TEST_REPORT_V2_SCHEMA: &str = "reml.test-report/2";
pub const MAX_TEST_RETRIES: u32 = 10;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestSourceSpan {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestSourceIdentity {
    pub logical_path: String,
    pub span: TestSourceSpan,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestCapabilityRequirement {
    pub id: String,
    pub stage: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestDescriptor {
    pub id: String,
    pub identifier: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub source: TestSourceIdentity,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<String>,
    #[serde(default)]
    pub effects: Vec<String>,
    #[serde(default)]
    pub capabilities: Vec<TestCapabilityRequirement>,
    pub harness_symbol: String,
    pub body_hash: String,
    pub dependency_hash: String,
}

/// Test-profile MIR uses the same descriptor type as discovery artifacts.
pub type MirTestDescriptor = TestDescriptor;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestDiscoveryArtifact {
    pub schema: String,
    pub package: String,
    pub module: String,
    #[serde(default)]
    pub tests: Vec<TestDescriptor>,
}

impl TestDiscoveryArtifact {
    pub fn new(package: impl Into<String>, module: impl Into<String>) -> Self {
        Self {
            schema: TEST_DISCOVERY_SCHEMA.to_string(),
            package: package.into(),
            module: module.into(),
            tests: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != TEST_DISCOVERY_SCHEMA {
            return Err("test.discovery.invalid_artifact");
        }
        if self.package.is_empty() || self.module.is_empty() {
            return Err("test.discovery.invalid_artifact");
        }
        let mut ids = BTreeSet::new();
        let mut symbols = BTreeSet::new();
        for test in &self.tests {
            if test.identifier.is_empty()
                || test.source.logical_path.is_empty()
                || test.source.span.start > test.source.span.end
                || test.source.sha256.len() != 64
                || test.body_hash.len() != 64
                || test.dependency_hash.len() != 64
                || !ids.insert(test.id.as_str())
            {
                return Err("test.discovery.invalid_artifact");
            }
            if !symbols.insert(test.harness_symbol.as_str()) {
                return Err("language.test.duplicate_id");
            }
        }
        Ok(())
    }
}

pub fn package_test_id(
    package: &str,
    module: &str,
    identifier: &str,
) -> Result<String, &'static str> {
    if package.is_empty() || module.is_empty() || identifier.is_empty() {
        return Err("test.discovery.invalid_artifact");
    }
    Ok(format!("{package}::{module}::{identifier}"))
}

pub fn normalize_logical_path(path: &str) -> Result<String, &'static str> {
    let normalized = path.replace('\\', "/");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err("test.discovery.invalid_artifact");
    }
    Ok(normalized)
}

pub fn standalone_test_id(logical_path: &str, identifier: &str) -> Result<String, &'static str> {
    if identifier.is_empty() {
        return Err("test.discovery.invalid_artifact");
    }
    Ok(format!(
        "workspace::{}::{identifier}",
        normalize_logical_path(logical_path)?
    ))
}

pub fn stable_test_case_id(test_id: &str, case_id: &str) -> Result<String, &'static str> {
    if test_id.is_empty()
        || case_id.is_empty()
        || test_id.contains('#')
        || case_id.contains('#')
        || case_id.chars().any(char::is_whitespace)
    {
        return Err("test.discovery.invalid_case_id");
    }
    Ok(format!("{test_id}#{case_id}"))
}

pub fn stable_sha256(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}

pub fn hidden_harness_symbol(test_id: &str) -> String {
    let digest = stable_sha256(test_id.as_bytes());
    format!("__reml_test_{}", &digest[..32])
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestStatus {
    Passed,
    Failed,
    Skipped,
    NotRun,
    Excluded,
    Flaky,
    Unsupported,
    Infrastructure,
}

impl TestStatus {
    pub fn permits_zero_attempts(self) -> bool {
        matches!(self, Self::Skipped | Self::NotRun | Self::Excluded)
    }

    pub fn after_attempts(self, mut previous: impl Iterator<Item = Self>) -> Self {
        if self == Self::Passed && previous.any(|status| status == Self::Failed) {
            Self::Flaky
        } else {
            self
        }
    }
}

/// 一つのハーネスが実行時に列挙する子ケースの種類。
#[derive(Clone, Copy, Debug)]
pub enum GeneratedCaseKind {
    Table,
    Fuzz,
}

/// ネイティブのテストハーネスへ子ケース選択を渡す環境キー。
pub const NATIVE_TEST_CASE_ENV: &str = "REML_TEST_HARNESS_CASE";

impl GeneratedCaseKind {
    pub fn case_id(self, group: usize, index: usize) -> String {
        match (self, group) {
            (Self::Table, 0) => format!("row-{index}"),
            (Self::Fuzz, 0) => format!("fuzz-case-{index}"),
            (Self::Table, group) => format!("table-{group}-row-{index}"),
            (Self::Fuzz, group) => format!("fuzz-{group}-case-{index}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestFailurePhase {
    Discovery,
    Compile,
    Setup,
    Execute,
    Assertion,
    Teardown,
    Artifact,
    Infrastructure,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestEventKind {
    RunDiscovered,
    TestQueued,
    TestStarted,
    AssertionRecorded,
    TestFinished,
    RunFinished,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestAssertionRecord {
    pub kind: String,
    pub passed: bool,
    pub expression_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<TestSourceSpan>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestAttachmentV2 {
    pub name: String,
    pub kind: String,
    pub media_type: String,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default)]
    pub metadata: serde_json::Value,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestAttemptResultV2 {
    pub attempt: u32,
    pub status: TestStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_phase: Option<TestFailurePhase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_code: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<TestAttachmentV2>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestCaseResultV2 {
    pub test_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_id: Option<String>,
    pub status: TestStatus,
    pub attempt: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_phase: Option<TestFailurePhase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_code: Option<String>,
    #[serde(default)]
    pub assertions: Vec<TestAssertionRecord>,
    pub stdout: String,
    pub stderr: String,
    #[serde(default)]
    pub attempts: Vec<TestAttemptResultV2>,
    #[serde(default)]
    pub attachments: Vec<TestAttachmentV2>,
}

impl TestCaseResultV2 {
    /// 終了イベントから開始済みの試行を集約する。再試行前の中断理由も保持する。
    pub fn complete(mut completions: Vec<Self>) -> (Self, Vec<Self>) {
        let mut last = completions.pop().expect("完了結果が必要");
        if last.status == TestStatus::NotRun && last.attempt == 0 {
            if let Some(index) = completions.iter().rposition(|case| case.attempt > 0) {
                let mut attempted = completions.remove(index);
                attempted.reason = last.reason;
                last = attempted;
            }
        }
        completions.retain(|case| case.attempt > 0);
        last.attempts = completions
            .iter()
            .chain(std::iter::once(&last))
            .filter(|attempt| attempt.attempt > 0)
            .map(|attempt| TestAttemptResultV2 {
                attempt: attempt.attempt,
                status: attempt.status,
                failure_phase: attempt.failure_phase,
                diagnostic_code: attempt.diagnostic_code.clone(),
                attachments: attempt.attachments.clone(),
            })
            .collect();
        last.status = last
            .status
            .after_attempts(completions.iter().map(|attempt| attempt.status));
        (last, completions)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestReproductionV2 {
    pub argv: Vec<String>,
    pub source_sha256: String,
    pub dependency_hash: String,
    pub engine: String,
    pub profile: String,
    pub target: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub environment_keys: Vec<String>,
    pub seed: u64,
    pub schedule_seed: u64,
    pub shuffle: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shard: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suite_timeout_ms: Option<u64>,
    pub infrastructure_timeout_ms: u64,
    pub cleanup_timeout_ms: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestReportCountsV2 {
    pub selected: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    #[serde(default)]
    pub not_run: usize,
    #[serde(default)]
    pub excluded: usize,
    pub flaky: usize,
    pub unsupported: usize,
    pub infrastructure: usize,
}

impl TestReportCountsV2 {
    pub fn from_cases(tests: &[TestCaseResultV2]) -> Self {
        let mut counts = Self::default();
        for test in tests {
            match test.status {
                TestStatus::Passed => counts.passed += 1,
                TestStatus::Failed => counts.failed += 1,
                TestStatus::Skipped => counts.skipped += 1,
                TestStatus::NotRun => counts.not_run += 1,
                TestStatus::Excluded => counts.excluded += 1,
                TestStatus::Flaky => counts.flaky += 1,
                TestStatus::Unsupported => counts.unsupported += 1,
                TestStatus::Infrastructure => counts.infrastructure += 1,
            }
        }
        counts.selected = tests.len() - counts.excluded;
        counts
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestSelectionCountsV2 {
    pub discovered: usize,
    pub after_cfg: usize,
    pub after_ignore: usize,
    pub after_tag: usize,
    pub after_id_filter: usize,
    pub after_shard: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TestReportV2 {
    pub schema: String,
    pub run_id: String,
    pub engine: String,
    pub profile: String,
    pub target: String,
    pub counts: TestReportCountsV2,
    pub selection: TestSelectionCountsV2,
    pub reproduction: TestReproductionV2,
    pub tests: Vec<TestCaseResultV2>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct TestEventV2 {
    pub schema: String,
    pub run_id: String,
    pub sequence: u64,
    pub event: TestEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_id: Option<String>,
    pub attempt: u32,
    pub engine: String,
    pub profile: String,
    pub target: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_stable_for_package_standalone_and_unicode_paths() {
        assert_eq!(
            package_test_id("cart@1.0.0", "Cart.Price", "adds").unwrap(),
            "cart@1.0.0::Cart.Price::adds"
        );
        assert_eq!(
            standalone_test_id("tests\\価格.reml", "合計").unwrap(),
            "workspace::tests/価格.reml::合計"
        );
    }

    #[test]
    fn logical_paths_reject_absolute_and_parent_escape() {
        for path in ["/tmp/test.reml", "../test.reml", "tests/../test.reml", ""] {
            assert_eq!(
                normalize_logical_path(path),
                Err("test.discovery.invalid_artifact")
            );
        }
    }

    #[test]
    fn hidden_symbols_do_not_expose_source_identifier() {
        let symbol = hidden_harness_symbol("pkg::Module::secret_name");
        assert!(symbol.starts_with("__reml_test_"));
        assert!(!symbol.contains("secret_name"));
        assert_eq!(symbol, "__reml_test_13737a59e9d66fb4b8198398db6dcc44");
    }

    #[test]
    fn advanced_case_identity_is_stable_and_unambiguous() {
        assert_eq!(
            stable_test_case_id("pkg::Module::property", "seed-deadbeef").unwrap(),
            "pkg::Module::property#seed-deadbeef"
        );
        assert_eq!(
            stable_test_case_id("pkg::Module::property", "bad case"),
            Err("test.discovery.invalid_case_id")
        );
    }
}
