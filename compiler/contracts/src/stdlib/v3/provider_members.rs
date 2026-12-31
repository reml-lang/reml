//! ロック済みの公式・プロファイルパッケージが提供する公開項目。

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::stdlib::{Stability, StdlibCategory};

use super::*;

pub const NATIVE_FIXTURE_PROVIDER: &str = "deterministic-in-process-fixture";

/// 公開パスが要求する独立プロファイルのパッケージ。
pub fn runtime_profile_package(root: &str, domain: &str) -> Option<&'static str> {
    match (root, domain) {
        ("profile", "host") => Some(PROFILE_HOST_ID),
        ("profile", "web") => Some(PROFILE_WEB_ID),
        ("profile", "gpu") => Some(PROFILE_GPU_ID),
        ("profile", "gui") => Some(PROFILE_GUI_ID),
        ("profile", "audio") => Some(PROFILE_AUDIO_ID),
        ("profile", "media") => Some(PROFILE_MEDIA_ID),
        _ => None,
    }
}

/// 検証済みのMIRが参照するランタイムプロファイルの公開操作。
pub fn runtime_profile_operation(
    id: reml_api_ids::StdApiId,
) -> Option<(&'static str, &'static str)> {
    use reml_api_ids::StdApiId;

    static OPERATIONS: LazyLock<BTreeMap<StdApiId, (&str, &str)>> = LazyLock::new(|| {
        [
            (PROFILE_HOST_ID, profile_host_catalog::VALUE_PATHS),
            (PROFILE_WEB_ID, profile_web_catalog::VALUE_PATHS),
            (PROFILE_GPU_ID, profile_gpu_gui_catalog::GPU_VALUES),
            (PROFILE_GUI_ID, profile_gpu_gui_catalog::GUI_VALUES),
            (PROFILE_AUDIO_ID, profile_gpu_gui_catalog::AUDIO_VALUES),
            (PROFILE_MEDIA_ID, profile_gpu_gui_catalog::MEDIA_VALUES),
        ]
        .into_iter()
        .flat_map(|(package, paths)| {
            paths
                .iter()
                .map(move |&path| (StdApiId::from_canonical_path(path), (package, path)))
        })
        .collect()
    });
    OPERATIONS.get(&id).copied()
}

const PROVIDERS: &[(&str, &str, fn() -> StdlibContractV3)] = &[
    (
        OFFICIAL_ARCHIVE_PACKAGE_ID,
        OFFICIAL_ARCHIVE_PACKAGE_NAMESPACE,
        official_archive_catalog_contract,
    ),
    (
        OFFICIAL_DB_PACKAGE_ID,
        OFFICIAL_DB_PACKAGE_NAMESPACE,
        official_db_catalog_contract,
    ),
    (
        OFFICIAL_ENCODE_PACKAGE_ID,
        OFFICIAL_ENCODE_PACKAGE_NAMESPACE,
        official_encode_catalog_contract,
    ),
    (
        OFFICIAL_LOCALE_PACKAGE_ID,
        OFFICIAL_LOCALE_PACKAGE_NAMESPACE,
        official_locale_catalog_contract,
    ),
    (
        OFFICIAL_MATH_PACKAGE_ID,
        OFFICIAL_MATH_PACKAGE_NAMESPACE,
        official_math_catalog_contract,
    ),
    (
        OFFICIAL_NET_PACKAGE_ID,
        OFFICIAL_NET_PACKAGE_NAMESPACE,
        official_net_catalog_contract,
    ),
    (
        OFFICIAL_OBSERVE_PACKAGE_ID,
        OFFICIAL_OBSERVE_PACKAGE_NAMESPACE,
        official_observe_catalog_contract,
    ),
    (
        OFFICIAL_PARSE_PACKAGE_ID,
        OFFICIAL_PARSE_PACKAGE_NAMESPACE,
        official_parse_catalog_contract,
    ),
    (
        OFFICIAL_TESTING_PACKAGE_ID,
        OFFICIAL_TESTING_PACKAGE_NAMESPACE,
        official_testing_catalog_contract,
    ),
    (
        OFFICIAL_TEXT_PACKAGE_ID,
        OFFICIAL_TEXT_PACKAGE_NAMESPACE,
        official_text_catalog_contract,
    ),
    (
        OFFICIAL_TIME_PACKAGE_ID,
        OFFICIAL_TIME_PACKAGE_NAMESPACE,
        official_time_catalog_contract,
    ),
    (
        PROFILE_AUDIO_ID,
        PROFILE_AUDIO_NAMESPACE,
        profile_audio_catalog_contract,
    ),
    (
        PROFILE_GPU_ID,
        PROFILE_GPU_NAMESPACE,
        profile_gpu_catalog_contract,
    ),
    (
        PROFILE_GUI_ID,
        PROFILE_GUI_NAMESPACE,
        profile_gui_catalog_contract,
    ),
    (
        PROFILE_HOST_ID,
        PROFILE_HOST_NAMESPACE,
        profile_host_catalog_contract,
    ),
    (
        PROFILE_MEDIA_ID,
        PROFILE_MEDIA_NAMESPACE,
        profile_media_catalog_contract,
    ),
    (
        PROFILE_NET_ID,
        PROFILE_NET_NAMESPACE,
        profile_net_catalog_contract,
    ),
    (
        PROFILE_PACKAGE_ID,
        PROFILE_PACKAGE_NAMESPACE,
        profile_package_catalog_contract,
    ),
    (
        PROFILE_PLATFORM_ID,
        PROFILE_PLATFORM_NAMESPACE,
        profile_platform_catalog_contract,
    ),
    (
        PROFILE_SERVICE_ID,
        PROFILE_SERVICE_NAMESPACE,
        profile_service_catalog_contract,
    ),
    (
        PROFILE_SYSTEM_ID,
        PROFILE_SYSTEM_NAMESPACE,
        profile_system_catalog_contract,
    ),
    (
        PROFILE_WEB_ID,
        PROFILE_WEB_NAMESPACE,
        profile_web_catalog_contract,
    ),
];

#[derive(Debug, PartialEq, Eq)]
pub struct ProviderMember {
    pub module_path: String,
    pub name: String,
    pub binding_path: String,
    pub category: StdlibCategory,
}

struct ProviderCatalog {
    contract: StdlibContractV3,
    members: Vec<ProviderMember>,
}

static CATALOGS: LazyLock<BTreeMap<&'static str, ProviderCatalog>> = LazyLock::new(|| {
    PROVIDERS
        .iter()
        .map(|&(package, namespace, build)| {
            let contract = build();
            let members = contract
                .surfaces
                .iter()
                .filter_map(|surface| member(namespace, surface))
                .collect();
            (package, ProviderCatalog { contract, members })
        })
        .collect()
});

fn member(namespace: &str, surface: &SurfaceCatalogEntry) -> Option<ProviderMember> {
    if !matches!(
        surface.stability,
        Stability::Stable | Stability::Experimental
    ) {
        return None;
    }
    match &surface.declaration {
        SurfaceDeclaration::Constructor(_) => return None,
        SurfaceDeclaration::Type(declaration)
            if matches!(declaration.declaration, TypeDeclarationKind::Trait { .. }) =>
        {
            return None;
        }
        _ => {}
    }
    let binding_path = surface.source_path();
    let (module_path, name) = match binding_path.rsplit_once('.') {
        Some((module, name))
            if module == namespace
                || module
                    .strip_prefix(namespace)
                    .is_some_and(|suffix| suffix.starts_with('.')) =>
        {
            (module, name)
        }
        None if surface.category == StdlibCategory::Type => (namespace, binding_path.as_ref()),
        _ => return None,
    };
    Some(ProviderMember {
        module_path: module_path.into(),
        name: name.into(),
        binding_path: binding_path.into_owned(),
        category: surface.category,
    })
}

/// パッケージ名に対し、パッケージ名前空間を通じて導入できる項目を返す。
pub fn provider_members(package: &str) -> &'static [ProviderMember] {
    CATALOGS
        .get(package)
        .map_or(&[], |catalog| &catalog.members)
}

pub fn provider_contract(package: &str) -> Option<&'static StdlibContractV3> {
    CATALOGS.get(package).map(|catalog| &catalog.contract)
}

/// 全パッケージの名前、名前空間、契約を返す。
pub fn provider_contracts(
) -> impl Iterator<Item = (&'static str, &'static str, &'static StdlibContractV3)> {
    PROVIDERS
        .iter()
        .map(|&(package, namespace, _)| (package, namespace, &CATALOGS[package].contract))
}
