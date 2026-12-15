//! 隔離レジストリでアップロード位置と確定済みの公開記録を保持する。

use super::{
    authorize_publication, check_license, commit_publication, edit, license_refusal,
    matching_release, publication_distribution, publication_replay, PublicationContent,
};
use crate::registry::{
    upload::valid_digest, write_json_transaction, PublicationArtifact, PublicationStart,
    PublishPlan, PublishReceipt, UploadChunk, UploadProgress,
};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

pub fn begin_registry_upload(
    root: &Path,
    registry: &str,
    token: &str,
    plan: &PublishPlan,
) -> Result<PublicationStart, String> {
    let artifact = plan
        .publication_artifact
        .as_ref()
        .ok_or("registry.upload.offer_missing")?;
    artifact.validate(plan, registry)?;
    edit(root, token, |index, policy, publisher| {
        authorize_publication(index, policy, publisher, &plan.package)?;
        if let Some(receipt) = publication_replay(index, plan)? {
            return Ok(PublicationStart::Complete(receipt));
        }
        let distribution = crate::cache::sha256_bytes(&publication_distribution(plan)?);
        matching_release(
            index,
            plan,
            &format!("sha256:{}", artifact.sha256),
            &format!("objects/{distribution}"),
            &artifact.language,
            Some(&artifact.release_identity(plan)?),
        )?;
        let decision = check_license(root, plan, &artifact.sha256)?;
        if !decision.allows_publication() {
            return Ok(PublicationStart::Complete(license_refusal(plan, decision)));
        }
        let paths = Paths::new(root, &plan.idempotency_key)?;
        paths.ensure_directory()?;
        if let Some(existing) = paths.plan()? {
            if existing.idempotency_key != plan.idempotency_key {
                return Err("registry.publish.replay_conflict".into());
            }
            let recorded = existing
                .publication_artifact
                .as_ref()
                .ok_or("registry.upload.offer_missing")?;
            recorded.validate(&existing, registry)?;
        } else {
            write_json_transaction(&paths.offer, plan)?;
        }
        paths.progress(plan, artifact).map(PublicationStart::Upload)
    })
}

pub fn append_registry_upload(
    root: &Path,
    registry: &str,
    token: &str,
    key: &str,
    chunk: &UploadChunk,
) -> Result<UploadProgress, String> {
    let paths = Paths::new(root, key)?;
    let bytes = chunk.decode()?;
    edit(root, token, |index, policy, publisher| {
        let plan = paths.plan()?.ok_or("registry.upload.unknown")?;
        let artifact = paths.checked_artifact(&plan, registry, key)?;
        authorize_publication(index, policy, publisher, &plan.package)?;
        let progress = paths.progress(&plan, artifact)?;
        let end = chunk
            .offset
            .checked_add(bytes.len() as u64)
            .ok_or("registry.upload.offset_invalid")?;
        if end > artifact.size || chunk.offset > progress.received {
            return Err("registry.upload.offset_mismatch".into());
        }
        if progress.reused {
            verify_prefix(&paths.object(artifact), chunk.offset, &bytes)?;
            return Ok(progress);
        }
        let overlap = (progress.received - chunk.offset).min(bytes.len() as u64) as usize;
        if overlap != 0 {
            verify_prefix(&paths.partial, chunk.offset, &bytes[..overlap])?;
        }
        if overlap < bytes.len() {
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&paths.partial)
                .map_err(|error| format!("registry.upload.write_failed: {error}"))?;
            if let Err(error) = file
                .write_all(&bytes[overlap..])
                .and_then(|()| file.sync_data())
            {
                let _ = file.set_len(progress.received);
                return Err(format!("registry.upload.write_failed: {error}"));
            }
        }
        Ok(UploadProgress::new(
            &plan,
            artifact,
            progress.received.max(end),
            false,
        ))
    })
}

pub fn finish_registry_upload(
    root: &Path,
    registry: &str,
    token: &str,
    key: &str,
) -> Result<PublishReceipt, String> {
    let paths = Paths::new(root, key)?;
    let result = edit(root, token, |index, policy, publisher| {
        let plan = paths.plan()?.ok_or("registry.upload.unknown")?;
        let artifact = paths.checked_artifact(&plan, registry, key)?;
        let official = authorize_publication(index, policy, publisher, &plan.package)?;
        if let Some(receipt) = publication_replay(index, &plan)? {
            return Ok(receipt);
        }
        let progress = paths.progress(&plan, artifact)?;
        if progress.received != artifact.size {
            return Err(format!(
                "registry.upload.incomplete: 受領済み {} バイト",
                progress.received
            ));
        }
        let bytes = if progress.reused {
            None
        } else {
            let bytes = fs::read(&paths.partial)
                .map_err(|error| format!("registry.upload.read_failed: {error}"))?;
            if bytes.len() as u64 != artifact.size
                || crate::cache::sha256_bytes(&bytes) != artifact.sha256
            {
                fs::remove_file(&paths.partial)
                    .map_err(|error| format!("registry.upload.reset_failed: {error}"))?;
                return Err("registry.artifact.checksum_mismatch".into());
            }
            Some(bytes)
        };
        commit_publication(
            root,
            index,
            publisher,
            official,
            PublicationContent {
                plan: &plan,
                language: &artifact.language,
                digest: &artifact.sha256,
                bytes: bytes.as_deref(),
            },
        )
    })?;
    if result.status == "published" || result.status == "unchanged" {
        // 公開記録の確定後に転送データを整理する。署名済みの要求は再照会に使う。
        let _ = fs::remove_file(paths.partial);
    }
    Ok(result)
}

struct Paths<'a> {
    root: &'a Path,
    directory: PathBuf,
    offer: PathBuf,
    partial: PathBuf,
}

impl<'a> Paths<'a> {
    fn new(root: &'a Path, key: &str) -> Result<Self, String> {
        if !valid_digest(key) {
            return Err("registry.upload.key_invalid".into());
        }
        let directory = root.join("uploads");
        let offer = directory.join(format!("{key}.json"));
        let partial = directory.join(format!("{key}.part"));
        Ok(Self {
            root,
            directory,
            offer,
            partial,
        })
    }

    fn ensure_directory(&self) -> Result<(), String> {
        match fs::create_dir(&self.directory) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                self.check_directory()
            }
            Err(error) => Err(format!("registry.upload.directory_unavailable: {error}")),
        }
    }

    fn check_directory(&self) -> Result<(), String> {
        if fs::symlink_metadata(&self.directory).is_ok_and(|metadata| metadata.is_dir()) {
            Ok(())
        } else {
            Err("registry.upload.directory_invalid".into())
        }
    }

    fn plan(&self) -> Result<Option<PublishPlan>, String> {
        self.check_directory()?;
        if self.length(&self.offer)?.is_none() {
            return Ok(None);
        }
        let bytes = fs::read(&self.offer)
            .map_err(|error| format!("registry.upload.read_failed: {error}"))?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "registry.upload.offer_invalid".into())
    }

    fn checked_artifact<'b>(
        &self,
        plan: &'b PublishPlan,
        registry: &str,
        key: &str,
    ) -> Result<&'b PublicationArtifact, String> {
        if plan.idempotency_key != key {
            return Err("registry.publish.replay_conflict".into());
        }
        let artifact = plan
            .publication_artifact
            .as_ref()
            .ok_or("registry.upload.offer_missing")?;
        artifact.validate(plan, registry)?;
        Ok(artifact)
    }

    fn object(&self, artifact: &PublicationArtifact) -> PathBuf {
        self.root.join("objects").join(&artifact.sha256)
    }

    fn progress(
        &self,
        plan: &PublishPlan,
        artifact: &PublicationArtifact,
    ) -> Result<UploadProgress, String> {
        let object = self.object(artifact);
        if self.length(&object)?.is_some() {
            artifact.verify_path(&object)?;
            return Ok(UploadProgress::new(plan, artifact, artifact.size, true));
        }
        let received = self.length(&self.partial)?.unwrap_or(0);
        if received > artifact.size {
            return Err("registry.upload.offset_mismatch".into());
        }
        Ok(UploadProgress::new(plan, artifact, received, false))
    }

    fn length(&self, path: &Path) -> Result<Option<u64>, String> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => Ok(Some(metadata.len())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => Err("registry.upload.path_invalid".into()),
        }
    }
}

fn verify_prefix(path: &Path, offset: u64, expected: &[u8]) -> Result<(), String> {
    let mut file =
        fs::File::open(path).map_err(|error| format!("registry.upload.read_failed: {error}"))?;
    let mut current = vec![0; expected.len()];
    file.seek(SeekFrom::Start(offset))
        .and_then(|_| file.read_exact(&mut current))
        .map_err(|error| format!("registry.upload.read_failed: {error}"))?;
    if current != expected {
        return Err("registry.upload.chunk_conflict".into());
    }
    Ok(())
}
