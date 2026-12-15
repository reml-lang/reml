//! 署名済みの配布情報を検証し、接続先を選んで保存版を更新する。
use super::plugin_executor::plugin_loader_with_trust_store;
use super::plugin_models::{
    PluginCommandInput, RemotePluginRegistryResolution, RemotePluginRegistryResponse,
};
use super::remote_cache::{
    acquire_remote_registry_cache_lock, evict_remote_registry_cache, remote_registry_cache_dir,
    REMOTE_REGISTRY_CACHE_MAX_ENTRIES,
};
use super::remote_io::{
    fetch_remote_registry_response, RegistryResponse, RemoteRegistryFetchError, ScopedRegistryAuth,
};
use super::remote_materialize::{materialize_remote_plugin_bundle, normalized_registry_metadata};
use super::remote_paths::{resolve_remote_url, sanitize_remote_cache_path};
use super::remote_snapshot::{audit_fetch, AcceptedSnapshot};
use reml_runtime::config::{find_plugin_install_project_root, load_manifest};
use reml_runtime::runtime::plugin::{SignatureStatus, VerificationPolicy};
use reml_runtime::runtime::plugin_contract::PluginArtifactKind;
use reml_runtime_core::config::{manifest::RegistrySection, Manifest};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{env, fs, io, path::Path, time::Duration};

pub(super) fn resolve_remote_plugin_registry(
    input: &PluginCommandInput,
) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
    let mut switches = Vec::new();
    let result = resolve(input, &mut switches);
    let reference = &input.plugin_ref;
    match &result {
        Ok(resolved) => audit_fetch(reference, "accepted", &resolved.fetch_evidence),
        Err(error) => audit_fetch(
            reference,
            "rejected",
            &json!({"reason":error.to_string(), "switches":switches}),
        ),
    }
    result
}

struct RegistryResolution<'a> {
    input: &'a PluginCommandInput,
    registry: &'a RegistrySection,
    upstream: &'a str,
    cache: &'a Path,
}

fn resolve(
    input: &PluginCommandInput,
    switches: &mut Vec<Value>,
) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
    let project_root = find_plugin_install_project_root(env::current_dir()?);
    let manifest = read_registry_manifest(&project_root.join("reml.toml"), &input.plugin_ref)?;
    let upstream = manifest.registry.upstream.as_deref().ok_or_else(|| {
        format!(
            "registry 参照 `{}` の解決には reml.toml の [registry].upstream が必要です",
            input.plugin_ref
        )
    })?;
    let cache = remote_registry_cache_dir(&project_root, upstream, &input.plugin_ref);
    let context = RegistryResolution {
        input,
        registry: &manifest.registry,
        upstream,
        cache: &cache,
    };
    if input.offline_mode {
        if let Some(record) = AcceptedSnapshot::read(&cache)? {
            return context.use_cached(&record, false, switches);
        }
        if input.locked_sha256.is_some() {
            let mut cached = context.read_bundle(&cache)?;
            context.verify_bundle(&cached)?;
            cached.fetch_evidence = json!({"cached":true,"latest_checked":false,
                "signature_verified":false,"publisher_signature_verified":true,
                "artifact_hash_verified":true});
            return Ok(cached);
        }
        return Err(offline_cache_error(
            &input.plugin_ref,
            "metadata",
            "検証済みの配布情報がありません",
        ));
    }
    fs::create_dir_all(&cache)?;
    let _lock = acquire_remote_registry_cache_lock(&cache)?;
    let previous = AcceptedSnapshot::read(&cache)?;
    context.online(previous.as_ref(), switches)
}

impl RegistryResolution<'_> {
    fn online(
        &self,
        previous: Option<&AcceptedSnapshot>,
        switches: &mut Vec<Value>,
    ) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(Duration::from_secs(10))
            .build();
        let mut last_error = None;
        for source in
            std::iter::once(self.upstream).chain(self.registry.mirrors.iter().map(String::as_str))
        {
            let auth = ScopedRegistryAuth::new(source, self.upstream, self.registry.auth.as_ref())?;
            let conditional = previous.filter(|cached| {
                cached.source_url == source
                    && cached.etag.is_some()
                    && self.read_cached(cached).is_ok()
            });
            let fetched = fetch_remote_registry_response(
                &agent,
                source,
                &self.input.plugin_ref,
                &auth,
                conditional.and_then(|cached| cached.etag.as_deref()),
            );
            match fetched {
                Err(error) if error.retryable => {
                    switches.push(json!({"source_url":source,"reason":error.message}));
                    last_error = Some(error.message);
                }
                Err(error) => {
                    switches.push(json!({"source_url":source,"reason":error.message}));
                    return Err(error.into());
                }
                Ok(RegistryResponse::NotModified) => {
                    let record = conditional.ok_or("registry.metadata.unexpected_not_modified")?;
                    if record.current()? {
                        return self.use_cached(record, source == self.upstream, switches);
                    }
                    let reason = format!(
                        "registry.metadata.expired: 保存した配布情報の版 {} は期限切れです",
                        record.version
                    );
                    switches.push(
                        json!({"source_url":source,"reason":reason,"version":record.version,
                        "expires_at_unix":record.expires_at_unix,"signature_verified":true}),
                    );
                    last_error = Some(reason);
                }
                Ok(RegistryResponse::Document { document, etag }) => {
                    validate_response(&document, &self.input.plugin_ref)?;
                    let mut accepted = AcceptedSnapshot::verify(&document, self.registry, self.upstream, source.to_owned(), etag)
                        .map_err(|error| {
                            switches.push(json!({"source_url":source,"reason":error.to_string(),"signature_verified":false}));
                            error
                        })?;
                    let check = accepted
                        .check_version(previous)
                        .and_then(|()| {
                            if accepted.current().map_err(|error| error.to_string())? {
                                Ok(())
                            } else {
                                Err(format!(
                                    "registry.metadata.expired: 配布情報の版 {} は期限切れです",
                                    accepted.version
                                ))
                            }
                        })
                        .and_then(|()| self.check_locked_hash(&document.metadata));
                    if let Err(error) = check {
                        switches.push(json!({"source_url":source,"reason":error,
                            "version":accepted.version,"expires_at_unix":accepted.expires_at_unix,
                            "signature_verified":true}));
                        last_error = Some(error);
                        continue;
                    }
                    if let Some(previous) = previous.filter(|previous| {
                        previous.source_url == source
                            && previous.payload_sha256 == accepted.payload_sha256
                    }) {
                        if let Ok(mut cached) = self.read_cached(previous) {
                            accepted.directory.clone_from(&previous.directory);
                            accepted.publish(self.cache)?;
                            cached.fetch_evidence =
                                accepted.evidence(true, source == self.upstream, switches);
                            return Ok(cached);
                        }
                    }
                    match self.accept(&accepted, &document, &agent, &auth) {
                        Ok(mut fetched) => {
                            fetched.fetch_evidence =
                                accepted.evidence(false, source == self.upstream, switches);
                            return Ok(fetched);
                        }
                        Err(error) => {
                            switches.push(json!({"source_url":source,"reason":error.to_string(),
                                "version":accepted.version,"signature_verified":true}));
                            if error
                                .downcast_ref::<RemoteRegistryFetchError>()
                                .is_some_and(|error| error.retryable)
                            {
                                last_error = Some(error.to_string());
                            } else {
                                return Err(error);
                            }
                        }
                    }
                }
            }
        }
        if let Some(previous) = previous {
            if self.input.locked_sha256.is_some() || previous.current()? {
                return self.use_cached(previous, false, switches);
            }
        }
        Err(last_error
            .unwrap_or_else(|| "registry.metadata.unavailable".into())
            .into())
    }

    fn accept(
        &self,
        record: &AcceptedSnapshot,
        document: &RemotePluginRegistryResponse,
        agent: &ureq::Agent,
        auth: &ScopedRegistryAuth<'_>,
    ) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
        let directory = record.path(self.cache);
        let parent = directory
            .parent()
            .ok_or("registry.metadata.cache_invalid")?;
        fs::create_dir_all(parent)?;
        let staging = tempfile::tempdir_in(parent)?;
        let url = resolve_remote_url(
            &format!("{}/", record.source_url.trim_end_matches('/')),
            &document.bundle_url,
        )?;
        let mut fetched =
            materialize_remote_plugin_bundle(staging.path(), &url, document, agent, auth)?;
        check_cached_registry(staging.path(), &self.input.plugin_ref, &fetched)?;
        self.verify_bundle(&fetched)?;
        if !record.current()? {
            return Err("registry.metadata.expired: 転送中に配布情報が期限切れになりました".into());
        }
        fs::rename(staging.path(), &directory)?;
        if let Err(error) = record.publish(self.cache) {
            let _ = fs::remove_dir_all(&directory);
            return Err(error);
        }
        fetched.bundle_path = directory.join("bundle.json").to_string_lossy().into_owned();
        evict_remote_registry_cache(
            self.cache
                .parent()
                .ok_or("registry.metadata.cache_invalid")?,
            self.cache,
            REMOTE_REGISTRY_CACHE_MAX_ENTRIES,
        )?;
        Ok(fetched)
    }

    fn read_cached(
        &self,
        record: &AcceptedSnapshot,
    ) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
        let plugin_ref = &self.input.plugin_ref;
        let directory = record.path(self.cache);
        let cached = self.read_bundle(&directory)?;
        let document: RemotePluginRegistryResponse =
            serde_json::from_value(cached.remote_metadata.clone())?;
        let verified = AcceptedSnapshot::verify(
            &document,
            self.registry,
            self.upstream,
            record.source_url.clone(),
            record.etag.clone(),
        )?;
        if verified.version != record.version
            || verified.payload_sha256 != record.payload_sha256
            || verified.expires_at_unix != record.expires_at_unix
            || verified.metadata_sha256 != record.metadata_sha256
        {
            return Err(offline_cache_error(
                plugin_ref,
                "metadata",
                "保存した署名と受理記録が一致しません",
            ));
        }
        self.verify_bundle(&cached)?;
        Ok(cached)
    }

    fn read_bundle(
        &self,
        directory: &Path,
    ) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
        let plugin_ref = &self.input.plugin_ref;
        let cached = RemotePluginRegistryResolution {
            bundle_path: directory.join("bundle.json").to_string_lossy().into_owned(),
            metadata: read_cached_json(
                &directory.join("registry-plugin-metadata.normalized.json"),
                plugin_ref,
                "metadata",
            )?,
            remote_metadata: read_cached_json(
                &directory.join("registry-response.json"),
                plugin_ref,
                "metadata",
            )?,
            fetch_evidence: Value::Null,
        };
        check_cached_registry(directory, plugin_ref, &cached)?;
        Ok(cached)
    }

    fn use_cached(
        &self,
        record: &AcceptedSnapshot,
        latest: bool,
        switches: &[Value],
    ) -> Result<RemotePluginRegistryResolution, Box<dyn std::error::Error>> {
        let mut cached = self.read_cached(record)?;
        if !record.current()? && self.input.locked_sha256.is_none() {
            return Err(format!(
                "registry.metadata.expired: 保存した配布情報の版 {} は期限切れです",
                record.version
            )
            .into());
        }
        cached.fetch_evidence = record.evidence(true, latest, switches);
        Ok(cached)
    }

    fn verify_bundle(
        &self,
        cached: &RemotePluginRegistryResolution,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.check_locked_hash(&cached.metadata)?;
        let loader = plugin_loader_with_trust_store(self.input.trust_store_path.as_deref())?;
        let verification =
            loader.verify_bundle_path(&cached.bundle_path, VerificationPolicy::Strict)?;
        if verification.signature_status != Some(SignatureStatus::Verified) {
            return Err("runtime.plugin.offline_signature: 発行元署名を確認できません".into());
        }
        Ok(())
    }

    fn check_locked_hash(&self, metadata: &Value) -> Result<(), String> {
        let Some(expected) = self.input.locked_sha256.as_deref() else {
            return Ok(());
        };
        let kind = match self.input.artifact_kind.unwrap_or(PluginArtifactKind::Wasm) {
            PluginArtifactKind::Native => "native",
            PluginArtifactKind::Wasm => "wasm",
        };
        let matching: Vec<_> = metadata["plugin"]["runtime_artifacts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|artifact| artifact["kind"] == kind)
            .collect();
        if matching.len() != 1
            || !matching[0]["digest"].as_str().is_some_and(|digest| {
                digest
                    .strip_prefix("sha256:")
                    .unwrap_or(digest)
                    .eq_ignore_ascii_case(expected)
            })
        {
            return Err(
                "registry.artifact.lock_mismatch: ロックに対応する成果物を確認できません".into(),
            );
        }
        Ok(())
    }
}

fn check_cached_registry(
    cache_dir: &Path,
    plugin_ref: &str,
    cached: &RemotePluginRegistryResolution,
) -> Result<(), Box<dyn std::error::Error>> {
    let response: RemotePluginRegistryResponse =
        serde_json::from_value(cached.remote_metadata.clone())
            .map_err(|error| offline_cache_error(plugin_ref, "metadata", error))?;
    validate_response(&response, plugin_ref)
        .map_err(|error| offline_cache_error(plugin_ref, "metadata", error))?;
    let normalized = normalized_registry_metadata(&response.metadata)
        .map_err(|error| offline_cache_error(plugin_ref, "metadata", error))?;
    if cached.metadata != normalized {
        return Err(offline_cache_error(
            plugin_ref,
            "metadata",
            "保存した配布情報が応答と一致しません",
        ));
    }
    let bundle = read_cached_json(Path::new(&cached.bundle_path), plugin_ref, "artifact")?;
    let mut paths = Vec::new();
    if let Some(plugins) = bundle["plugins"].as_array() {
        paths.extend(
            plugins
                .iter()
                .filter_map(|plugin| plugin["manifest_path"].as_str()),
        );
    }
    for path in paths {
        let relative = sanitize_remote_cache_path(path)
            .map_err(|error| offline_cache_error(plugin_ref, "artifact", error))?;
        if !cache_dir.join(relative).is_file() {
            return Err(offline_cache_error(
                plugin_ref,
                "artifact",
                format!("成果物がありません ({path})"),
            ));
        }
    }
    if let Some(artifacts) = normalized["plugin"]["runtime_artifacts"].as_array() {
        for artifact in artifacts {
            let check = || -> Result<(), Box<dyn std::error::Error>> {
                let path = artifact["path_or_uri"]
                    .as_str()
                    .ok_or("成果物のパスがありません")?;
                let relative = sanitize_remote_cache_path(path)?;
                let digest = artifact["digest"]
                    .as_str()
                    .ok_or("成果物のハッシュがありません")?;
                let expected = digest.strip_prefix("sha256:").unwrap_or(digest);
                let mut hash = Sha256::new();
                io::copy(&mut fs::File::open(cache_dir.join(relative))?, &mut hash)?;
                if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(expected) {
                    return Err(format!("保存した成果物のハッシュが一致しません ({path})").into());
                }
                Ok(())
            };
            check().map_err(|error| offline_cache_error(plugin_ref, "artifact", error))?;
        }
    }
    let signature = &bundle["signature"];
    if signature.is_null()
        || signature["algorithm"].as_str() == Some("digest-only-v1")
        || signature["signature"].as_str().is_none_or(str::is_empty)
    {
        return Err(offline_cache_error(
            plugin_ref,
            "signature",
            "発行元署名がありません",
        ));
    }
    Ok(())
}

fn read_cached_json(
    path: &Path,
    plugin_ref: &str,
    kind: &str,
) -> Result<Value, Box<dyn std::error::Error>> {
    let bytes = fs::read(path).map_err(|error| {
        offline_cache_error(plugin_ref, kind, format!("{}: {error}", path.display()))
    })?;
    serde_json::from_slice(&bytes).map_err(|error| offline_cache_error(plugin_ref, kind, error))
}

fn offline_cache_error(
    plugin_ref: &str,
    kind: &str,
    detail: impl std::fmt::Display,
) -> Box<dyn std::error::Error> {
    format!(
        "runtime.plugin.offline_{kind}: `{plugin_ref}` の保存データを使用できません ({detail})。接続できるときに同じ信頼設定で `reml plugin verify {plugin_ref}` を実行してください"
    ).into()
}

fn read_registry_manifest(
    manifest_path: &Path,
    plugin_ref: &str,
) -> Result<Manifest, Box<dyn std::error::Error>> {
    if !manifest_path.is_file() {
        return Err(format!(
            "registry 参照 `{plugin_ref}` の解決には reml.toml の [registry].upstream が必要です"
        )
        .into());
    }
    let manifest = load_manifest(manifest_path).map_err(|diagnostic| {
        format!(
            "registry 設定を読むための manifest 解析に失敗しました: {} ({})",
            manifest_path.display(),
            diagnostic.message
        )
    })?;
    Ok(manifest)
}

fn validate_response(
    response: &RemotePluginRegistryResponse,
    plugin_ref: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if response.plugin_ref != plugin_ref {
        return Err(format!(
            "registry response ref mismatch: requested `{plugin_ref}`, got `{}`",
            response.plugin_ref
        )
        .into());
    }
    if response.metadata["plugin"]["registry_ref"]
        .as_str()
        .is_some_and(|reference| reference != plugin_ref)
    {
        return Err(format!("registry metadata の参照名が `{plugin_ref}` と一致しません").into());
    }
    if response.bundle_url.trim().is_empty() {
        return Err("registry response に bundle_url がありません".into());
    }
    Ok(())
}
