//! Prepares native execution requests and compares results with the oracle in the existing diagnostic order.
use super::super::{
    test_timeout_millis, CompileRunOptions, ExecutionOutcome, ExecutionProfileId,
    ExecutionTerminationKind, FirstClassTestOutcome, TestEffectOptions, TestStatus,
};
use reml_contracts::testing::{TestDescriptor, NATIVE_TEST_CASE_ENV};
use reml_interpreter::TestIoFixture;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

pub(super) struct Settings<'a> {
    pub(super) capabilities: &'a [String],
    pub(super) environment: &'a BTreeMap<String, String>,
    pub(super) effects: &'a TestEffectOptions,
    pub(super) profile: ExecutionProfileId,
    pub(super) infrastructure_timeout_ms: u64,
    pub(super) selected_case: Option<&'a str>,
}

pub(super) struct FixtureRun {
    directory: tempfile::TempDir,
}

impl FixtureRun {
    pub(super) fn prepare(fixture: &TestIoFixture) -> io::Result<Self> {
        let directory = tempfile::Builder::new().prefix("reml-io-test-").tempdir()?;
        let data = serde_json::to_vec(fixture).map_err(io::Error::other)?;
        fs::write(directory.path().join("fixture.json"), data)?;
        fs::File::create(directory.path().join("audit.jsonl"))?;
        Ok(Self { directory })
    }

    pub(super) fn apply(&self, environment: &mut BTreeMap<String, String>) -> io::Result<()> {
        for (key, file) in [
            ("REML_TEST_IO_FIXTURE_V1", "fixture.json"),
            ("REML_TEST_IO_AUDIT_V1", "audit.jsonl"),
        ] {
            let path = self.directory.path().join(file);
            let value = path.to_str().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "I/OフィクスチャのパスをUTF-8で表現できません",
                )
            })?;
            environment.insert(key.into(), value.into());
        }
        Ok(())
    }

    pub(super) fn audit(&self) -> io::Result<Vec<Value>> {
        let events = fs::read_to_string(self.directory.path().join("audit.jsonl"))?;
        events
            .lines()
            .map(|line| {
                let event: Value = serde_json::from_str(line).map_err(io::Error::other)?;
                if event["event"] != "test.io.operation" || event["provider"] != "memory" {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "I/O監査イベントが無効です",
                    ));
                }
                Ok(event)
            })
            .collect()
    }
}

pub(super) fn fixture_failure(
    mut oracle: FirstClassTestOutcome,
    error: io::Error,
) -> FirstClassTestOutcome {
    oracle.status = TestStatus::Infrastructure;
    oracle.diagnostic_code = Some("test.io.fixture_unavailable".into());
    oracle
        .attachments
        .retain(|attachment| attachment.name != "test.io.operations");
    oracle.stderr = error.to_string();
    oracle
}

pub(super) fn options(
    source: &Path,
    descriptor: &TestDescriptor,
    settings: &Settings<'_>,
) -> CompileRunOptions {
    let timeout_ms = descriptor
        .timeout
        .as_deref()
        .and_then(test_timeout_millis)
        .or(Some(30_000));
    let mut environment = settings.environment.clone();
    environment.remove(NATIVE_TEST_CASE_ENV);
    if let Some(case) = settings.selected_case {
        environment.insert(NATIVE_TEST_CASE_ENV.into(), case.into());
    }
    CompileRunOptions {
        source: source.to_path_buf(),
        source_modules: Vec::new(),
        manifest: None,
        frontend_arguments: settings
            .effects
            .stage
            .as_ref()
            .map(|stage| vec!["--effect-stage".into(), stage.as_str().into()])
            .unwrap_or_default(),
        source_label: None,
        source_workspace: std::env::current_dir().ok(),
        compiler_version: "0.0.0".into(),
        profile: settings.profile,
        target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        optimization: "0".into(),
        native_aot: reml_execution::native_aot::NativeAotOptions::default(),
        program_args: Vec::new(),
        environment,
        capabilities: settings.capabilities.to_vec(),
        required_features: Vec::new(),
        inherit_environment: false,
        timeout_ms,
        stage_timeout_ms: Some(settings.infrastructure_timeout_ms),
        keep_artifacts: None,
        cache_directory: None,
        dependencies: Vec::new(),
        trait_lock: None,
        trait_artifacts: Vec::new(),
        temporary_trait_root: None,
        trait_code_artifacts: Vec::new(),
        stdlib_revision: "current".into(),
        plugin_identities: Vec::new(),
        cpu_features: Vec::new(),
        sanitizer: None,
        experimental_effects: settings.effects.experimental,
        production_lints: false,
        test_harness: Some(descriptor.identifier.clone()),
        wasm_memory_bytes: None,
    }
}

pub(super) fn classify(
    descriptor: &TestDescriptor,
    mut oracle: FirstClassTestOutcome,
    mut outcome: ExecutionOutcome,
    fixture_audit: Option<Vec<Value>>,
) -> FirstClassTestOutcome {
    let native_passed = outcome.termination == ExecutionTerminationKind::Exited
        && outcome.exit_status == Some(0)
        && outcome.diagnostics.is_empty();
    let oracle_passed = oracle.status == TestStatus::Passed;
    let mut fixture_missing = false;
    if let Some(operations) = fixture_audit {
        oracle.attachments.retain(|attachment| {
            if attachment.name != "test.io.operations" {
                return true;
            }
            fixture_missing = operations.is_empty()
                && attachment.metadata["operation_count"]
                    .as_u64()
                    .is_some_and(|count| count != 0);
            false
        });
        oracle
            .attachments
            .push(reml_execution::testing::io_fixture_attachment(&operations));
        if outcome.stderr.is_empty() && !outcome.diagnostics.is_empty() {
            outcome.stderr = outcome
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }
    let semantic_divergence = native_passed != oracle_passed
        || (native_passed && fixture_missing)
        || (outcome.termination == ExecutionTerminationKind::Exited
            && outcome.stdout != oracle.stdout);
    FirstClassTestOutcome {
        test_id: oracle.test_id,
        status: if native_passed && oracle_passed && !semantic_divergence {
            TestStatus::Passed
        } else {
            TestStatus::Failed
        },
        reason: None,
        harness_symbol: descriptor.harness_symbol.clone(),
        assertions: oracle.assertions,
        attachments: oracle.attachments,
        child_cases: oracle.child_cases,
        stdout: outcome.stdout,
        stderr: outcome.stderr,
        diagnostic_code: if semantic_divergence {
            Some("test.execution.semantic_divergence".into())
        } else {
            oracle.diagnostic_code.or_else(|| {
                outcome
                    .diagnostics
                    .first()
                    .map(|diagnostic| diagnostic.code.clone())
            })
        },
    }
}
