//! Discovery and selection boundaries for the first-class test runner.

use reml_analysis::testing::{build_test_discovery, TestDiscoveryContext};
use reml_analysis::typeck::{
    RuntimeCapability, StageContext, StageId, StageRequirement, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};
use reml_contracts::execution::ExecutionProfileId;
use reml_contracts::testing::summary::TestRunDiagnostic;
use reml_contracts::testing::TestDiscoveryArtifact;
use reml_contracts::testing::{
    TestAssertionRecord, TestAttachmentV2, TestDescriptor, TestSelectionCountsV2, TestSourceSpan,
    TestStatus,
};
use reml_interpreter::{HostMode, InterpreterOptions, TestIoFixture};
use reml_syntax::parser::{ParserDriver, ParserOptions, RunConfig};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct TestDiscoveryError {
    pub code: &'static str,
    pub message: String,
    pub causes: Vec<TestRunDiagnostic>,
}

impl TestDiscoveryError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            causes: Vec::new(),
        }
    }

    fn compile_failed<'a>(
        path: &Path,
        diagnostics: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        let causes = diagnostics
            .map(|(code, message)| TestRunDiagnostic {
                code: code.into(),
                message: message.into(),
            })
            .collect::<Vec<_>>();
        let details = causes
            .iter()
            .map(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))
            .collect::<Vec<_>>()
            .join("\n");
        Self {
            code: "test.discovery.compile_failed",
            message: format!("{}\n{details}", path.display()),
            causes,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TestSelector {
    pub exact_id: Option<String>,
    /// Failed test IDs restored from the previous v2 report.
    pub failed_ids: Option<BTreeSet<String>>,
    pub filter: Option<String>,
    pub tags: Vec<String>,
    pub allow_empty: bool,
    pub include_ignored: bool,
    pub shuffle_seed: Option<u64>,
    /// Zero-based shard selection as `(index, total)`.
    pub shard: Option<(u32, u32)>,
}

impl TestSelector {
    pub fn selected_case_id(&self) -> Option<&str> {
        self.exact_id
            .as_deref()?
            .split_once('#')
            .map(|(_, case)| case)
    }

    fn matches_exact_id(&self, test_id: &str) -> bool {
        self.exact_id.as_deref().is_none_or(|id| {
            id.split_once('#').map_or_else(
                || test_id == id,
                |(parent, case)| test_id == parent && !case.is_empty(),
            )
        })
    }

    pub fn skip_reason<'a>(&self, test: &'a TestDescriptor) -> Option<&'a str> {
        if self.include_ignored {
            None
        } else {
            test.ignored_reason.as_deref()
        }
    }

    fn selectable_after_ignore(&self, test: &TestDescriptor) -> bool {
        self.skip_reason(test).is_none()
            || (self.exact_id.is_some() && self.matches_exact_id(&test.id))
    }

    fn matches_tags(&self, test: &TestDescriptor) -> bool {
        self.tags.iter().all(|tag| test.tags.contains(tag))
    }

    fn matches_id_filter(&self, test: &TestDescriptor) -> bool {
        self.matches_exact_id(&test.id)
            && self.failed_ids.as_ref().is_none_or(|failed_ids| {
                failed_ids.contains(&test.id)
                    || failed_ids.iter().any(|id| {
                        id.strip_prefix(&test.id)
                            .is_some_and(|suffix| suffix.starts_with('#'))
                    })
            })
            && self.filter.as_deref().is_none_or(|pattern| {
                test.id.contains(pattern)
                    || test.identifier.contains(pattern)
                    || test
                        .display_name
                        .as_deref()
                        .is_some_and(|name| name.contains(pattern))
            })
    }

    pub fn exclusion_reason(&self, test: &TestDescriptor) -> &'static str {
        if !self.selectable_after_ignore(test) {
            "ignore"
        } else if !self.matches_tags(test) {
            "tag"
        } else if !self.matches_id_filter(test) {
            "id_filter"
        } else {
            "shard"
        }
    }

    pub fn result_id<'a>(&'a self, test: &'a TestDescriptor) -> &'a str {
        self.exact_id.as_deref().unwrap_or(&test.id)
    }
}

pub fn select_tests(
    artifacts: &[TestDiscoveryArtifact],
    selector: &TestSelector,
) -> Result<Vec<TestDescriptor>, &'static str> {
    let mut selected = artifacts
        .iter()
        .flat_map(|artifact| artifact.tests.iter())
        .filter(|test| {
            selector.selectable_after_ignore(test)
                && selector.matches_tags(test)
                && selector.matches_id_filter(test)
        })
        .cloned()
        .collect::<Vec<_>>();
    selected.sort_by(|left, right| left.id.cmp(&right.id));
    if let Some(seed) = selector.shuffle_seed {
        selected.sort_by_cached_key(|test| {
            reml_contracts::testing::stable_sha256(format!("{seed}:{}", test.id))
        });
    }
    if let Some((index, total)) = selector.shard {
        if total == 0 || index >= total {
            return Err("test.selection.invalid_shard");
        }
        selected = selected
            .into_iter()
            .enumerate()
            .filter_map(|(position, test)| ((position as u32 % total) == index).then_some(test))
            .collect();
    }
    if selector.exact_id.is_some() && selected.len() > 1 {
        return Err("test.selection.ambiguous");
    }
    if selected.is_empty() && !selector.allow_empty {
        return Err("test.selection.no_match");
    }
    Ok(selected)
}

pub fn selection_counts(
    artifacts: &[TestDiscoveryArtifact],
    selector: &TestSelector,
) -> TestSelectionCountsV2 {
    let tests = artifacts
        .iter()
        .flat_map(|artifact| artifact.tests.iter())
        .collect::<Vec<_>>();
    let discovered = tests.len();
    // cfg pruning is compiler-owned and has already happened before the artifact is published.
    let after_cfg = discovered;
    let after_ignore = tests
        .iter()
        .filter(|test| selector.selectable_after_ignore(test))
        .copied()
        .collect::<Vec<_>>();
    let after_tag = after_ignore
        .iter()
        .filter(|test| selector.matches_tags(test))
        .copied()
        .collect::<Vec<_>>();
    let after_id_filter = after_tag
        .iter()
        .filter(|test| selector.matches_id_filter(test))
        .count();
    let after_shard = selector.shard.map_or(after_id_filter, |(index, total)| {
        if total == 0 || index >= total {
            0
        } else {
            (0..after_id_filter)
                .filter(|position| (*position as u32 % total) == index)
                .count()
        }
    });
    TestSelectionCountsV2 {
        discovered,
        after_cfg,
        after_ignore: after_ignore.len(),
        after_tag: after_tag.len(),
        after_id_filter,
        after_shard,
    }
}

pub fn discover_source(path: &Path) -> Result<TestDiscoveryArtifact, TestDiscoveryError> {
    discover_source_with_effects(path, &[], &TestEffectOptions::default())
}

pub fn discover_source_with_effects(
    path: &Path,
    capabilities: &[String],
    effects: &TestEffectOptions,
) -> Result<TestDiscoveryArtifact, TestDiscoveryError> {
    let config = effects.typecheck_config(capabilities.iter().map(String::as_str));
    analyze_test_source(path, &config).map(|(discovery, _)| discovery)
}

fn analyze_test_source(
    path: &Path,
    config: &TypecheckConfig,
) -> Result<(TestDiscoveryArtifact, TypecheckReport), TestDiscoveryError> {
    let source = fs::read_to_string(path).map_err(|error| {
        TestDiscoveryError::new(
            "test.discovery.source_unavailable",
            format!("{}: {error}", path.display()),
        )
    })?;
    let parsed = parse_for_discovery(&source);
    if !parsed.diagnostics.is_empty() || parsed.value.is_none() {
        return Err(TestDiscoveryError::compile_failed(
            path,
            parsed.diagnostics.iter().map(|diagnostic| {
                (
                    diagnostic.code.as_deref().unwrap_or("parse.unknown"),
                    diagnostic.message.as_str(),
                )
            }),
        ));
    }
    let module = parsed.value.as_ref().expect("checked above");
    let report = TypecheckDriver::infer_module(Some(module), config);
    if !report.is_success() {
        return Err(TestDiscoveryError::compile_failed(
            path,
            report
                .violations
                .iter()
                .map(|violation| (violation.code, violation.message.as_str())),
        ));
    }

    let (workspace_root, package) = package_context(path);
    let logical_path = logical_path(path, workspace_root.as_deref())?;
    let module_name = module
        .header
        .as_ref()
        .map(|header| header.path.render().trim_start_matches("::").to_string())
        .unwrap_or_else(|| module_name_from_path(&logical_path));
    let artifact = build_test_discovery(
        &report.typed_module,
        &TestDiscoveryContext {
            package: package.as_deref(),
            module: &module_name,
            logical_path: &logical_path,
            source: &source,
            dependency_hash: None,
        },
    )
    .map_err(|code| {
        TestDiscoveryError::new(
            code,
            format!("invalid discovery artifact for {}", path.display()),
        )
    })?;
    Ok((artifact, report))
}

#[derive(Clone, Debug, Serialize)]
pub struct FirstClassTestOutcome {
    pub test_id: String,
    pub status: TestStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub harness_symbol: String,
    pub assertions: Vec<TestAssertionRecord>,
    pub attachments: Vec<TestAttachmentV2>,
    #[serde(skip)]
    pub child_cases: Vec<FirstClassTestOutcome>,
    pub stdout: String,
    pub stderr: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_code: Option<String>,
}

impl FirstClassTestOutcome {
    fn omitted(test: &TestDescriptor, status: TestStatus, reason: &str) -> Self {
        Self {
            test_id: test.id.clone(),
            status,
            reason: Some(reason.into()),
            harness_symbol: test.harness_symbol.clone(),
            assertions: Vec::new(),
            attachments: Vec::new(),
            child_cases: Vec::new(),
            stdout: String::new(),
            stderr: String::new(),
            diagnostic_code: None,
        }
    }

    pub fn excluded(test: &TestDescriptor, reason: &str) -> Self {
        Self::omitted(test, TestStatus::Excluded, reason)
    }

    pub fn suite_expired(test: &TestDescriptor, result_id: &str) -> Self {
        let mut outcome = Self::omitted(test, TestStatus::NotRun, "suite_timeout");
        outcome.test_id = result_id.into();
        outcome.diagnostic_code = Some("test.execution.suite_timeout".into());
        outcome
    }

    pub fn skipped(test: &TestDescriptor, reason: &str) -> Self {
        // JSON Schema の上限を保ち、文字の途中で切らない。
        let end = (0..=reason.len().min(65_536))
            .rev()
            .find(|&offset| reason.is_char_boundary(offset))
            .unwrap_or(0);
        let content = &reason[..end];
        Self {
            test_id: test.id.clone(),
            status: TestStatus::Skipped,
            reason: Some(content.to_owned()),
            harness_symbol: test.harness_symbol.clone(),
            assertions: Vec::new(),
            attachments: vec![TestAttachmentV2 {
                name: "test.skip_reason".into(),
                kind: "diagnostic".into(),
                media_type: "text/plain; charset=utf-8".into(),
                sha256: reml_contracts::testing::stable_sha256(content),
                path: None,
                content: Some(content.to_string()),
                metadata: serde_json::json!({ "truncated": end < reason.len() }),
            }],
            child_cases: Vec::new(),
            stdout: String::new(),
            stderr: String::new(),
            diagnostic_code: Some("test.selection.ignored".into()),
        }
    }
}

#[derive(Default)]
pub struct TestEffectOptions {
    pub experimental: bool,
    pub stage: Option<StageId>,
}

impl TestEffectOptions {
    fn typecheck_config<'a>(&self, grants: impl Iterator<Item = &'a str>) -> TypecheckConfig {
        let mut config = TypecheckConfig {
            experimental_effects: self.experimental,
            runtime_capabilities: grants.filter_map(RuntimeCapability::parse).collect(),
            ..Default::default()
        };
        if let Some(stage) = &self.stage {
            let exact = StageRequirement::Exact(stage.clone());
            config.effect_context = StageContext::resolve(
                Some(stage.clone()),
                Some(exact.clone()),
                Some(exact),
                &config.runtime_capabilities,
                None,
            );
            config
                .effect_context
                .set_runtime_stage_source("--effect-stage");
            config.attribute_capability_grant = Some(stage.clone());
            config.attribute_capability_grant_source = Some("--effect-stage".into());
        }
        config
    }
}

pub struct MirTestExecutionOptions<'a> {
    pub capabilities: &'a [String],
    pub environment: &'a BTreeMap<String, String>,
    pub io_fixture: Option<&'a TestIoFixture>,
    pub effects: &'a TestEffectOptions,
    pub profile: &'a str,
    pub seed: u64,
    pub suite_deadline: Option<Instant>,
    pub cleanup_timeout: Duration,
}

pub fn execute_mir_source(
    path: &Path,
    selector: &TestSelector,
    execution_options: &MirTestExecutionOptions<'_>,
) -> Result<Vec<FirstClassTestOutcome>, TestDiscoveryError> {
    execute_mir_source_with_start(path, selector, execution_options, &mut |_| {})
}

pub fn execute_mir_source_with_start(
    path: &Path,
    selector: &TestSelector,
    execution_options: &MirTestExecutionOptions<'_>,
    on_start: &mut dyn FnMut(&str),
) -> Result<Vec<FirstClassTestOutcome>, TestDiscoveryError> {
    let granted = execution_options
        .capabilities
        .iter()
        .filter(|id| reml_mir::is_canonical_capability_id(id))
        .cloned()
        .collect::<BTreeSet<_>>();
    let config = execution_options
        .effects
        .typecheck_config(granted.iter().map(String::as_str));
    let (mut artifact, report) = analyze_test_source(path, &config)?;
    let selected = select_tests(std::slice::from_ref(&artifact), selector)
        .map_err(|code| TestDiscoveryError::new(code, code))?;
    // 選択外または権限不足のハーネスは、この実行要求のMIRへ追加しない。
    let has_grants = |test: &TestDescriptor| {
        test.capabilities
            .iter()
            .all(|requirement| granted.contains(&requirement.id))
    };
    artifact.tests = selected
        .iter()
        .filter(|test| selector.skip_reason(test).is_none() && has_grants(test))
        .cloned()
        .collect();
    let program = if artifact.tests.is_empty() {
        None
    } else {
        let mut typed_module = report.typed_module;
        let emitted = artifact
            .tests
            .iter()
            .map(|test| test.identifier.as_str())
            .collect::<BTreeSet<_>>();
        typed_module
            .tests
            .retain(|test| emitted.contains(test.identifier.as_str()));
        let mut mir = report.mir;
        mir.attach_test_profile(&typed_module, &artifact)
            .map_err(|code| TestDiscoveryError::new(code, code))?;
        let runtime_grants = config
            .runtime_capabilities
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        mir.apply_capability_grants_with_source(
            config.attribute_capability_grant_stage().as_str(),
            Some(config.attribute_capability_grant_source()),
            &runtime_grants,
        );
        let mir_json = serde_json::to_vec(&mir).map_err(|error| {
            TestDiscoveryError::new("test.discovery.invalid_artifact", error.to_string())
        })?;
        Some(
            crate::mir_run::load_native_mir_program(&mir_json).map_err(|error| {
                TestDiscoveryError::new("test.harness.missing", format!("{error:?}"))
            })?,
        )
    };
    let (execution_profile, mut host) = if execution_options.profile == "normal" {
        (
            ExecutionProfileId::Normal,
            HostMode::Normal {
                environment: execution_options.environment.clone(),
            },
        )
    } else {
        (
            ExecutionProfileId::Deterministic,
            HostMode::deterministic_with_environment(
                execution_options.seed,
                execution_options.environment.clone(),
            ),
        )
    };
    if let Some(fixture) = execution_options.io_fixture {
        if execution_options.profile != "deterministic" || !host.set_test_io_fixture(fixture) {
            return Err(TestDiscoveryError::new(
                "test.io.fixture_unsupported",
                "I/Oフィクスチャには deterministic 実行が必要です",
            ));
        }
    }
    Ok(selected
        .into_iter()
        .map(|descriptor| {
            let result_id = selector.result_id(&descriptor);
            if let Some(reason) = selector.skip_reason(&descriptor) {
                let mut outcome = FirstClassTestOutcome::skipped(&descriptor, reason);
                outcome.test_id = result_id.into();
                return outcome;
            }
            if execution_options
                .suite_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                return FirstClassTestOutcome::suite_expired(&descriptor, result_id);
            }
            if !has_grants(&descriptor) {
                return FirstClassTestOutcome {
                    test_id: result_id.into(),
                    status: TestStatus::Failed,
                    reason: None,
                    harness_symbol: descriptor.harness_symbol,
                    assertions: Vec::new(),
                    attachments: Vec::new(),
                    child_cases: Vec::new(),
                    stdout: String::new(),
                    stderr: String::new(),
                    diagnostic_code: Some("test.execution.capability_denied".into()),
                };
            }
            let mut interpreter_options = InterpreterOptions {
                profile: execution_profile,
                host: host.clone(),
                capabilities: granted.clone(),
                test_case_id: selector.selected_case_id().map(ToString::to_string),
                ..InterpreterOptions::default()
            };
            if let Some(timeout) = descriptor.timeout.as_deref().and_then(parse_test_timeout) {
                interpreter_options.budget.wall_time = timeout;
            }
            let mut suite_limited = false;
            if let Some(deadline) = execution_options.suite_deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return FirstClassTestOutcome::suite_expired(&descriptor, result_id);
                }
                if remaining < interpreter_options.budget.wall_time {
                    suite_limited = true;
                    interpreter_options.budget.wall_time = remaining;
                }
            }
            interpreter_options.budget.cleanup_wall_time = execution_options.cleanup_timeout;
            if selector.selected_case_id().is_none() {
                on_start(result_id);
            }
            let outcome = program
                .as_ref()
                .expect("権限を付与されたテストはMIRに追加済み")
                .run_test_with_child_start(
                    &descriptor.harness_symbol,
                    interpreter_options,
                    &mut |case| {
                        on_start(&format!("{}#{case}", descriptor.id));
                    },
                );
            let failed_assertion = outcome.assertions.iter().any(|assertion| !assertion.passed);
            let advanced_failed = outcome.advanced_test_events.iter().any(|event| {
                event.get("status").and_then(serde_json::Value::as_str) == Some("failed")
            });
            let mut child_cases = outcome
                .advanced_test_events
                .iter()
                .filter_map(|event| generated_case_outcome(path, &descriptor, event))
                .collect::<Vec<_>>();
            let mut selected_child = child_cases
                .iter()
                .position(|case| case.test_id == result_id)
                .map(|index| child_cases.remove(index));
            if selected_child
                .as_ref()
                .is_some_and(|child| child.status.permits_zero_attempts())
            {
                let mut omitted = selected_child.take().expect("指定された未実行ケース");
                omitted.child_cases = child_cases;
                return omitted;
            }
            let missing_selected_case = selector.selected_case_id().is_some()
                && selected_child.is_none()
                && !outcome.advanced_test_events.iter().any(|event| {
                    !is_generated_case(event)
                        && event.get("case").and_then(serde_json::Value::as_str)
                            == selector.selected_case_id()
                });
            let mut attachments = outcome
                .advanced_test_events
                .iter()
                .filter(|event| !is_generated_case(event))
                .filter_map(advanced_event_attachment)
                .collect::<Vec<_>>();
            if execution_options.io_fixture.is_some() {
                let operations = outcome
                    .resource_audit
                    .iter()
                    .filter(|event| {
                        event.get("event").and_then(serde_json::Value::as_str)
                            == Some("test.io.operation")
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                attachments.push(io_fixture_attachment(&operations));
            }
            if let Some(child) = &selected_child {
                attachments.extend(child.attachments.iter().cloned());
            }
            let resource_leaked = !outcome.resource_leaks.is_empty();
            let (stdout, stdout_overflow) = bound_test_output(outcome.stdout);
            let (stderr, stderr_overflow) = bound_test_output(outcome.stderr);
            let output_overflow = stdout_overflow || stderr_overflow;
            let diagnostic_code = if suite_limited
                && outcome.diagnostic.as_ref().is_some_and(|diagnostic| {
                    diagnostic.code.as_ref() == "execution.mir.budget_exhausted"
                }) {
                Some("test.execution.suite_timeout".to_string())
            } else if missing_selected_case {
                Some("test.selection.no_match".to_string())
            } else if output_overflow {
                Some("test.execution.output_limit".to_string())
            } else if resource_leaked {
                Some("test.execution.resource_leak".to_string())
            } else {
                outcome
                    .diagnostic
                    .map(|diagnostic| diagnostic.code.to_string())
                    .or_else(|| {
                        selected_child
                            .as_ref()
                            .and_then(|child| child.diagnostic_code.clone())
                    })
            };
            let assertions = outcome
                .assertions
                .into_iter()
                .map(|assertion| TestAssertionRecord {
                    kind: assertion.kind.to_string(),
                    passed: assertion.passed,
                    expression_kind: assertion.expression_kind.to_string(),
                    operator: assertion.operator,
                    actual: assertion.actual,
                    expected: assertion.expected,
                    truncated: assertion.truncated,
                    span: assertion.span.map(|span| TestSourceSpan {
                        start: span.start,
                        end: span.end,
                    }),
                })
                .collect();
            FirstClassTestOutcome {
                test_id: result_id.into(),
                status: if selected_child
                    .as_ref()
                    .is_some_and(|case| case.status == TestStatus::Infrastructure)
                {
                    TestStatus::Infrastructure
                } else if diagnostic_code.is_some() || failed_assertion || advanced_failed {
                    TestStatus::Failed
                } else {
                    TestStatus::Passed
                },
                reason: selected_child.and_then(|child| child.reason),
                harness_symbol: descriptor.harness_symbol,
                assertions,
                attachments,
                child_cases,
                stdout,
                stderr,
                diagnostic_code,
            }
        })
        .collect())
}

fn is_generated_case(event: &serde_json::Value) -> bool {
    event.get("child_case").and_then(serde_json::Value::as_bool) == Some(true)
}

fn generated_case_outcome(
    source: &Path,
    test: &TestDescriptor,
    event: &serde_json::Value,
) -> Option<FirstClassTestOutcome> {
    if !is_generated_case(event) {
        return None;
    }
    let case = event.get("case")?.as_str()?;
    let status: TestStatus = serde_json::from_value(event.get("status")?.clone()).ok()?;
    let mut outcome = FirstClassTestOutcome {
        test_id: format!("{}#{case}", test.id),
        status,
        reason: event
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        harness_symbol: test.harness_symbol.clone(),
        assertions: Vec::new(),
        attachments: Vec::new(),
        child_cases: Vec::new(),
        stdout: String::new(),
        stderr: String::new(),
        diagnostic_code: event
            .get("diagnostic_code")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    };
    if !status.permits_zero_attempts() {
        if let Some(mut attachment) = advanced_event_attachment(event) {
            match bound_case_attachment(source, &mut attachment) {
                Ok(()) => outcome.attachments.push(attachment),
                Err(error) => {
                    outcome.status = TestStatus::Infrastructure;
                    outcome.diagnostic_code = Some("test.execution.attachment_unavailable".into());
                    outcome.stderr = error.to_string();
                }
            }
        }
    }
    Some(outcome)
}

fn bound_case_attachment(source: &Path, attachment: &mut TestAttachmentV2) -> io::Result<()> {
    const INLINE_BYTES: usize = 64 * 1024;
    let Some(content) = attachment
        .content
        .as_ref()
        .filter(|content| content.len() > INLINE_BYTES)
    else {
        return Ok(());
    };
    let directory = source
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("target/reml/test-attachments");
    fs::create_dir_all(&directory)?;
    let directory = directory.canonicalize()?;
    let path = directory.join(format!("{}.json", attachment.sha256));
    let path_text = path.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "テスト添付のパスをUTF-8で表せません",
        )
    })?;
    let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
    temporary.write_all(content.as_bytes())?;
    if let Err(error) = temporary.persist_noclobber(&path) {
        if error.error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.error);
        }
        if fs::read(&path)? != content.as_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "同じハッシュ名のテスト添付の内容が一致しません",
            ));
        }
    }
    attachment.path = Some(path_text.into());
    attachment.metadata = serde_json::json!({
        "operation": attachment.metadata.get("operation"),
        "bytes": content.len(),
    });
    attachment.content = None;
    Ok(())
}

pub fn io_fixture_attachment(operations: &[serde_json::Value]) -> TestAttachmentV2 {
    let content = serde_json::json!({ "provider": "memory", "operations": operations }).to_string();
    TestAttachmentV2 {
        name: "test.io.operations".into(),
        kind: "diagnostic".into(),
        media_type: "application/json".into(),
        sha256: reml_contracts::testing::stable_sha256(content.as_bytes()),
        path: None,
        content: Some(content),
        metadata: serde_json::json!({ "operation_count": operations.len() }),
    }
}

fn advanced_event_attachment(event: &serde_json::Value) -> Option<TestAttachmentV2> {
    let case = event.get("case")?.as_str()?;
    let details = event
        .get("details")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let operation = details
        .get("operation")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("std.testing");
    let kind = if operation.contains("fuzz") {
        "fuzz"
    } else if operation.contains("snapshot") {
        "snapshot"
    } else if operation.contains("table") || operation.contains("property") {
        "property"
    } else {
        "diagnostic"
    };
    let content = serde_json::to_string(event).ok()?;
    Some(TestAttachmentV2 {
        name: case.to_string(),
        kind: kind.to_string(),
        media_type: "application/json".to_string(),
        sha256: reml_contracts::testing::stable_sha256(content.as_bytes()),
        path: None,
        content: Some(content),
        metadata: details,
    })
}

fn bound_test_output(output: String) -> (String, bool) {
    const LIMIT: usize = 1024 * 1024;
    if output.len() <= LIMIT {
        return (output, false);
    }
    let mut end = LIMIT;
    while !output.is_char_boundary(end) {
        end -= 1;
    }
    (output[..end].to_string(), true)
}

fn parse_test_timeout(value: &str) -> Option<Duration> {
    if let Some(amount) = value.strip_suffix("ms") {
        return amount.parse::<u64>().ok().map(Duration::from_millis);
    }
    if let Some(amount) = value.strip_suffix('s') {
        return amount.parse::<u64>().ok().map(Duration::from_secs);
    }
    value
        .strip_suffix('m')
        .and_then(|amount| amount.parse::<u64>().ok())
        .and_then(|amount| amount.checked_mul(60))
        .map(Duration::from_secs)
}

fn parse_for_discovery(
    source: &str,
) -> reml_syntax::parser::ParseResult<reml_syntax::parser::ast::Module> {
    let run_config = RunConfig::default().insert_extension(
        "cfg",
        serde_json::json!({
            "values": {},
            "features": [],
            "capabilities": [],
        }),
    );
    let options = ParserOptions::from_run_config(&run_config);
    ParserDriver::parse_with_options_and_run_config(source, options, run_config)
}

fn package_context(path: &Path) -> (Option<PathBuf>, Option<String>) {
    let mut cursor = path.parent();
    while let Some(directory) = cursor {
        let manifest = directory.join("reml.toml");
        if let Ok(source) = fs::read_to_string(&manifest) {
            if let Ok(document) = source.parse::<toml_edit::DocumentMut>() {
                let name = document["project"]["name"].as_str();
                let version = document["project"]["version"].as_str();
                if let (Some(name), Some(version)) = (name, version) {
                    return (
                        Some(directory.to_path_buf()),
                        Some(format!("{name}@{version}")),
                    );
                }
            }
        }
        cursor = directory.parent();
    }
    (std::env::current_dir().ok(), None)
}

fn logical_path(path: &Path, root: Option<&Path>) -> Result<String, TestDiscoveryError> {
    let relative = root
        .and_then(|root| path.strip_prefix(root).ok())
        .or_else(|| {
            path.is_absolute()
                .then(|| path.file_name().map(Path::new))
                .flatten()
        })
        .unwrap_or(path);
    let logical = relative.to_string_lossy().replace('\\', "/");
    reml_contracts::testing::normalize_logical_path(&logical).map_err(|code| {
        TestDiscoveryError::new(
            code,
            format!("non-portable source path: {}", path.display()),
        )
    })
}

fn module_name_from_path(logical_path: &str) -> String {
    logical_path
        .strip_suffix(".reml")
        .unwrap_or(logical_path)
        .split('/')
        .filter(|segment| !matches!(*segment, "src" | "tests"))
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_case_large_attachment_preserves_content_and_hash() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("test.reml");
        let event = serde_json::json!({
            "case": "fuzz-case-0",
            "details": {"operation": "std.tools.test.fuzz_bytes", "shrunk_hex": "aa".repeat(40_000)},
        });
        let mut attachment = advanced_event_attachment(&event).unwrap();
        let expected = attachment.content.clone().unwrap();
        bound_case_attachment(&source, &mut attachment).unwrap();
        assert!(attachment.content.is_none());
        let path = attachment.path.as_ref().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), expected);
        assert_eq!(
            attachment.sha256,
            reml_contracts::testing::stable_sha256(expected.as_bytes())
        );
        let mut duplicate = advanced_event_attachment(&event).unwrap();
        bound_case_attachment(&source, &mut duplicate).unwrap();
        assert_eq!(duplicate, attachment);
    }

    #[test]
    fn module_name_is_logical_and_portable() {
        assert_eq!(module_name_from_path("src/Cart/価格.reml"), "Cart.価格");
    }

    #[test]
    fn selection_is_exact_and_empty_is_fail_closed() {
        let mut artifact = TestDiscoveryArtifact::new("pkg", "Module");
        let descriptor = reml_contracts::testing::TestDescriptor {
            id: "pkg::Module::one".into(),
            identifier: "one".into(),
            display_name: None,
            source: reml_contracts::testing::TestSourceIdentity {
                logical_path: "tests.reml".into(),
                span: reml_contracts::testing::TestSourceSpan { start: 0, end: 1 },
                sha256: "a".repeat(64),
            },
            tags: vec!["unit".into()],
            ignored_reason: None,
            serial_reason: None,
            timeout: None,
            effects: Vec::new(),
            capabilities: Vec::new(),
            harness_symbol: "__reml_test_0123456789abcdef01234567".into(),
            body_hash: "b".repeat(64),
            dependency_hash: "c".repeat(64),
        };
        artifact.tests.push(descriptor);
        let selected = select_tests(
            &[artifact.clone()],
            &TestSelector {
                exact_id: Some("pkg::Module::one".into()),
                tags: vec!["unit".into()],
                ..TestSelector::default()
            },
        )
        .unwrap();
        assert_eq!(selected.len(), 1);
        let counts = selection_counts(
            &[artifact.clone()],
            &TestSelector {
                exact_id: Some("pkg::Module::one".into()),
                tags: vec!["unit".into()],
                ..TestSelector::default()
            },
        );
        assert_eq!(counts.discovered, 1);
        assert_eq!(counts.after_cfg, 1);
        assert_eq!(counts.after_ignore, 1);
        assert_eq!(counts.after_tag, 1);
        assert_eq!(counts.after_id_filter, 1);
        assert_eq!(counts.after_shard, 1);
        let failed_selected = select_tests(
            &[artifact.clone()],
            &TestSelector {
                failed_ids: Some(BTreeSet::from(["pkg::Module::one#row-a".into()])),
                ..TestSelector::default()
            },
        )
        .unwrap();
        assert_eq!(failed_selected[0].id, "pkg::Module::one");
        let selected_case = select_tests(
            &[artifact.clone()],
            &TestSelector {
                exact_id: Some("pkg::Module::one#row-a".into()),
                ..TestSelector::default()
            },
        )
        .unwrap();
        assert_eq!(selected_case[0].id, "pkg::Module::one");
        assert_eq!(
            select_tests(
                &[artifact],
                &TestSelector {
                    exact_id: Some("pkg::Module::missing".into()),
                    ..TestSelector::default()
                }
            ),
            Err("test.selection.no_match")
        );
    }

    #[test]
    fn output_limit_is_bounded_on_utf8_boundary() {
        let value = format!("{}界", "a".repeat(1024 * 1024));
        let (bounded, overflow) = bound_test_output(value);
        assert!(overflow);
        assert_eq!(bounded.len(), 1024 * 1024);
        assert!(bounded.is_char_boundary(bounded.len()));
    }

    #[test]
    fn advanced_events_share_the_v2_attachment_model() {
        let event = serde_json::json!({
            "case": "fuzz-case-7",
            "status": "failed",
            "details": {
                "operation": "std.tools.test.fuzz_bytes",
                "seed_hex": "deadbeef",
                "shrunk_hex": "00",
                "max_cases": 32,
                "max_bytes": 64,
                "shrink_attempts": 3
            }
        });
        let attachment = advanced_event_attachment(&event).expect("advanced attachment");
        assert_eq!(attachment.kind, "fuzz");
        assert_eq!(attachment.name, "fuzz-case-7");
        assert_eq!(attachment.metadata["seed_hex"], "deadbeef");
        assert_eq!(attachment.sha256.len(), 64);
    }
}
