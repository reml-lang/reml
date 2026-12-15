//! Static discovery of first-class tests.

use crate::semantics::typed::TypedModule;
use reml_contracts::testing::{
    hidden_harness_symbol, package_test_id, stable_sha256, standalone_test_id,
    TestCapabilityRequirement, TestDescriptor, TestDiscoveryArtifact, TestSourceIdentity,
    TestSourceSpan,
};

pub struct TestDiscoveryContext<'a> {
    pub package: Option<&'a str>,
    pub module: &'a str,
    pub logical_path: &'a str,
    pub source: &'a str,
    pub dependency_hash: Option<&'a str>,
}

pub fn build_test_discovery(
    typed: &TypedModule,
    context: &TestDiscoveryContext<'_>,
) -> Result<TestDiscoveryArtifact, &'static str> {
    let package = context.package.unwrap_or("workspace");
    let mut artifact = TestDiscoveryArtifact::new(package, context.module);
    let source_hash = stable_sha256(context.source.as_bytes());
    let dependency_hash = context
        .dependency_hash
        .map(str::to_string)
        .unwrap_or_else(|| stable_sha256([]));

    for test in &typed.tests {
        let id = if let Some(package) = context.package {
            package_test_id(package, context.module, &test.identifier)?
        } else {
            standalone_test_id(context.logical_path, &test.identifier)?
        };
        let mut tags = Vec::new();
        let mut timeout = None;
        let mut ignored_reason = None;
        let mut serial_reason = None;
        for attribute in &test.attributes {
            if let Some(value) = attribute.strip_prefix("tag:") {
                tags.push(value.to_string());
            } else if let Some(value) = attribute.strip_prefix("timeout:") {
                timeout = Some(value.to_string());
            } else if let Some(value) = attribute.strip_prefix("ignore:reason=") {
                ignored_reason = Some(value.to_string());
            } else if let Some(value) = attribute.strip_prefix("serial:reason=") {
                serial_reason = Some(value.to_string());
            }
        }
        tags.sort();
        let body = serde_json::to_vec(&test.body).map_err(|_| "test.discovery.invalid_artifact")?;
        artifact.tests.push(TestDescriptor {
            harness_symbol: hidden_harness_symbol(&id),
            id,
            identifier: test.identifier.clone(),
            display_name: test.display_name.clone(),
            source: TestSourceIdentity {
                logical_path: context.logical_path.to_string(),
                span: TestSourceSpan {
                    start: test.span.start,
                    end: test.span.end,
                },
                sha256: source_hash.clone(),
            },
            tags,
            ignored_reason,
            serial_reason,
            timeout,
            effects: test.effects.clone(),
            capabilities: test
                .capability_requirements
                .iter()
                .map(|requirement| TestCapabilityRequirement {
                    id: requirement.id.clone(),
                    stage: requirement.stage.clone(),
                })
                .collect(),
            body_hash: stable_sha256(body),
            dependency_hash: dependency_hash.clone(),
        });
    }
    artifact.tests.sort_by(|left, right| left.id.cmp(&right.id));
    artifact.validate()?;
    Ok(artifact)
}
