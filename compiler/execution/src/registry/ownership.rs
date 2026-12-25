//! 隔離されたレジストリの公開元、配布名、移管履歴、公開成果物を管理する。

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use reml_contracts::build::RunArtifactMetadata;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    names, PreparedPublication, PublishPlan, PublishReceipt, PublishedRelease,
    PUBLISH_RECEIPT_SCHEMA,
};
use crate::project::LanguageProfileSelection;

mod mutations;
mod uploads;
use mutations::MutationReceipt;
pub use mutations::{lookup as mutation_result, mutate, Channel, MutationRequest, Operation};
pub use uploads::{append_registry_upload, begin_registry_upload, finish_registry_upload};

const INDEX_SCHEMA: &str = "reml.registry-index/1";
const POLICY_SCHEMA: &str = "reml.registry-policy/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema: String,
    publishers: BTreeMap<String, Publisher>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Publisher {
    token_sha256: String,
    #[serde(default)]
    namespaces: BTreeSet<String>,
    #[serde(default)]
    unqualified: bool,
}

impl Policy {
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let policy: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("registry.policy.invalid: {error}"))?;
        let mut tokens = BTreeSet::new();
        if policy.schema != POLICY_SCHEMA
            || policy.publishers.is_empty()
            || !policy.publishers.iter().all(|(name, publisher)| {
                names::component(name)
                    && valid_digest(&publisher.token_sha256)
                    && tokens.insert(&publisher.token_sha256)
                    && publisher.namespaces.iter().all(|namespace| {
                        names::publication_namespace(&format!("{namespace}/check"))
                            .is_ok_and(|parsed| parsed == Some(namespace.as_str()))
                    })
            })
        {
            return Err("registry.policy.invalid".into());
        }
        Ok(policy)
    }

    fn authenticate(&self, token: &str) -> Result<&str, String> {
        if token.is_empty() {
            return Err("registry.auth.missing".into());
        }
        let digest = format!("{:x}", Sha256::digest(token.as_bytes()));
        self.publishers
            .iter()
            .find(|(_, publisher)| {
                publisher
                    .token_sha256
                    .bytes()
                    .zip(digest.bytes())
                    .fold(0, |diff, (left, right)| diff | (left ^ right))
                    == 0
            })
            .map(|(name, _)| name.as_str())
            .ok_or_else(|| "registry.auth.invalid".into())
    }

    fn authorize(&self, publisher: &str, name: &str) -> Result<bool, String> {
        let namespace = names::publication_namespace(name)?;
        let publisher = self
            .publishers
            .get(publisher)
            .ok_or("registry.publisher.unknown")?;
        if !namespace.map_or(publisher.unqualified, |namespace| {
            publisher.namespaces.contains(namespace)
        }) {
            return Err("registry.namespace.denied".into());
        }
        // 信頼済みポリシーの reml 権限はコアチームだけに付与する。
        Ok(namespace == Some("reml"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationNotice {
    pub destination: String,
    pub since_unix: u64,
    pub until_unix: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RenameRequest {
    pub destination: String,
    pub until_unix: u64,
}

#[derive(Serialize, Deserialize)]
struct NameState {
    owner: String,
    ownership_revision: u64,
    official: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    migration: Option<MigrationNotice>,
}

#[derive(Serialize, Deserialize)]
struct Release {
    version: String,
    checksum: String,
    artifact: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    distribution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    discovery: Option<super::discovery::Discovery>,
    language: LanguageProfileSelection,
    publisher: String,
    official: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    publication_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    publication_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deprecated: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<Channel>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    yanked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    yank_reason: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Transfer {
    id: u64,
    name: String,
    from: String,
    to: String,
    ownership_revision: u64,
    proposed_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    rename: Option<RenameRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accepted_unix: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct RegistryIndex {
    schema: String,
    revision: u64,
    names: BTreeMap<String, NameState>,
    packages: BTreeMap<String, Vec<Release>>,
    transfers: BTreeMap<u64, Transfer>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    mutation_receipts: BTreeMap<String, MutationReceipt>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    publication_receipts: BTreeMap<String, PublishReceipt>,
}

impl RegistryIndex {
    fn empty() -> Self {
        Self {
            schema: INDEX_SCHEMA.into(),
            revision: 0,
            names: BTreeMap::new(),
            packages: BTreeMap::new(),
            transfers: BTreeMap::new(),
            mutation_receipts: BTreeMap::new(),
            publication_receipts: BTreeMap::new(),
        }
    }

    pub fn read(root: &Path) -> Result<Self, String> {
        let data = fs::read(root.join("index.json"))
            .map_err(|error| format!("registry.index.read_failed: {error}"))?;
        let index: Self = serde_json::from_slice(&data)
            .map_err(|error| format!("registry.index.invalid: {error}"))?;
        if index.schema != INDEX_SCHEMA {
            return Err("registry.index.schema_unsupported".into());
        }
        Ok(index)
    }

    fn bump_revision(&mut self) -> Result<u64, String> {
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or("registry.revision.exhausted")?;
        Ok(self.revision)
    }

    pub(crate) fn locked_artifact(
        &self,
        root: &Path,
        name: &str,
        version: &str,
        checksum: &str,
    ) -> Result<PathBuf, String> {
        let release = self
            .packages
            .get(name)
            .and_then(|releases| releases.iter().find(|release| release.version == version))
            .ok_or("registry.release.not_found")?;
        if !release.checksum.eq_ignore_ascii_case(checksum) {
            return Err("registry.release.checksum_mismatch".into());
        }
        let digest = release
            .checksum
            .strip_prefix("sha256:")
            .filter(|value| valid_digest(value))
            .ok_or("registry.release.checksum_invalid")?;
        let path = root.join("objects").join(digest);
        let file = fs::symlink_metadata(&path)
            .map_err(|error| format!("registry.artifact.unavailable: {error}"))?;
        if !file.is_file() {
            return Err("registry.artifact.path_invalid".into());
        }
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("registry.artifact.unavailable: {error}"))?;
        let root = root
            .canonicalize()
            .map_err(|error| format!("registry.directory.invalid: {error}"))?;
        if !canonical.starts_with(root.join("objects")) {
            return Err("registry.artifact.path_invalid".into());
        }
        Ok(canonical)
    }
}

pub fn initialize(root: &Path, policy_file: &Path) -> Result<(), String> {
    let policy =
        fs::read(policy_file).map_err(|error| format!("registry.policy.read_failed: {error}"))?;
    Policy::parse(&policy)?;
    fs::create_dir(root).map_err(|error| format!("registry.directory.create_failed: {error}"))?;
    let result = (|| {
        fs::create_dir(root.join("objects")).map_err(|error| error.to_string())?;
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join(".registry.lock"))
            .map_err(|error| error.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(root).map_err(|error| error.to_string())?;
        file.write_all(&policy)
            .and_then(|()| file.as_file().sync_all())
            .map_err(|error| error.to_string())?;
        file.persist_noclobber(root.join("policy.json"))
            .map_err(|error| error.to_string())?;
        write_index(root, &RegistryIndex::empty())
    })();
    if result.is_err() {
        let _ = fs::remove_file(root.join(".registry.lock"));
        let _ = fs::remove_file(root.join("policy.json"));
        let _ = fs::remove_dir(root.join("objects"));
        let _ = fs::remove_dir(root);
    }
    result
}

fn write_index(root: &Path, index: &RegistryIndex) -> Result<(), String> {
    let mut output = tempfile::NamedTempFile::new_in(root).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut output, index).map_err(|error| error.to_string())?;
    output
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    output
        .persist(root.join("index.json"))
        .map_err(|error| format!("registry.index.commit_failed: {error}"))?;
    Ok(())
}

/// Holds the registry lock until it is dropped.
///
/// Closing the file is not enough: a process that another thread is starting holds a copy of the
/// descriptor for a moment, and the copy would keep the lock.
struct RegistryLock(fs::File);

impl RegistryLock {
    fn exclusive(root: &Path) -> Result<Self, String> {
        Self::acquire(root, true, fs::File::try_lock)
    }

    fn shared(root: &Path) -> Result<Self, String> {
        Self::acquire(root, false, fs::File::try_lock_shared)
    }

    fn acquire(
        root: &Path,
        write: bool,
        lock: impl FnOnce(&fs::File) -> Result<(), fs::TryLockError>,
    ) -> Result<Self, String> {
        let file = OpenOptions::new()
            .read(true)
            .write(write)
            .open(root.join(".registry.lock"))
            .map_err(|error| format!("registry.directory.invalid: {error}"))?;
        lock(&file).map_err(|error| format!("registry.transaction.conflict: {error}"))?;
        Ok(Self(file))
    }
}

impl Drop for RegistryLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn edit<T>(
    root: &Path,
    token: &str,
    update: impl FnOnce(&mut RegistryIndex, &Policy, &str) -> Result<T, String>,
) -> Result<T, String> {
    let _lock = RegistryLock::exclusive(root)?;
    let policy = read_policy(root)?;
    let actor = policy.authenticate(token)?;
    let mut index = RegistryIndex::read(root)?;
    let previous = index.revision;
    let receipt = update(&mut index, &policy, actor)?;
    if index.revision != previous {
        write_index(root, &index)?;
    }
    Ok(receipt)
}

fn read_policy(root: &Path) -> Result<Policy, String> {
    let policy = fs::read(root.join("policy.json"))
        .map_err(|error| format!("registry.policy.read_failed: {error}"))?;
    Policy::parse(&policy)
}

pub fn file_scope(root: &Path) -> Result<String, String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("registry.directory.invalid: {error}"))?;
    Ok(format!("file:{}", root.display()))
}

pub fn publish(
    root: &Path,
    token: &str,
    publication: &PreparedPublication,
) -> Result<PublishReceipt, String> {
    let plan = &publication.plan;
    if let Some(artifact) = &plan.publication_artifact {
        artifact.validate(plan, &file_scope(root)?)?;
    }
    edit(root, token, |index, policy, publisher| {
        let official = authorize_publication(index, policy, publisher, &plan.package)?;
        if let Some(receipt) = publication_replay(index, plan)? {
            return Ok(receipt);
        }
        let (bytes, digest) = publication_artifact(publication)?;
        commit_publication(
            root,
            index,
            publisher,
            official,
            PublicationContent {
                plan,
                language: &publication.language,
                digest: &digest,
                bytes: Some(&bytes),
            },
        )
    })
}

fn authorize_publication(
    index: &RegistryIndex,
    policy: &Policy,
    publisher: &str,
    package: &str,
) -> Result<bool, String> {
    let official = policy.authorize(publisher, package)?;
    if let Some(name) = index.names.get(package) {
        if name.migration.is_some() {
            return Err("registry.name.retired".into());
        }
        if name.owner != publisher {
            return Err("registry.owner.denied".into());
        }
    }
    Ok(official)
}

fn publication_replay(
    index: &RegistryIndex,
    plan: &PublishPlan,
) -> Result<Option<PublishReceipt>, String> {
    let Some(recorded) = index.publication_receipts.get(&plan.idempotency_key) else {
        return Ok(None);
    };
    let Some(release) = recorded.release.as_ref() else {
        return Err("registry.publish.receipt_mismatch".into());
    };
    let distribution = publication_distribution(plan)?;
    if recorded.package != plan.package
        || release.version != plan.distribution.version
        || release.distribution_sha256 != crate::cache::sha256_bytes(&distribution)
        || plan
            .publication_artifact
            .as_ref()
            .is_some_and(|artifact| artifact.sha256 != release.artifact_sha256)
    {
        return Err("registry.publish.replay_conflict".into());
    }
    let mut receipt = recorded.clone();
    receipt.status = "unchanged".into();
    Ok(Some(receipt))
}

struct PublicationContent<'a> {
    plan: &'a PublishPlan,
    language: &'a LanguageProfileSelection,
    digest: &'a str,
    bytes: Option<&'a [u8]>,
}

fn matching_release<'a>(
    index: &'a RegistryIndex,
    plan: &PublishPlan,
    checksum: &str,
    distribution_path: &str,
    language: &LanguageProfileSelection,
    publication_identity: Option<&str>,
) -> Result<Option<&'a Release>, String> {
    let existing = index.packages.get(&plan.package).and_then(|releases| {
        releases
            .iter()
            .find(|release| release.version == plan.distribution.version)
    });
    if let Some(release) = existing {
        if release.checksum != checksum
            || release.distribution.as_deref() != Some(distribution_path)
            || &release.language != language
            || matches!((release.publication_identity.as_deref(), publication_identity), (Some(previous), Some(current)) if previous != current)
        {
            return Err(
                "registry.release.conflict: 成果物と配布情報を変更するには新しい版が必要です"
                    .into(),
            );
        }
    }
    Ok(existing)
}

fn publication_distribution(plan: &PublishPlan) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&plan.distribution).map_err(|error| error.to_string())
}

fn check_license(
    root: &Path,
    plan: &PublishPlan,
    digest: &str,
) -> Result<super::license_policy::LicenseDecision, String> {
    let mut decision =
        super::license_policy::LicensePolicy::load(Some(root))?.evaluate(plan, digest)?;
    decision.policy_source = Some("registry".into());
    if decision.registry.is_none() {
        decision.registry = Some(root.display().to_string());
    }
    Ok(decision)
}

fn license_refusal(
    plan: &PublishPlan,
    decision: super::license_policy::LicenseDecision,
) -> PublishReceipt {
    PublishReceipt {
        schema: PUBLISH_RECEIPT_SCHEMA.into(),
        package: plan.package.clone(),
        idempotency_key: plan.idempotency_key.clone(),
        status: match decision.status {
            super::license_policy::LicenseDecisionStatus::Rejected => "rejected",
            _ => "review_required",
        }
        .into(),
        release: None,
        reused_artifacts: Vec::new(),
        license_decision: Some(decision),
    }
}

fn commit_publication(
    root: &Path,
    index: &mut RegistryIndex,
    publisher: &str,
    official: bool,
    content: PublicationContent<'_>,
) -> Result<PublishReceipt, String> {
    let PublicationContent {
        plan,
        language,
        digest,
        bytes,
    } = content;
    let distribution = publication_distribution(plan)?;
    let distribution_digest = crate::cache::sha256_bytes(&distribution);
    let distribution_path = format!("objects/{distribution_digest}");
    let version = &plan.distribution.version;
    let checksum = format!("sha256:{digest}");
    let publication_identity = plan
        .publication_artifact
        .as_ref()
        .map(|artifact| artifact.release_identity(plan))
        .transpose()?;
    let existing = matching_release(
        index,
        plan,
        &checksum,
        &distribution_path,
        language,
        publication_identity.as_deref(),
    )?;
    let decision = check_license(root, plan, digest)?;
    if !decision.allows_publication() {
        return Ok(license_refusal(plan, decision));
    }
    let reused = root.join("objects").join(digest).is_file();
    if let Some(bytes) = bytes {
        store_object(root, digest, bytes)?;
    }
    store_object(root, &distribution_digest, &distribution)?;
    let (status, revision) = if let Some(release) = existing {
        ("unchanged", release.publication_revision)
    } else {
        let revision = index.bump_revision()?;
        index
            .names
            .entry(plan.package.clone())
            .or_insert_with(|| NameState {
                owner: publisher.into(),
                ownership_revision: revision,
                official,
                migration: None,
            });
        index
            .packages
            .entry(plan.package.clone())
            .or_default()
            .push(Release {
                version: version.clone(),
                checksum,
                artifact: format!("objects/{digest}"),
                distribution: Some(distribution_path),
                description: plan.distribution.description.clone(),
                discovery: plan.distribution.discovery.clone(),
                language: language.clone(),
                publisher: publisher.into(),
                official,
                publication_revision: Some(revision),
                publication_identity,
                deprecated: None,
                channel: None,
                yanked: false,
                yank_reason: None,
            });
        ("published", Some(revision))
    };
    let receipt = PublishReceipt {
        schema: PUBLISH_RECEIPT_SCHEMA.into(),
        package: plan.package.clone(),
        idempotency_key: plan.idempotency_key.clone(),
        status: status.into(),
        release: Some(PublishedRelease {
            version: version.clone(),
            artifact_sha256: digest.into(),
            distribution_sha256: distribution_digest,
            revision,
        }),
        reused_artifacts: if reused {
            vec![digest.into()]
        } else {
            Vec::new()
        },
        license_decision: Some(decision),
    };
    if status == "published" {
        index
            .publication_receipts
            .insert(plan.idempotency_key.clone(), receipt.clone());
    }
    Ok(receipt)
}

fn publication_artifact(publication: &PreparedPublication) -> Result<(Vec<u8>, String), String> {
    let metadata = &publication.plan.metadata;
    let file = artifact_path(metadata)?;
    let bytes =
        fs::read(&file).map_err(|error| format!("publish.artifact.read_failed: {error}"))?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    verify_artifact_digest(metadata, &file, &digest)?;
    Ok((bytes, digest))
}

pub(super) fn artifact_path(metadata: &RunArtifactMetadata) -> Result<PathBuf, String> {
    let root = Path::new(&metadata.artifact_path);
    let file = if root.is_dir() {
        metadata
            .artifact_kind
            .file_names()
            .iter()
            .map(|name| root.join(name))
            .find(|path| path.is_file())
            .ok_or("publish.artifact.unavailable")?
    } else {
        root.to_owned()
    };
    if !fs::symlink_metadata(&file).is_ok_and(|file| file.is_file()) {
        return Err("publish.artifact.unavailable".into());
    }
    Ok(file)
}

pub(super) fn verify_artifact_digest(
    metadata: &RunArtifactMetadata,
    file: &Path,
    digest: &str,
) -> Result<(), String> {
    let expected = file
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| metadata.digests.get(name))
        .ok_or("publish.metadata.artifact_digest_missing: reml build")?;
    if !expected.eq_ignore_ascii_case(digest) {
        return Err(
            "publish.artifact.checksum_mismatch: ビルド時の成果物を復元するか再ビルドしてください"
                .into(),
        );
    }
    Ok(())
}

fn store_object(root: &Path, digest: &str, bytes: &[u8]) -> Result<(), String> {
    let objects = root.join("objects");
    let path = objects.join(digest);
    if path.exists() {
        if !fs::symlink_metadata(&path).is_ok_and(|file| file.is_file())
            || !fs::read(&path).is_ok_and(|existing| existing == bytes)
        {
            return Err("registry.artifact.checksum_mismatch".into());
        }
        return Ok(());
    }
    let mut output =
        tempfile::NamedTempFile::new_in(&objects).map_err(|error| error.to_string())?;
    output
        .write_all(bytes)
        .and_then(|()| output.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    output
        .persist_noclobber(path)
        .map_err(|error| format!("registry.artifact.commit_failed: {error}"))?;
    Ok(())
}

pub fn propose_transfer(
    root: &Path,
    token: &str,
    name: &str,
    to: &str,
    rename: Option<RenameRequest>,
) -> Result<Transfer, String> {
    edit(root, token, |index, policy, actor| {
        let current = index.names.get(name).ok_or("registry.name.not_found")?;
        if current.owner != actor {
            return Err("registry.owner.denied".into());
        }
        policy.authorize(actor, name)?;
        let now = unix_now()?;
        check_destination(index, policy, name, to, rename.as_ref(), now)?;
        let ownership_revision = current.ownership_revision;
        let id = index.bump_revision()?;
        let transfer = Transfer {
            id,
            name: name.into(),
            from: actor.into(),
            to: to.into(),
            ownership_revision,
            proposed_unix: now,
            rename,
            accepted_unix: None,
        };
        index.transfers.insert(id, transfer.clone());
        Ok(transfer)
    })
}

pub fn accept_transfer(root: &Path, token: &str, id: u64) -> Result<Transfer, String> {
    edit(root, token, |index, policy, actor| {
        let mut transfer = index
            .transfers
            .get(&id)
            .cloned()
            .ok_or("registry.transfer.not_found")?;
        if transfer.to != actor {
            return Err("registry.transfer.approver_mismatch".into());
        }
        if transfer.accepted_unix.is_some() {
            return Ok(transfer);
        }
        let current = index
            .names
            .get(&transfer.name)
            .ok_or("registry.name.not_found")?;
        if current.owner != transfer.from
            || current.ownership_revision != transfer.ownership_revision
        {
            return Err("registry.transfer.stale".into());
        }
        policy.authorize(&transfer.from, &transfer.name)?;
        let now = unix_now()?;
        let official = check_destination(
            index,
            policy,
            &transfer.name,
            actor,
            transfer.rename.as_ref(),
            now,
        )?;
        let revision = index.bump_revision()?;
        let current = index
            .names
            .get_mut(&transfer.name)
            .ok_or("registry.name.not_found")?;
        current.ownership_revision = revision;
        if let Some(rename) = &transfer.rename {
            current.migration = Some(MigrationNotice {
                destination: rename.destination.clone(),
                since_unix: now,
                until_unix: rename.until_unix,
            });
            index.names.insert(
                rename.destination.clone(),
                NameState {
                    owner: actor.into(),
                    ownership_revision: revision,
                    official,
                    migration: None,
                },
            );
        } else {
            current.owner = actor.into();
            current.official = official;
        }
        transfer.accepted_unix = Some(now);
        index.transfers.insert(id, transfer.clone());
        Ok(transfer)
    })
}

fn check_destination(
    index: &RegistryIndex,
    policy: &Policy,
    name: &str,
    to: &str,
    rename: Option<&RenameRequest>,
    now: u64,
) -> Result<bool, String> {
    let current = index.names.get(name).ok_or("registry.name.not_found")?;
    if current.migration.is_some() {
        return Err("registry.name.retired".into());
    }
    if let Some(rename) = rename {
        if rename.until_unix <= now {
            return Err("registry.migration.period_invalid".into());
        }
        if index.names.contains_key(&rename.destination) {
            return Err("registry.name.unavailable".into());
        }
        return policy.authorize(to, &rename.destination);
    }
    if current.owner == to {
        return Err("registry.transfer.same_owner".into());
    }
    policy.authorize(to, name)
}

pub fn inspect(root: &Path, name: &str) -> Result<serde_json::Value, String> {
    names::distribution_namespace(name)?;
    let index = RegistryIndex::read(root)?;
    let name_state = index.names.get(name).ok_or("registry.name.not_found")?;
    let releases = index
        .packages
        .get(name)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let transfers = index
        .transfers
        .values()
        .filter(|transfer| {
            transfer.name == name
                || transfer
                    .rename
                    .as_ref()
                    .is_some_and(|rename| rename.destination == name)
        })
        .collect::<Vec<_>>();
    Ok(
        serde_json::json!({"schema": "reml.registry-package/1", "name": name, "owner": name_state.owner,
        "official": name_state.official, "revision": index.revision, "migration": name_state.migration, "releases": releases, "transfers": transfers}),
    )
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn unix_now() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| format!("registry.clock.invalid: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_registry_lock_is_free_while_a_copy_of_its_descriptor_is_open() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(".registry.lock"), "").unwrap();
        let lock = RegistryLock::exclusive(root.path()).unwrap();
        let copy = lock.0.try_clone().unwrap();
        assert!(RegistryLock::shared(root.path()).is_err());
        drop(lock);
        let readers = [(); 2].map(|()| RegistryLock::shared(root.path()).unwrap());
        assert!(RegistryLock::exclusive(root.path()).is_err());
        drop(readers);
        assert!(RegistryLock::exclusive(root.path()).is_ok());
        drop(copy);
    }
}
