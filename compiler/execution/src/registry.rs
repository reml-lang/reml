//! 公開計画とレジストリの入出力。

use ed25519_dalek::{Signer, SigningKey};
use reml_contracts::build::RunArtifactMetadata;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::str::FromStr;
use toml_edit::{DocumentMut, Item};

use crate::project::{
    capture_for_revalidation, changed_build_inputs, discover_project_root,
    load_project_build_context, LanguageProfileSelection,
};

use crate::project::distribution;
pub use crate::project::distribution::{DistributionComponent, PublishFile};

pub mod license_policy;
pub use license_policy::{check_registry_licenses, sign_license_policy, LicenseCheckRequest};
pub mod auth;
pub mod discovery;
pub use discovery::{CompatibilityLevel, Discovery};
pub(crate) mod names;
pub mod ownership;
pub use ownership::{append_registry_upload, begin_registry_upload, finish_registry_upload};
mod upload;
pub use upload::{PublicationArtifact, PublicationStart, UploadChunk, UploadProgress};

pub const PUBLISH_REQUEST_SCHEMA: &str = "reml.publish-request/1";
pub const PUBLISH_RECEIPT_SCHEMA: &str = "reml.publish-receipt/1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishPlan {
    pub schema: String,
    pub package: String,
    pub metadata: RunArtifactMetadata,
    pub distribution: PublishDistribution,
    pub revalidation: PublishRevalidation,
    pub signature: String,
    pub public_key: String,
    pub idempotency_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication_artifact: Option<PublicationArtifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_decision: Option<license_policy::LicenseDecision>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishDistribution {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery: Option<Discovery>,
    pub files: BTreeMap<String, PublishFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<DistributionComponent>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub linked_inputs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishRevalidation {
    pub reused_binary: bool,
    pub regenerated_distribution: bool,
    pub changed_distribution_inputs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishReceipt {
    pub schema: String,
    pub package: String,
    pub idempotency_key: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<PublishedRelease>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reused_artifacts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license_decision: Option<license_policy::LicenseDecision>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedRelease {
    pub version: String,
    pub artifact_sha256: String,
    pub distribution_sha256: String,
    pub revision: Option<u64>,
}

pub fn plan_publish(
    project_root: &Path,
    metadata_path: &Path,
    signing_key_hex: &str,
) -> Result<PublishPlan, String> {
    let mut release = prepare_publication(project_root, metadata_path, signing_key_hex, None)?;
    release.plan.license_decision = Some(
        license_policy::LicensePolicy::load(None)?
            .evaluate(&release.plan, &release.artifact_sha256)?,
    );
    Ok(release.plan)
}

pub struct PreparedPublication {
    pub plan: PublishPlan,
    pub version: semver::Version,
    pub language: LanguageProfileSelection,
    pub artifact_sha256: String,
}

pub fn prepare_publication(
    project_root: &Path,
    metadata_path: &Path,
    signing_key_hex: &str,
    compatibility: Option<CompatibilityLevel>,
) -> Result<PreparedPublication, String> {
    let metadata: RunArtifactMetadata =
        serde_json::from_slice(&fs::read(metadata_path).map_err(|error| {
            format!("publish.metadata.read_failed: {error}。記録がなければ再ビルドしてください")
        })?)
        .map_err(|error| format!("publish.metadata.invalid: {error}"))?;
    metadata.validate().map_err(str::to_string)?;
    let root = discover_project_root(project_root)?;
    let manifest_source = fs::read_to_string(root.join("reml.toml"))
        .map_err(|error| format!("manifest.read_failed: {error}"))?;
    let manifest = DocumentMut::from_str(&manifest_source)
        .map_err(|error| format!("manifest.invalid: {error}"))?;
    let project = manifest
        .get("project")
        .ok_or_else(|| "publish.package.name_missing".to_string())?;
    let license = project
        .get("license")
        .ok_or("publish.license.missing: reml.toml の [project].license を指定してください")?
        .as_str()
        .ok_or("publish.license.invalid: reml.toml の [project].license は SPDX 式の文字列です")?;
    spdx::Expression::parse(license).map_err(|error| {
        format!("publish.license.invalid: reml.toml の [project].license: {error}")
    })?;
    let context = load_project_build_context(&root)?;
    if format!("{:x}", Sha256::digest(manifest_source.as_bytes())) != context.manifest_sha256 {
        return Err("publish.metadata.project_mismatch".into());
    }
    let built = metadata
        .project
        .as_ref()
        .ok_or_else(|| "publish.metadata.project_missing".to_string())?;
    if built.effective_inputs.is_empty() || built.optimization.is_none() {
        return Err("publish.metadata.build_inputs_missing: reml build".into());
    }
    let mut current = capture_for_revalidation(
        &context,
        built
            .effective_inputs
            .get("manifest.project")
            .map(String::as_str),
    )?;
    crate::project::recapture_external_files(&built.effective_inputs, &mut current);
    let changed = changed_build_inputs(&built.effective_inputs, &current);
    if !changed.is_empty() {
        return Err(format!(
            "publish.build_inputs.changed: {}。再ビルドしてください",
            changed.join(", ")
        ));
    }
    if metadata.compiler_version != env!("CARGO_PKG_VERSION") {
        return Err("publish.build_inputs.changed: compiler_version。再ビルドしてください".into());
    }
    let target = metadata
        .target_resolution
        .as_ref()
        .ok_or("publish.metadata.target_missing: reml build")?;
    let resolved_target = reml_driver::target_resolver::resolve_target_selector(
        &target.selector,
        &reml_driver::target_resolver::profile_workspace(&context.root),
    )
    .map_err(|_| "publish.build_inputs.changed: target。再ビルドしてください")?;
    if resolved_target.canonical_target != target.canonical_target
        || resolved_target.profile != target.profile
    {
        return Err("publish.build_inputs.changed: target。再ビルドしてください".into());
    }
    let stdlib = resolved_target
        .profile
        .as_ref()
        .and_then(|profile| profile.stdlib_version.as_deref())
        .unwrap_or("current");
    if built.stdlib_revision != stdlib {
        return Err("publish.build_inputs.changed: stdlib_revision。再ビルドしてください".into());
    }
    let artifact = ownership::artifact_path(&metadata)?;
    let digest = crate::cache::sha256_file(&artifact)
        .map_err(|error| format!("publish.artifact.read_failed: {error}"))?;
    ownership::verify_artifact_digest(&metadata, &artifact, &digest)?;
    let package = project
        .get("name")
        .and_then(Item::as_str)
        .ok_or_else(|| "publish.package.name_missing".to_string())?
        .to_string();
    names::publication_namespace(&package)?;
    let version = project
        .get("version")
        .and_then(Item::as_str)
        .and_then(|version| semver::Version::parse(version).ok())
        .ok_or_else(|| "publish.package.version_invalid".to_string())?;
    let (files, components) = distribution::files(&context.root)?;
    let discovery = compatibility
        .map(|level| {
            let manifest = reml_runtime_core::config::decode_manifest(
                &manifest_source,
                &root.join("reml.toml"),
            )
            .map_err(|error| format!("publish.manifest.invalid: {}", error.message))?;
            Ok::<_, String>(Discovery::for_publication(level, &metadata, &manifest))
        })
        .transpose()?;
    let distribution = PublishDistribution {
        version: version.to_string(),
        license: Some(license.to_owned()),
        description: project
            .get("description")
            .and_then(Item::as_str)
            .map(str::to_owned),
        discovery,
        files,
        components,
        linked_inputs: current
            .iter()
            .filter(|(key, _)| key.starts_with("linked:"))
            .map(|(key, digest)| (key.clone(), digest.clone()))
            .collect(),
    };
    let changed_distribution_inputs = changed_build_inputs(
        &built.distribution_inputs,
        &distribution::fingerprints(
            distribution.description.as_deref(),
            distribution.license.as_deref(),
            &distribution.files,
        ),
    );
    let revalidation = PublishRevalidation {
        reused_binary: true,
        regenerated_distribution: !changed_distribution_inputs.is_empty(),
        changed_distribution_inputs,
    };
    let secret =
        decode_hex::<32>(signing_key_hex).map_err(|_| "publish.signing_key.invalid".to_string())?;
    let signing = SigningKey::from_bytes(&secret);
    let unsigned = unsigned_publication(&package, &metadata, &distribution)?;
    let idempotency_key = format!("{:x}", Sha256::digest(&unsigned));
    let signature = encode_hex(&signing.sign(&unsigned).to_bytes());
    Ok(PreparedPublication {
        plan: PublishPlan {
            schema: PUBLISH_REQUEST_SCHEMA.into(),
            package,
            metadata,
            distribution,
            revalidation,
            signature,
            public_key: encode_hex(signing.verifying_key().as_bytes()),
            idempotency_key,
            publication_artifact: None,
            license_decision: None,
        },
        version,
        language: context.language,
        artifact_sha256: digest,
    })
}

fn unsigned_publication(
    package: &str,
    metadata: &RunArtifactMetadata,
    distribution: &PublishDistribution,
) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&serde_json::json!({
        "schema": PUBLISH_REQUEST_SCHEMA,
        "package": package,
        "metadata": metadata,
        "distribution": distribution,
    }))
    .map_err(|error| error.to_string())
}

pub fn publish_to_loopback(
    registry: &str,
    token: &str,
    plan: &PublishPlan,
) -> Result<PublishReceipt, String> {
    publish_with_retries(registry, token, plan, |_, _, _| {})
}

pub fn publish_with_retries(
    registry: &str,
    token: &str,
    plan: &PublishPlan,
    mut audit_attempt: impl FnMut(u32, &str, u128),
) -> Result<PublishReceipt, String> {
    names::publication_namespace(&plan.package)?;
    if token.is_empty() {
        return Err("registry.auth.missing".into());
    }
    let body = serde_json::to_vec(plan).map_err(|error| error.to_string())?;
    let mut attempt = 1;
    loop {
        let started = std::time::Instant::now();
        let response = http_request(registry, "POST", Some(token), &body)
            .and_then(|response| upload::send(registry, token, plan, &response));
        let elapsed_micros = started.elapsed().as_micros();
        let result = match &response {
            Ok(receipt) => receipt.status.as_str(),
            Err(error) if error == "registry.response.interrupted" => "response_interrupted",
            Err(_) => "failed",
        };
        audit_attempt(attempt, result, elapsed_micros);
        if result != "response_interrupted" || attempt == 2 {
            return response;
        }
        attempt += 1;
    }
}

fn validate_publish_receipt(
    plan: &PublishPlan,
    receipt: PublishReceipt,
) -> Result<PublishReceipt, String> {
    if receipt.schema != PUBLISH_RECEIPT_SCHEMA
        || receipt.package != plan.package
        || receipt.idempotency_key != plan.idempotency_key
        || receipt.release.as_ref().is_some_and(|release| {
            release.version != plan.distribution.version
                || plan
                    .publication_artifact
                    .as_ref()
                    .is_some_and(|artifact| release.artifact_sha256 != artifact.sha256)
                || serde_json::to_vec(&plan.distribution).is_ok_and(|distribution| {
                    release.distribution_sha256 != crate::cache::sha256_bytes(&distribution)
                })
        })
        || match receipt.status.as_str() {
            "published" | "unchanged" => receipt
                .license_decision
                .as_ref()
                .is_some_and(|decision| !decision.allows_publication()),
            "rejected" => {
                receipt
                    .license_decision
                    .as_ref()
                    .map(|decision| decision.status)
                    != Some(license_policy::LicenseDecisionStatus::Rejected)
            }
            "review_required" => {
                receipt
                    .license_decision
                    .as_ref()
                    .map(|decision| decision.status)
                    != Some(license_policy::LicenseDecisionStatus::ReviewRequired)
            }
            _ => true,
        }
    {
        return Err("registry.receipt.mismatch".into());
    }
    Ok(receipt)
}

pub fn preview_registry_licenses(
    registry: &str,
    token: Option<&str>,
    plan: &PublishPlan,
    artifact_sha256: &str,
) -> Result<license_policy::LicenseDecision, String> {
    let preview = LicenseCheckRequest::from_plan(plan, artifact_sha256)?;
    let body = serde_json::to_vec(&preview).map_err(|error| error.to_string())?;
    let endpoint = format!("{}/license-precheck", registry.trim_end_matches('/'));
    let response = http_request(&endpoint, "POST", token, &body)?;
    let mut decision: license_policy::LicenseDecision = serde_json::from_slice(&response)
        .map_err(|error| format!("registry.license.check_response_invalid: {error}"))?;
    if decision.distribution_sha256 != preview.distribution_sha256
        || decision.artifact_sha256.as_deref() != Some(preview.artifact_sha256.as_str())
        || decision
            .registry
            .as_deref()
            .is_some_and(|scope| scope != registry)
    {
        return Err("registry.license.check_response_mismatch".into());
    }
    decision.policy_source = Some("registry".into());
    decision.registry = Some(registry.into());
    Ok(decision)
}

pub fn fetch_registry_index(registry: &str, token: Option<&str>) -> Result<Vec<u8>, String> {
    http_request(registry, "GET", token, &[])
}

pub fn save_verified_license_policy(
    registry: &str,
    token: Option<&str>,
    trust: &Path,
    destination: &Path,
) -> Result<String, String> {
    let endpoint = format!("{}/license-policy.json", registry.trim_end_matches('/'));
    let bytes = http_request(&endpoint, "GET", token, &[])?;
    let policy = license_policy::LicensePolicy::verify_signed(&bytes, trust, Some(registry))?;
    let document: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("registry.license.signature_format_invalid: {error}"))?;
    write_json_transaction(destination, &document)?;
    Ok(policy.version().to_owned())
}

pub fn write_json_transaction(path: &Path, value: &impl Serialize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temporary = path.with_extension(format!("next-{}", std::process::id()));
    if temporary.exists() {
        return Err("registry.write.transaction_conflict".into());
    }
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("registry.write.commit_failed: {error}"));
    }
    Ok(())
}

pub fn store_token(path: &Path, alias: &str, token: &str) -> Result<(), String> {
    if alias.is_empty() || token.is_empty() {
        return Err("registry.credential.invalid".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let payload =
        serde_json::json!({"schema":"reml.registry-credentials/1","alias":alias,"token":token});
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut temporary, &payload).map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    temporary
        .persist(path)
        .map_err(|error| error.error.to_string())?;
    Ok(())
}

fn http_request(
    url: &str,
    method: &str,
    token: Option<&str>,
    body: &[u8],
) -> Result<Vec<u8>, String> {
    if url.bytes().any(|byte| byte.is_ascii_control())
        || token.is_some_and(|value| value.bytes().any(|byte| byte.is_ascii_control()))
    {
        return Err("registry.request.invalid".into());
    }
    if url.starts_with("https://") {
        auth::transport_url(url)?;
        let response = auth::request(method, url, (method != "GET").then_some(body), token)
            .map_err(|error| match error {
                ureq::Error::Status(401, _) if token.is_none() => "registry.auth.login_required",
                ureq::Error::Status(401 | 403, _) => "registry.auth.denied",
                ureq::Error::Status(409, _) => "registry.publish.conflict",
                ureq::Error::Transport(error) if error.kind() == ureq::ErrorKind::Io => {
                    "registry.response.interrupted"
                }
                _ => "registry.request.failed",
            })?;
        if !(200..300).contains(&response.status()) {
            return Err("registry.response.invalid".into());
        }
        let mut bytes = Vec::new();
        response
            .into_reader()
            .read_to_end(&mut bytes)
            .map_err(|_| "registry.response.interrupted")?;
        return Ok(bytes);
    }
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "registry.transport.unsupported".to_string())?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if !auth::transport_url(url).is_ok_and(|endpoint| auth::is_loopback(&endpoint)) {
        return Err("registry.transport.insecure_remote_denied".into());
    }
    let mut stream = TcpStream::connect(authority)
        .map_err(|error| format!("registry.request.failed: {error}"))?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(15)))
        .map_err(|error| format!("registry.request.failed: {error}"))?;
    write!(
        stream,
        "{method} /{path} HTTP/1.0\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    )
    .map_err(|error| error.to_string())?;
    if let Some(token) = token {
        write!(stream, "Authorization: Bearer {token}\r\n").map_err(|error| error.to_string())?;
    }
    stream
        .write_all(b"Connection: close\r\n\r\n")
        .and_then(|_| stream.write_all(body))
        .map_err(|error| format!("registry.request.failed: {error}"))?;
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .map_err(|_| "registry.response.interrupted")?;
    let boundary = response
        .windows(4)
        .position(|value| value == b"\r\n\r\n")
        .ok_or("registry.response.interrupted")?;
    let headers = std::str::from_utf8(&response[..boundary]).unwrap_or_default();
    match headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
    {
        Some("200") => {
            let body = &response[boundary + 4..];
            if let Some((_, length)) = headers
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("Content-Length"))
            {
                match length.trim().parse::<usize>() {
                    Ok(length) if body.len() < length => {
                        return Err("registry.response.interrupted".into())
                    }
                    Ok(length) if body.len() == length => {}
                    _ => return Err("registry.response.invalid".into()),
                }
            }
            Ok(body.to_vec())
        }
        Some("401") if token.is_none() => Err("registry.auth.login_required".into()),
        Some("401" | "403") => Err("registry.auth.denied".into()),
        _ => Err("registry.publish.conflict".into()),
    }
}

pub fn decode_hex<const N: usize>(value: &str) -> Result<[u8; N], ()> {
    if value.len() != N * 2 || !value.is_ascii() {
        return Err(());
    }
    let mut bytes = [0_u8; N];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).map_err(|_| ())?;
    }
    Ok(bytes)
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
