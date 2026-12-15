//! 署名対象の同梱物に、レジストリのライセンス規則を適用する。

use super::{decode_hex, encode_hex, DistributionComponent, PublishPlan};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use spdx::Expression;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::SystemTime,
};

const SIGNED_POLICY_SCHEMA: &str = "reml.license-policy/1";
const POLICY_TRUST_SCHEMA: &str = "reml.license-policy-trust/1";
const LICENSE_CHECK_SCHEMA: &str = "reml.publish-license-check/1";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LicensePolicy {
    version: String,
    effective_from_unix: u64,
    #[serde(default)]
    rules: Vec<LicenseRule>,
    #[serde(default)]
    reviewers: BTreeSet<String>,
    #[serde(default)]
    exceptions: Vec<LicenseException>,
    #[serde(skip)]
    registry: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LicenseRule {
    id: String,
    package_license: String,
    bundled_license: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LicenseException {
    rule: String,
    package: String,
    version: String,
    distribution_sha256: String,
    artifact_sha256: String,
    reviewer: String,
    evidence: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseDecisionStatus {
    Allowed,
    Unverified,
    ReviewRequired,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseFinding {
    pub rule: String,
    pub component: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseDecision {
    pub policy_version: String,
    pub effective_from_unix: u64,
    pub distribution_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_sha256: Option<String>,
    pub status: LicenseDecisionStatus,
    pub findings: Vec<LicenseFinding>,
    pub exceptions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<LicenseDecisionChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseDecisionChange {
    pub previous_policy: String,
    pub previous_status: LicenseDecisionStatus,
    pub reasons: Vec<String>,
}

/// 公開前の判定に必要な配布物の識別情報。同梱ファイルやバイナリの本体は含まない。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseCheckRequest {
    schema: String,
    package: String,
    version: String,
    license: String,
    pub(super) artifact_sha256: String,
    pub(super) distribution_sha256: String,
    components: Vec<DistributionComponent>,
    shipped_files: BTreeSet<String>,
    linked_inputs: BTreeSet<String>,
}

impl LicenseCheckRequest {
    pub(crate) fn from_plan(plan: &PublishPlan, artifact_sha256: &str) -> Result<Self, String> {
        let distribution = &plan.distribution;
        Ok(Self {
            schema: LICENSE_CHECK_SCHEMA.into(),
            package: plan.package.clone(),
            version: distribution.version.clone(),
            license: distribution
                .license
                .clone()
                .ok_or("publish.license.missing")?,
            artifact_sha256: artifact_sha256.into(),
            distribution_sha256: crate::cache::sha256_bytes(
                &serde_json::to_vec(distribution).map_err(|error| error.to_string())?,
            ),
            components: distribution.components.clone(),
            shipped_files: distribution.files.keys().cloned().collect(),
            linked_inputs: distribution.linked_inputs.keys().cloned().collect(),
        })
    }
}

/// レジストリの適用版で公開前の判定だけを行う。
pub fn check_registry_licenses(
    root: &Path,
    request: &LicenseCheckRequest,
) -> Result<LicenseDecision, String> {
    let mut decision = LicensePolicy::load(Some(root))?.evaluate_request(request)?;
    decision.policy_source = Some("registry".into());
    Ok(decision)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SignedPolicy {
    schema: String,
    registry: String,
    key_id: String,
    policy: LicensePolicy,
    signature: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyTrust {
    schema: String,
    registry: String,
    keys: BTreeMap<String, String>,
}

impl LicensePolicy {
    pub fn load(registry: Option<&Path>) -> Result<Self, String> {
        let Some(registry) = registry else {
            return Ok(Self::baseline());
        };
        let bytes = match fs::read(registry.join("license-policy.json")) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::baseline())
            }
            Err(error) => return Err(format!("registry.license.policy_unavailable: {error}")),
        };
        if serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|document| document.get("schema").cloned())
            .is_some()
        {
            return Self::verify_signed(&bytes, &registry.join("license-policy-trust.json"), None);
        }
        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let policy: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("registry.license.policy_invalid: {error}"))?;
        policy.validate()?;
        Ok(policy)
    }

    fn validate(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        if self.version.trim().is_empty()
            || self.rules.iter().any(|rule| {
                rule.id.trim().is_empty()
                    || rule.id == "license.custom"
                    || !ids.insert(rule.id.as_str())
                    || spdx::license_id(&rule.package_license).is_none()
                    || spdx::license_id(&rule.bundled_license).is_none()
            })
            || self.exceptions.iter().any(|exception| {
                !(ids.contains(exception.rule.as_str()) || exception.rule == "license.custom")
                    || !self.reviewers.contains(&exception.reviewer)
                    || exception.evidence.trim().is_empty()
                    || !is_sha256(&exception.distribution_sha256)
                    || !is_sha256(&exception.artifact_sha256)
            })
        {
            return Err(
                "registry.license.policy_invalid: 規則、審査者、または例外の対象を確認してください"
                    .into(),
            );
        }
        Ok(())
    }

    pub fn load_saved(policy: &Path, trust: &Path, registry: Option<&str>) -> Result<Self, String> {
        let bytes = fs::read(policy)
            .map_err(|error| format!("registry.license.saved_unavailable: {error}"))?;
        Self::verify_signed(&bytes, trust, registry)
    }

    pub(super) fn verify_signed(
        bytes: &[u8],
        trust: &Path,
        registry: Option<&str>,
    ) -> Result<Self, String> {
        let mut signed: SignedPolicy = serde_json::from_slice(bytes)
            .map_err(|error| format!("registry.license.signature_format_invalid: {error}"))?;
        let trust: PolicyTrust = serde_json::from_slice(
            &fs::read(trust)
                .map_err(|error| format!("registry.license.trust_unavailable: {error}"))?,
        )
        .map_err(|error| format!("registry.license.trust_invalid: {error}"))?;
        if signed.schema != SIGNED_POLICY_SCHEMA || trust.schema != POLICY_TRUST_SCHEMA {
            return Err("registry.license.signature_schema_unsupported".into());
        }
        if signed.registry != trust.registry
            || registry.is_some_and(|registry| registry != signed.registry)
        {
            return Err("registry.license.policy_registry_mismatch".into());
        }
        let key = trust
            .keys
            .get(&signed.key_id)
            .ok_or("registry.license.key_unknown")?;
        let key = VerifyingKey::from_bytes(
            &decode_hex(key).map_err(|_| "registry.license.trust_key_invalid")?,
        )
        .map_err(|_| "registry.license.trust_key_invalid")?;
        let signature = Signature::from_bytes(
            &decode_hex(&signed.signature).map_err(|_| "registry.license.signature_invalid")?,
        );
        key.verify_strict(&signed.payload()?, &signature)
            .map_err(|_| "registry.license.signature_invalid")?;
        signed.policy.validate()?;
        signed.policy.registry = Some(signed.registry);
        Ok(signed.policy)
    }

    pub(super) fn version(&self) -> &str {
        &self.version
    }

    fn baseline() -> Self {
        Self {
            version: "builtin-1".into(),
            effective_from_unix: 0,
            rules: Vec::new(),
            reviewers: BTreeSet::new(),
            exceptions: Vec::new(),
            registry: None,
        }
    }

    pub fn evaluate(
        &self,
        plan: &PublishPlan,
        artifact_sha256: &str,
    ) -> Result<LicenseDecision, String> {
        self.evaluate_request(&LicenseCheckRequest::from_plan(plan, artifact_sha256)?)
    }

    fn evaluate_request(&self, request: &LicenseCheckRequest) -> Result<LicenseDecision, String> {
        if request.schema != LICENSE_CHECK_SCHEMA
            || !is_sha256(&request.artifact_sha256)
            || !is_sha256(&request.distribution_sha256)
            || super::names::publication_namespace(&request.package).is_err()
            || semver::Version::parse(&request.version).is_err()
        {
            return Err("registry.license.check_request_invalid".into());
        }
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|error| format!("registry.license.clock_invalid: {error}"))?
            .as_secs();
        let mut result = LicenseDecision {
            policy_version: self.version.clone(),
            effective_from_unix: self.effective_from_unix,
            distribution_sha256: request.distribution_sha256.clone(),
            artifact_sha256: Some(request.artifact_sha256.clone()),
            status: LicenseDecisionStatus::Allowed,
            findings: Vec::new(),
            exceptions: Vec::new(),
            policy_source: None,
            registry: self.registry.clone(),
            change: None,
        };
        if now < self.effective_from_unix {
            result.review(
                "policy.not_effective",
                &request.package,
                "ポリシーの適用開始日を確認してください",
            );
            return Ok(result);
        }
        let project_license = Expression::parse(&request.license)
            .map_err(|error| format!("publish.license.invalid: {error}"))?;
        let distribution_sha256 = result.distribution_sha256.clone();
        let exception_applies = |rule: &str| {
            self.exceptions.iter().any(|exception| {
                exception.rule == rule
                    && exception.package == request.package
                    && exception.version == request.version
                    && exception.distribution_sha256 == distribution_sha256
                    && exception.artifact_sha256 == request.artifact_sha256
            })
        };
        if needs_license_details(&project_license) {
            result.custom_license(&request.package, exception_applies("license.custom"));
        }
        for component in &request.components {
            if !component.files.iter().any(|file| {
                request.shipped_files.contains(file) || request.linked_inputs.contains(file)
            }) {
                if component.files.is_empty() {
                    result.review(
                        "license.inclusion_unknown",
                        &component.package,
                        "同梱するファイルとパッケージの対応を示してください",
                    );
                }
                continue;
            }
            let identity = format!("{}@{}", component.package, component.version);
            if component.license.is_some()
                && (component.package.trim().is_empty()
                    || semver::Version::parse(&component.version).is_err())
            {
                result.review(
                    "license.component_identity_missing",
                    &identity,
                    "同梱する依存の名前と版を確認してください",
                );
                continue;
            }
            let Some(license) = component
                .license
                .as_deref()
                .and_then(|license| Expression::parse(license).ok())
            else {
                result.review(
                    "license.component_missing",
                    &identity,
                    "同梱する依存のライセンスを確認してください",
                );
                continue;
            };
            if needs_license_details(&license) {
                result.custom_license(&identity, exception_applies("license.custom"));
            }
            for rule in &self.rules {
                if !requires_license(&project_license, &rule.package_license)
                    || !requires_license(&license, &rule.bundled_license)
                {
                    continue;
                }
                if exception_applies(&rule.id) {
                    result.exceptions.push(rule.id.clone());
                    continue;
                }
                result.status = LicenseDecisionStatus::Rejected;
                result.findings.push(LicenseFinding {
                    rule: rule.id.clone(),
                    component: identity.clone(),
                    message: format!(
                        "{} と同梱物の {} の組み合わせを公開できません",
                        rule.package_license, rule.bundled_license
                    ),
                });
            }
        }
        for name in &request.linked_inputs {
            if !request
                .components
                .iter()
                .any(|component| component.files.contains(name))
            {
                result.review(
                    "license.linked_component_missing",
                    name,
                    "リンクした依存の名前・版・ライセンスを示してください",
                );
            }
        }
        result.exceptions.sort();
        result.exceptions.dedup();
        Ok(result)
    }
}

impl LicenseDecision {
    pub fn unverified(
        plan: &PublishPlan,
        artifact_sha256: &str,
        registry: Option<&str>,
        cause: &str,
    ) -> Result<Self, String> {
        Ok(Self {
            policy_version: "unverified".into(),
            effective_from_unix: 0,
            distribution_sha256: crate::cache::sha256_bytes(
                &serde_json::to_vec(&plan.distribution).map_err(|error| error.to_string())?,
            ),
            artifact_sha256: Some(artifact_sha256.into()),
            status: LicenseDecisionStatus::Unverified,
            findings: vec![LicenseFinding {
                rule: "policy.unverified".into(),
                component: plan.package.clone(),
                message: cause.into(),
            }],
            exceptions: Vec::new(),
            policy_source: None,
            registry: registry.map(str::to_owned),
            change: None,
        })
    }

    pub fn compare_with(&mut self, previous: &Self) {
        let mut reasons = Vec::new();
        if self.distribution_sha256 != previous.distribution_sha256 {
            reasons.push("配布内容が変わりました".into());
        }
        if previous.artifact_sha256.is_some() && self.artifact_sha256 != previous.artifact_sha256 {
            reasons.push("公開するバイナリが変わりました".into());
        }
        if previous.registry.is_some() && self.registry != previous.registry {
            reasons.push("適用するレジストリが変わりました".into());
        }
        if self.policy_version != previous.policy_version {
            reasons.push("適用するポリシーの版が変わりました".into());
        }
        if self.status != previous.status
            || self.findings != previous.findings
            || self.exceptions != previous.exceptions
        {
            reasons.push("適用した規則または承認済み例外によって判定が変わりました".into());
        }
        if !reasons.is_empty() {
            self.change = Some(LicenseDecisionChange {
                previous_policy: previous.policy_version.clone(),
                previous_status: previous.status,
                reasons,
            });
        }
    }

    fn custom_license(&mut self, component: &str, approved: bool) {
        if approved {
            self.exceptions.push("license.custom".into());
        } else {
            self.review(
                "license.custom",
                component,
                "独自ライセンスの本文と配布許諾の根拠を提出してください",
            );
        }
    }

    fn review(&mut self, rule: &str, component: &str, message: &str) {
        if self.status == LicenseDecisionStatus::Allowed {
            self.status = LicenseDecisionStatus::ReviewRequired;
        }
        self.findings.push(LicenseFinding {
            rule: rule.into(),
            component: component.into(),
            message: message.into(),
        });
    }

    pub fn allows_publication(&self) -> bool {
        self.status == LicenseDecisionStatus::Allowed
    }
}

impl SignedPolicy {
    fn payload(&self) -> Result<Vec<u8>, String> {
        let mut bytes = b"reml.license-policy.signature.v1\0".to_vec();
        bytes.extend(
            serde_json::to_vec(&(&self.schema, &self.registry, &self.key_id, &self.policy))
                .map_err(|error| error.to_string())?,
        );
        Ok(bytes)
    }
}

/// レジストリが配布するライセンスポリシーに署名する。
pub fn sign_license_policy(
    policy: &[u8],
    registry: &str,
    key_id: &str,
    signing_key: &str,
) -> Result<Vec<u8>, String> {
    if registry.trim().is_empty() || key_id.trim().is_empty() {
        return Err("registry.license.signature_scope_missing".into());
    }
    let mut signed = SignedPolicy {
        schema: SIGNED_POLICY_SCHEMA.into(),
        registry: registry.into(),
        key_id: key_id.into(),
        policy: LicensePolicy::parse(policy)?,
        signature: String::new(),
    };
    let key = SigningKey::from_bytes(
        &decode_hex(signing_key).map_err(|_| "registry.license.signing_key_invalid")?,
    );
    signed.signature = encode_hex(&key.sign(&signed.payload()?).to_bytes());
    serde_json::to_vec_pretty(&signed).map_err(|error| error.to_string())
}

fn needs_license_details(expression: &Expression) -> bool {
    !expression.evaluate(|requirement| requirement.license.id().is_some())
}

fn requires_license(expression: &Expression, license: &str) -> bool {
    !expression.evaluate(|requirement| requirement.license.id().is_none_or(|id| id.name != license))
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}
