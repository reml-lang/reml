//! ロック済みの公式・プロファイルパッケージが提供する公開項目。

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::stdlib::{Stability, StdlibCategory};

use super::*;

const PROVIDERS: &[(&str, &str, fn() -> StdlibContractV3)] = &[
    (
        OFFICIAL_ARCHIVE_PACKAGE_ID,
        OFFICIAL_ARCHIVE_PACKAGE_NAMESPACE,
        official_archive_catalog_contract,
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
        PROFILE_SERVICE_ID,
        PROFILE_SERVICE_NAMESPACE,
        profile_service_catalog_contract,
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
