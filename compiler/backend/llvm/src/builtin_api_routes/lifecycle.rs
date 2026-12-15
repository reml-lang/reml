//! Classifies ownership and lifecycles from borrowed type tokens and generated contracts.
use super::{
    generated_v3_collections, generated_v3_concurrency, generated_v3_db, generated_v3_encode,
    generated_v3_errors, generated_v3_interop, generated_v3_interop_platform, generated_v3_io,
    generated_v3_math, generated_v3_net, generated_v3_parse, generated_v3_path,
    generated_v3_platform, generated_v3_random_crypto_identity, generated_v3_system,
    generated_v3_testing_tooling, generated_v3_text, generated_v3_time, generated_v3_tools,
};

/// Ownership ABI for backend lowering, generated from the type semantics catalog.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::codegen) struct TypeLifecycleAbi {
    pub canonical_name: &'static str,
    pub carrier: &'static str,
    pub clone_strategy: &'static str,
    pub drop_strategy: &'static str,
    pub retain_symbol: Option<&'static str>,
    pub release_symbol: Option<&'static str>,
    pub backend_lowering_status: &'static str,
}

impl TypeLifecycleAbi {
    /// Checks whether lowering recognizes the declaration as a shared pointer carrier.
    pub(in crate::codegen) fn is_declared_shared_pointer(self) -> bool {
        !self.canonical_name.is_empty()
            && matches!(
                self.carrier,
                "typed-arc"
                    | "reml-generic-arc"
                    | "refcounted-runtime-record"
                    | "refcounted-runtime-closure"
            )
            && self.clone_strategy == "retain"
            && self.drop_strategy == "last-owner-release"
            && self.retain_symbol.is_some()
            && self.release_symbol.is_some()
            && !self.backend_lowering_status.is_empty()
    }

    /// Checks whether lowering recognizes the declaration as a uniquely owned pointer carrier.
    pub(in crate::codegen) fn is_declared_unique_pointer(self) -> bool {
        !self.canonical_name.is_empty()
            && self.carrier == "unique-owned-handle"
            && self.clone_strategy == "forbidden"
            && matches!(
                self.drop_strategy,
                "scope-release" | "consume-or-scope-cleanup"
            )
            && self.retain_symbol.is_none()
            && self.release_symbol.is_some()
            && !self.backend_lowering_status.is_empty()
    }

    /// Checks whether a managed pointer must be released at the end of its lexical scope.
    pub(in crate::codegen) fn is_declared_managed_pointer(self) -> bool {
        self.is_declared_shared_pointer() || self.is_declared_unique_pointer()
    }
}

macro_rules! resolve_generated_type_lifecycle {
    ($resolved:ident, $canonical_name:expr, $module:ident) => {
        if let Some(entry) = $module::resolve_type_lifecycle($canonical_name) {
            let candidate = TypeLifecycleAbi {
                canonical_name: entry.canonical_name,
                carrier: entry.carrier,
                clone_strategy: entry.clone_strategy,
                drop_strategy: entry.drop_strategy,
                retain_symbol: entry.retain_symbol,
                release_symbol: entry.release_symbol,
                backend_lowering_status: entry.backend_lowering_status,
            };
            if $resolved.replace(candidate).is_some() {
                return None;
            }
        }
    };
}

/// Resolves the lifecycle ABI from a canonical type name.
///
/// Core families use only generated contracts. Versioned opaque runtime-profile carriers
/// use the shared release entry from the separate profile contract.
fn resolve_type_lifecycle_exact(canonical_name: &str) -> Option<TypeLifecycleAbi> {
    let mut resolved = None;
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_collections);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_concurrency);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_db);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_encode);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_errors);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_interop);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_interop_platform);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_io);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_math);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_net);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_parse);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_path);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_platform);
    resolve_generated_type_lifecycle!(
        resolved,
        canonical_name,
        generated_v3_random_crypto_identity
    );
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_system);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_text);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_testing_tooling);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_time);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_tools);
    resolved
}

pub(in crate::codegen) fn resolve_type_lifecycle(canonical_name: &str) -> Option<TypeLifecycleAbi> {
    resolve_official_archive_type_lifecycle(canonical_name)
        .or_else(|| resolve_official_db_type_lifecycle(canonical_name))
        .or_else(|| resolve_official_time_type_lifecycle(canonical_name))
        .or_else(|| resolve_official_text_type_lifecycle(canonical_name))
        .or_else(|| resolve_official_testing_type_lifecycle(canonical_name))
        .or_else(|| resolve_runtime_profile_type_lifecycle(canonical_name))
        .or_else(|| resolve_type_lifecycle_exact(canonical_name))
        .or_else(|| {
            let base = canonical_name.split_once('<')?.0.trim();
            (base != canonical_name)
                .then(|| resolve_type_lifecycle_exact(base))
                .flatten()
        })
}

fn resolve_official_db_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.db.").unwrap_or(token);
    matches!(
        nominal,
        "Connection"
            | "Pool"
            | "PooledConnection"
            | "Statement"
            | "RowStream"
            | "Transaction"
            | "Parameter"
            | "Row"
            | "DbHealth"
    )
    .then_some(TypeLifecycleAbi {
        canonical_name: "official.db",
        carrier: "reml-generic-arc",
        clone_strategy: "retain",
        drop_strategy: "last-owner-release",
        retain_symbol: Some("inc_ref"),
        release_symbol: Some("dec_ref"),
        backend_lowering_status: "official-package-versioned-lifecycle",
    })
}

fn resolve_official_archive_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.archive.").unwrap_or(token);
    matches!(
        nominal,
        "ArchiveReader" | "ArchiveFormat" | "ArchiveErrorKind"
    )
    .then_some(TypeLifecycleAbi {
        canonical_name: "official.archive",
        carrier: "reml-generic-arc",
        clone_strategy: "retain",
        drop_strategy: "last-owner-release",
        retain_symbol: Some("inc_ref"),
        release_symbol: Some("dec_ref"),
        backend_lowering_status: "official-package-versioned-lifecycle",
    })
}

fn resolve_official_time_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.time.").unwrap_or(token);
    matches!(nominal, "TimeZone" | "ZonedDateTime").then_some(TypeLifecycleAbi {
        canonical_name: "official.time.civil-owner",
        carrier: "typed-arc",
        clone_strategy: "retain",
        drop_strategy: "last-owner-release",
        retain_symbol: Some("reml_official_time_value_retain_v1"),
        release_symbol: Some("reml_official_time_value_release_v1"),
        backend_lowering_status: "official-package-versioned-lifecycle",
    })
}

fn resolve_official_text_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.text.").unwrap_or(token);
    if matches!(
        nominal,
        "Regex" | "Template" | "SecureTemplate" | "TemplateFilters"
    ) {
        return Some(TypeLifecycleAbi {
            canonical_name: "official.text.compiled-owner",
            carrier: "typed-arc",
            clone_strategy: "retain",
            drop_strategy: "last-owner-release",
            retain_symbol: Some("reml_official_text_value_retain_v1"),
            release_symbol: Some("reml_official_text_value_release_v1"),
            backend_lowering_status: "official-package-versioned-lifecycle",
        });
    }
    let owned_result = nominal.starts_with("Result<")
        && (nominal.contains("RegexError") || nominal.contains("TemplateError"));
    (matches!(nominal, "Captures" | "Match") || owned_result).then_some(TypeLifecycleAbi {
        canonical_name: "official.text.owned-value",
        carrier: "unique-owned-handle",
        clone_strategy: "forbidden",
        drop_strategy: "scope-release",
        retain_symbol: None,
        release_symbol: Some("reml_official_text_value_release_v1"),
        backend_lowering_status: "official-package-versioned-release",
    })
}

fn resolve_official_testing_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.testing.").unwrap_or(token);
    matches!(nominal, "FuzzTarget" | "PropertyTest").then_some(TypeLifecycleAbi {
        canonical_name: "official.testing.owned-value",
        carrier: "unique-owned-handle",
        clone_strategy: "forbidden",
        drop_strategy: "scope-release",
        retain_symbol: None,
        release_symbol: Some("reml_official_testing_value_release_v1"),
        backend_lowering_status: "official-package-versioned-release",
    })
}

fn resolve_runtime_profile_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    resolve_system_profile_lifecycle(token)
        .or_else(|| resolve_net_profile_lifecycle(token))
        .or_else(|| resolve_package_profile_lifecycle(token))
        .or_else(|| resolve_service_profile_lifecycle(token))
        .or_else(|| resolve_platform_profile_lifecycle(token))
        .or_else(|| resolve_web_profile_lifecycle(token))
        .or_else(|| resolve_gpu_profile_lifecycle(token))
        .or_else(|| resolve_gui_profile_lifecycle(token))
        .or_else(|| resolve_audio_profile_lifecycle(token))
        .or_else(|| resolve_media_profile_lifecycle(token))
        .or_else(|| resolve_host_profile_lifecycle(token))
}

fn resolve_system_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let system_nominal = token.strip_prefix("profile.system.").unwrap_or(token);
    if system_nominal == "SignalSubscription"
        || system_nominal.starts_with("Result<") && system_nominal.contains("SignalError")
    {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.system.owned-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_system_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_net_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let net_nominal = token.strip_prefix("profile.net.").unwrap_or(token);
    let net_direct_value = matches!(net_nominal, "LocalListener" | "LocalStream")
        || net_nominal.starts_with("Result<") && net_nominal.contains("NetError");
    if net_direct_value {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.net.opaque-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_net_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_package_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let package_nominal = token.strip_prefix("profile.package.").unwrap_or(token);
    let package_direct_value = matches!(
        package_nominal,
        "CachedArtifact"
            | "CleanupReport"
            | "DownloadedArtifact"
            | "Lockfile"
            | "LockfileStore"
            | "LockfileWriteOptions"
            | "ManifestValidationPolicy"
            | "PackageManifest"
            | "PackageResolution"
            | "PackageTree"
            | "VerifiedArtifact"
            | "Advisory"
            | "AdvisoryDatabase"
            | "PackageIndex"
            | "CacheEvidenceStatus"
            | "OfflineCacheHit"
            | "OfflineCachePolicy"
            | "PackageName"
            | "PackageProfileId"
            | "PackageRequirement"
            | "PackageRelease"
            | "PackageVersion"
            | "Provenance"
            | "RegistryAuthority"
            | "RegistryMutationOptions"
            | "RegistryMutationReceipt"
            | "ReleaseChannel"
            | "ResolvePolicy"
            | "TrustPolicy"
            | "UpdateRequest"
            | "ValidatedManifest"
            | "VersionReq"
    ) || package_nominal.starts_with("Result<")
        && package_nominal.contains("PackageError")
        || package_nominal.starts_with("Option<CachedArtifact");
    if package_direct_value {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.package.owned-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_package_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_service_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let service_nominal = token.strip_prefix("profile.service.").unwrap_or(token);
    if matches!(
        service_nominal,
        "Server" | "Router" | "ShutdownController" | "ChildSpec" | "Worker" | "Supervisor"
    ) {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.service.owned-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_service_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_platform_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let platform_qualified = token.strip_prefix("std.platform.");
    let platform_nominal = platform_qualified.unwrap_or(token);
    let platform_direct_value = platform_qualified.is_some()
        && matches!(
            platform_nominal,
            "PlatformOperation" | "PlatformRequest" | "PlatformError"
        )
        || matches!(
            platform_nominal,
            "PlatformOperation" | "PlatformRequest" | "PlatformError"
        )
        || platform_nominal.starts_with("PlatformOperation<")
        || platform_nominal.starts_with("PlatformRequest<")
        || platform_nominal.starts_with("Result<") && platform_nominal.contains("PlatformError");
    if platform_direct_value {
        return Some(TypeLifecycleAbi {
            canonical_name: "std.platform.profile-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_platform_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_web_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let web_nominal = token.strip_prefix("profile.web.").unwrap_or(token);
    if web_nominal == "AbortController" {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.web.opaque-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_web_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    if matches!(web_nominal, "WebResponse" | "WebStorage") {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.web.shared-value",
            carrier: "typed-arc",
            clone_strategy: "retain",
            drop_strategy: "last-owner-release",
            retain_symbol: Some("inc_ref"),
            release_symbol: Some("dec_ref"),
            backend_lowering_status: "runtime-profile-generic-arc",
        });
    }
    None
}

fn resolve_gpu_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let gpu_nominal = token.strip_prefix("profile.gpu.").unwrap_or(token);
    let gpu_nominal = gpu_nominal
        .split_once('<')
        .map_or(gpu_nominal, |(name, _)| name.trim());
    if matches!(gpu_nominal, "GpuDevice" | "Submission" | "GpuBuffer") {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.gpu.opaque-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_gpu_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_gui_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let gui_nominal = token.strip_prefix("profile.gui.").unwrap_or(token);
    let gui_nominal = gui_nominal.split_once('<').map_or(gui_nominal, |(name, _)| name.trim());
    if matches!(
        gui_nominal,
        "Application" | "Window" | "Clipboard" | "EventStream" | "Canvas"
    ) {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.gui.opaque-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_gui_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_audio_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    match token.strip_prefix("profile.audio.").unwrap_or(token) {
        kind @ ("AudioClip" | "AudioTrack" | "AudioTakeId" | "AudioTake") => Some(TypeLifecycleAbi {
            canonical_name: match kind {
                "AudioClip" => "profile.audio.clip",
                "AudioTrack" => "profile.audio.track",
                "AudioTakeId" => "profile.audio.take-id",
                _ => "profile.audio.take",
            },
            carrier: "typed-arc",
            clone_strategy: "retain",
            drop_strategy: "last-owner-release",
            retain_symbol: Some("inc_ref"),
            release_symbol: Some("dec_ref"),
            backend_lowering_status: "runtime-profile-generic-arc",
        }),
        "AudioSession" | "AudioVoice" => Some(TypeLifecycleAbi {
            canonical_name: "profile.audio.opaque-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_audio_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        }),
        _ => None,
    }
}

fn resolve_media_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let media_nominal = token.strip_prefix("profile.media.").unwrap_or(token);
    if media_nominal == "MediaDecoder" {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.media.opaque-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_media_value_release_v1"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    None
}

fn resolve_host_profile_lifecycle(token: &str) -> Option<TypeLifecycleAbi> {
    let nominal = token.strip_prefix("profile.host.").unwrap_or(token);
    if nominal == "CapabilityManifest" {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.host.CapabilityManifest",
            carrier: "reml-generic-arc",
            clone_strategy: "retain",
            drop_strategy: "last-owner-release",
            retain_symbol: Some("inc_ref"),
            release_symbol: Some("dec_ref"),
            backend_lowering_status: "runtime-profile-versioned-release",
        });
    }
    let (canonical_name, release_symbol) = match nominal {
        "Host" | "CapabilityGrant" | "SuspendToken" => ("profile.host.owned-value", "dec_ref"),
        "EventLoop" | "EventLoopOptions" => (
            "profile.host.opaque-value",
            "reml_profile_host_value_release_v1",
        ),
        _ => return None,
    };
    Some(TypeLifecycleAbi {
        canonical_name,
        carrier: "unique-owned-handle",
        clone_strategy: "forbidden",
        drop_strategy: "scope-release",
        retain_symbol: None,
        release_symbol: Some(release_symbol),
        backend_lowering_status: "runtime-profile-versioned-release",
    })
}
