//! Builds the report and extracts reproduction information from the execution request.
pub(super) mod output;
use super::super::{
    stable_sha256, FirstClassRunRequest, TestCaseResultV2, TestReportCountsV2, TestReportV2,
    TestReproductionV2, TEST_REPORT_V2_SCHEMA,
};
use reml_contracts::testing::{TestDescriptor, TestSelectionCountsV2};

pub(super) fn build(
    run_id: &str,
    tests: Vec<TestCaseResultV2>,
    selection: TestSelectionCountsV2,
    descriptor: Option<&TestDescriptor>,
    request: &FirstClassRunRequest<'_>,
) -> TestReportV2 {
    let engine = request.engine;
    let profile = request.profile;
    let target = request.target;
    TestReportV2 {
        schema: TEST_REPORT_V2_SCHEMA.to_string(),
        run_id: run_id.to_string(),
        engine: engine.to_string(),
        profile: profile.to_string(),
        target: target.to_string(),
        counts: TestReportCountsV2::from_cases(&tests),
        selection,
        reproduction: reproduction(descriptor, request),
        tests,
    }
}

fn reproduction(
    descriptor: Option<&TestDescriptor>,
    request: &FirstClassRunRequest<'_>,
) -> TestReproductionV2 {
    let selector = request.selector;
    let capabilities = request.capabilities;
    let environment = request.environment;
    let engine = request.engine;
    let profile = request.profile;
    let target = request.target;
    let suite_timeout_ms = request.suite_timeout_ms;
    let infrastructure_timeout_ms = request.infrastructure_timeout_ms;
    let cleanup_timeout_ms = request.cleanup_timeout_ms;
    TestReproductionV2 {
        argv: std::env::args().collect(),
        source_sha256: descriptor
            .map(|descriptor| descriptor.source.sha256.clone())
            .unwrap_or_else(|| stable_sha256([])),
        dependency_hash: descriptor
            .map(|descriptor| descriptor.dependency_hash.clone())
            .unwrap_or_else(|| stable_sha256([])),
        engine: engine.to_string(),
        profile: profile.to_string(),
        target: target.to_string(),
        capabilities: capabilities.to_vec(),
        environment_keys: environment.keys().cloned().collect(),
        seed: selector.shuffle_seed.unwrap_or(0),
        schedule_seed: selector.shuffle_seed.unwrap_or(0),
        shuffle: selector.shuffle_seed.is_some(),
        shard: selector
            .shard
            .map(|(index, total)| format!("{index}/{total}")),
        suite_timeout_ms,
        infrastructure_timeout_ms,
        cleanup_timeout_ms,
    }
}
