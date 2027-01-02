//! Classifies ownership and lifecycles from borrowed type tokens and generated contracts.
use super::{
    generated_v3_audio, generated_v3_builtin, generated_v3_cli, generated_v3_collections,
    generated_v3_concurrency, generated_v3_encode, generated_v3_errors, generated_v3_gpu,
    generated_v3_gui, generated_v3_image, generated_v3_interop, generated_v3_interop_platform,
    generated_v3_intrinsics, generated_v3_io, generated_v3_math, generated_v3_net, generated_v3_os,
    generated_v3_parse, generated_v3_path, generated_v3_random_crypto_identity,
    generated_v3_testing_tooling, generated_v3_text, generated_v3_time,
};

/// Ownership ABI for backend lowering, generated from the type lifecycle table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::codegen) struct TypeLifecycleAbi {
    pub canonical_name: &'static str,
    pub carrier: &'static str,
    pub clone_strategy: &'static str,
    pub drop_strategy: &'static str,
    pub retain_symbol: Option<&'static str>,
    pub release_symbol: Option<&'static str>,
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
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_builtin);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_cli);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_os);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_collections);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_concurrency);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_encode);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_errors);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_gpu);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_audio);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_gui);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_image);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_interop);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_interop_platform);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_intrinsics);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_io);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_math);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_net);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_parse);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_path);
    resolve_generated_type_lifecycle!(
        resolved,
        canonical_name,
        generated_v3_random_crypto_identity
    );
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_text);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_testing_tooling);
    resolve_generated_type_lifecycle!(resolved, canonical_name, generated_v3_time);
    resolved
}

pub(in crate::codegen) fn resolve_type_lifecycle(canonical_name: &str) -> Option<TypeLifecycleAbi> {
    resolve_official_archive_type_lifecycle(canonical_name)
        .or_else(|| resolve_official_time_type_lifecycle(canonical_name))
        .or_else(|| resolve_official_text_type_lifecycle(canonical_name))
        .or_else(|| resolve_official_testing_type_lifecycle(canonical_name))
        .or_else(|| resolve_service_profile_lifecycle(canonical_name))
        .or_else(|| resolve_type_lifecycle_exact(canonical_name))
        .or_else(|| {
            let base = canonical_name.split_once('<')?.0.trim();
            (base != canonical_name)
                .then(|| resolve_type_lifecycle_exact(base))
                .flatten()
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
    })
}

fn resolve_official_text_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.text.").unwrap_or(token);
    if matches!(nominal, "Template" | "TemplateFilters") {
        return Some(TypeLifecycleAbi {
            canonical_name: "official.text.compiled-owner",
            carrier: "typed-arc",
            clone_strategy: "retain",
            drop_strategy: "last-owner-release",
            retain_symbol: Some("reml_official_text_value_retain_v1"),
            release_symbol: Some("reml_official_text_value_release_v1"),
        });
    }
    let owned_result = nominal.starts_with("Result<") && nominal.contains("TemplateError");
    owned_result.then_some(TypeLifecycleAbi {
        canonical_name: "official.text.owned-value",
        carrier: "unique-owned-handle",
        clone_strategy: "forbidden",
        drop_strategy: "scope-release",
        retain_symbol: None,
        release_symbol: Some("reml_official_text_value_release_v1"),
    })
}

fn resolve_official_testing_type_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let nominal = token.strip_prefix("official.testing.").unwrap_or(token);
    (nominal == "PropertyTest").then_some(TypeLifecycleAbi {
        canonical_name: "official.testing.owned-value",
        carrier: "unique-owned-handle",
        clone_strategy: "forbidden",
        drop_strategy: "scope-release",
        retain_symbol: None,
        release_symbol: Some("reml_official_testing_value_release_v1"),
    })
}

fn resolve_service_profile_lifecycle(type_token: &str) -> Option<TypeLifecycleAbi> {
    let token = type_token.trim();
    let service_nominal = token.strip_prefix("profile.service.").unwrap_or(token);
    if matches!(service_nominal, "Server" | "Router") {
        return Some(TypeLifecycleAbi {
            canonical_name: "profile.service.owned-value",
            carrier: "unique-owned-handle",
            clone_strategy: "forbidden",
            drop_strategy: "scope-release",
            retain_symbol: None,
            release_symbol: Some("reml_profile_service_value_release_v1"),
        });
    }
    None
}
