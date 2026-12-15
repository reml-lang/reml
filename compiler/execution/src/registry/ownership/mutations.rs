//! 公開済みリリースの更新と、確定済みの結果の照会。

use super::{edit, unix_now, Policy, RegistryIndex, Release};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Operation {
    Deprecate { reason: String },
    Promote { channel: Channel },
    Restore,
    Yank { reason: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Stable,
    Beta,
    Canary,
}

pub struct MutationRequest<'a> {
    pub release: &'a str,
    pub key: &'a str,
    pub expected_revision: u64,
    pub deadline_unix: u64,
    pub operation: Operation,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct MutationReceipt {
    schema: String,
    idempotency_key: String,
    package: String,
    version: String,
    #[serde(flatten)]
    operation: Operation,
    status: String,
    before_revision: u64,
    revision: u64,
    actor: String,
    applied_unix: u64,
}

pub fn mutate(
    root: &Path,
    token: &str,
    request: MutationRequest<'_>,
) -> Result<MutationReceipt, String> {
    let (package, version) = release_identity(request.release)?;
    validate_key(request.key)?;
    match &request.operation {
        Operation::Deprecate { reason } | Operation::Yank { reason }
            if reason.trim().is_empty() || reason.len() > 4096 =>
        {
            return Err("registry.mutation.reason_invalid".into());
        }
        _ => {}
    }
    edit(root, token, |index, policy, actor| {
        authorize(index, policy, actor, package)?;
        let applied_unix = unix_now()?;
        if applied_unix >= request.deadline_unix {
            return Err(
                "registry.mutation.deadline_expired: 同じキーで結果を照会してください".into(),
            );
        }
        if let Some(prior) = index.mutation_receipts.get(request.key) {
            if prior.package != package
                || prior.version != version
                || prior.operation != request.operation
                || prior.before_revision != request.expected_revision
            {
                return Err("registry.mutation.replay_conflict: ReplayConflict".into());
            }
            return Ok(prior.clone());
        }
        let before_revision = index.revision;
        if before_revision != request.expected_revision {
            return Err(format!(
                "registry.mutation.revision_mismatch: RevisionMismatch。期待した版 {}、現在の版 {before_revision}。最新の状態を読み直してください",
                request.expected_revision,
            ));
        }
        let position = index
            .packages
            .get(package)
            .and_then(|releases| {
                releases
                    .iter()
                    .position(|release| release.version == version)
            })
            .ok_or("registry.release.not_found")?;
        let revision = index.bump_revision()?;
        let release = &mut index
            .packages
            .get_mut(package)
            .expect("対象リリースを確認済み")[position];
        Operation::apply(&request.operation, release);
        let receipt = MutationReceipt {
            schema: "reml.registry-mutation-receipt/1".into(),
            idempotency_key: request.key.into(),
            package: package.into(),
            version: version.into(),
            operation: request.operation,
            status: "applied".into(),
            before_revision,
            revision,
            actor: actor.into(),
            applied_unix,
        };
        index
            .mutation_receipts
            .insert(request.key.into(), receipt.clone());
        Ok(receipt)
    })
}

pub fn lookup(
    root: &Path,
    token: &str,
    release: &str,
    key: &str,
) -> Result<Option<MutationReceipt>, String> {
    let (package, version) = release_identity(release)?;
    validate_key(key)?;
    let lock = fs::File::open(root.join(".registry.lock"))
        .map_err(|error| format!("registry.directory.invalid: {error}"))?;
    lock.try_lock_shared()
        .map_err(|error| format!("registry.transaction.conflict: {error}"))?;
    let policy = super::read_policy(root)?;
    let actor = policy.authenticate(token)?;
    let index = RegistryIndex::read(root)?;
    authorize(&index, &policy, actor, package)?;
    Ok(index
        .mutation_receipts
        .get(key)
        .filter(|prior| prior.package == package && prior.version == version)
        .cloned())
}

fn authorize(
    index: &RegistryIndex,
    policy: &Policy,
    actor: &str,
    package: &str,
) -> Result<(), String> {
    policy.authorize(actor, package)?;
    let name = index
        .names
        .get(package)
        .ok_or("registry.release.not_found")?;
    if name.owner != actor {
        return Err("registry.owner.denied".into());
    }
    Ok(())
}

fn release_identity(release: &str) -> Result<(&str, String), String> {
    let (package, version) = release
        .rsplit_once('@')
        .ok_or("registry.release.identity_invalid")?;
    super::names::publication_namespace(package)?;
    let version =
        semver::Version::parse(version).map_err(|_| "registry.release.version_invalid")?;
    Ok((package, version.to_string()))
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 128 || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err("registry.mutation.key_invalid".into());
    }
    Ok(())
}

impl Operation {
    fn apply(&self, release: &mut Release) {
        match self {
            Self::Deprecate { reason } => release.deprecated = Some(reason.clone()),
            Self::Promote { channel } => release.channel = Some(*channel),
            Self::Restore => {
                release.deprecated = None;
                release.yanked = false;
                release.yank_reason = None;
            }
            Self::Yank { reason } => {
                release.yanked = true;
                release.yank_reason = Some(reason.clone());
            }
        }
    }
}
